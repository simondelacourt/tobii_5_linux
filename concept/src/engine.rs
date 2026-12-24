//! Game output and motion processing run independently of the GTK main loop.
use crate::{debug_log, motion::Motion};
use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub type Shared = Arc<Mutex<Motion>>;

#[derive(Clone, Copy, Default)]
pub struct Settings {
    pub values: [f64; 5],
    pub invert: [bool; 2],
    pub paused: bool,
    pub spatial: bool,
    pub roll: bool,
}

pub struct Worker {
    running: Arc<AtomicBool>,
    handle: thread::JoinHandle<()>,
}
impl Worker {
    pub fn spawn(motion: &Shared) -> io::Result<Self> {
        let running = Arc::new(AtomicBool::new(true));
        let active = running.clone();
        let weak = Arc::downgrade(motion);
        let handle = thread::Builder::new()
            .name("headway-output".into())
            .spawn(move || {
                while active.load(Ordering::Acquire) {
                    let started = Instant::now();
                    let Some(shared) = weak.upgrade() else { break };
                    let mut m = shared.lock().unwrap();
                    let live = m.live.is_some();
                    if live {
                        let s = m.settings;
                        match m.tick(s.values, s.invert, s.paused, s.spatial) {
                            Ok(label) => m.label = label,
                            Err(e) => {
                                debug_log::record(format_args!(
                                    "tracking_or_output_error error={e}"
                                ));
                                m.stop("tracking-or-output-error");
                                m.live = None;
                                m.error = Some(e.to_string());
                            }
                        }
                    }
                    if m.live.is_none() {
                        m.last = Default::default();
                        m.extra = None;
                        m.label = "Tracker off".into();
                    }
                    drop(m);
                    drop(shared);
                    // Fresh observations wake this thread immediately. Keep a heartbeat
                    // for expiry, smoothing between samples and nonblocking UDP input.
                    if live {
                        thread::park_timeout(
                            Duration::from_millis(16).saturating_sub(started.elapsed()),
                        );
                    } else {
                        thread::park_timeout(Duration::from_millis(100));
                    }
                }
            })?;
        Ok(Self { running, handle })
    }
    pub fn thread(&self) -> thread::Thread {
        self.handle.thread().clone()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        self.handle.thread().unpark();
    }
}

// Aggregate durations only. USB wait includes the camera frame interval.
// Receive-to-send measures CPU/scheduling cost, not filter settling time.
#[derive(Default)]
pub struct Timing {
    sums: [Duration; 7],
    samples_us: Vec<u64>,
    pending: Option<(Instant, Instant)>,
    skipped: u64,
}
impl Timing {
    pub fn begin(
        &mut self,
        read: Duration,
        at: Instant,
        started: Instant,
        ready: Instant,
        skipped: u64,
    ) {
        let now = Instant::now();
        self.skipped = skipped;
        self.pending = Some((at, now));
        for (sum, value) in
            self.sums
                .iter_mut()
                .zip([read, started - at, ready - started, now - ready])
        {
            *sum += value;
        }
    }
    pub fn finish(&mut self, filter_end: Instant, send: Duration) {
        let Some((at, poll)) = self.pending.take() else {
            return;
        };
        let elapsed = at.elapsed();
        self.samples_us.push(elapsed.as_micros() as u64);
        self.sums[4] += filter_end - poll;
        self.sums[5] += send;
        self.sums[6] += elapsed;
        if self.samples_us.len() == 300 {
            let [usb, queue, mesh, wake, filter, output, total] =
                self.sums.map(|d| (d / 300).as_micros());
            // Compute order statistics only once per window. No pose data.
            self.samples_us.sort_unstable();
            let samples = &self.samples_us;
            debug_log::record(format_args!(
                "pipeline_us frames=300 usb_wait={usb} queue={queue} enhance_mesh={mesh} wake={wake} filter={filter} output={output} receive_to_tick_end={total} peak={} skipped_session={} p50={} p95={} p99={}",
                samples[299],
                self.skipped,
                (samples[149] + samples[150]) / 2,
                samples[284],
                samples[296]
            ));
            let mut samples_us = std::mem::take(&mut self.samples_us);
            samples_us.clear();
            *self = Self {
                samples_us,
                ..Self::default()
            };
        }
    }
}

#[cfg(test)]
mod stationary;

#[test]
#[ignore = "opens the physical camera for a stationary test"]
fn profile_live_pipeline() -> io::Result<()> {
    use crate::{capture::Capture, game_output::Mode, live::Live};
    use head_motion::{sender::Sender, wire};
    use std::net::UdpSocket;

    let rx = UdpSocket::bind(("127.0.0.1", 0))?;
    rx.set_read_timeout(Some(Duration::from_millis(100)))?;
    let shared = Shared::default();
    let worker = Worker::spawn(&shared)?;
    {
        let mut m = shared.lock().unwrap();
        m.settings.values = [41., 35., 0., 0., 70.];
        m.mode = Mode::NativeTobii;
        m.comparison = Some(Default::default());
        m.sender = Some(Sender::open_on(rx.local_addr()?.port())?);
        m.live = Some(Live::Infrared(Box::new(Capture::start(worker.thread())?)));
    }
    let mut measurements = stationary::Measurements::new()?;
    let start = Instant::now();
    let mut count = 0;
    let mut warmed = false;
    let mut buf = [0; wire::SIZE];
    while start.elapsed() < Duration::from_secs(12) {
        let n = match rx.recv(&mut buf) {
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if let Some(error) = shared.lock().unwrap().error.take() {
                    return Err(io::Error::other(error));
                }
                continue;
            }
            Err(e) => return Err(e),
        };
        if start.elapsed() < Duration::from_secs(2) {
            continue;
        }
        let t = u64::from_le_bytes(buf[4..12].try_into().unwrap());
        wire::Sample::decode(&buf[..n], t).unwrap();
        if !warmed {
            shared
                .lock()
                .unwrap()
                .comparison
                .as_mut()
                .unwrap()
                .reset_stats();
            warmed = true;
        }
        let snapshot = {
            let mut m = shared.lock().unwrap();
            let output = m.last;
            let Some(Live::Infrared(c)) = &mut m.live else {
                return Err(io::Error::other("Tracker stopped"));
            };
            c.diagnostic_frame().map(|frame| (frame, output))
        };
        if let Some(((frame, raw, filtered), output)) = snapshot {
            measurements.observe(start.elapsed().as_secs() - 2, frame, raw, filtered, output)?;
        }
        count += 1;
    }
    let mut m = shared.lock().unwrap();
    m.stop("profile");
    m.live = None;
    assert!(count > 0, "No output packets");
    measurements.report();
    println!("10s packets={count}");
    m.comparison.as_ref().unwrap().report();
    Ok(())
}

#[test]
#[ignore = "opens the physical Tobii for 12 seconds, private loopback output"]
fn live_frame_latency() -> io::Result<()> {
    use crate::{capture::Capture, game_output::Mode, live::Live};
    use head_motion::{sender::Sender, wire};
    use std::net::UdpSocket;
    let config = gtk::glib::user_config_dir().join("head-tracking-concept/support-camera.ini");
    assert!(
        !config.exists(),
        "Use an isolated config directory without a support camera"
    );
    let rx = UdpSocket::bind(("127.0.0.1", 0))?;
    rx.set_read_timeout(Some(Duration::from_millis(100)))?;
    let shared = Shared::default();
    let worker = Worker::spawn(&shared)?;
    {
        let mut m = shared.lock().unwrap();
        m.settings.values = [61., 38., 2., 42., 32.];
        m.mode = Mode::NativeTobii;
        m.sender = Some(Sender::open_on(rx.local_addr()?.port())?);
        m.live = Some(Live::Infrared(Box::new(Capture::start(worker.thread())?)));
    }
    let start = Instant::now();
    let mut packets = 0;
    let mut buf = [0; wire::SIZE];
    while start.elapsed() < Duration::from_secs(12) {
        match rx.recv(&mut buf) {
            Ok(n) => {
                let t = u64::from_le_bytes(buf[4..12].try_into().unwrap());
                wire::Sample::decode(&buf[..n], t).unwrap();
                packets += 1;
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e),
        }
        if let Some(e) = shared.lock().unwrap().error.take() {
            return Err(io::Error::other(e));
        }
    }
    let mut m = shared.lock().unwrap();
    let Some(Live::Infrared(c)) = m.live.take() else {
        return Err(io::Error::other("Camera stopped"));
    };
    println!(
        "Local packets {packets}, fallback {}, skipped {}",
        c.fallback.load(Ordering::Relaxed),
        c.timing.skipped
    );
    assert!(packets > 0);
    Ok(())
}
