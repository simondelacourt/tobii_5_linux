use crate::placement::Calibration;
use head_camera::{Camera, Image};
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub struct Preview {
    pub image: Image,
    pub eyelids: Option<[[f64; 2]; 2]>,
    pub display_reset: bool,
    pub chip: Option<head_camera::Eyes>,
}

struct RawFrame {
    at: Instant,
    read: Duration,
    image: Image,
    chip: Option<head_camera::Eyes>,
    display_reset: bool,
    skipped: u64,
}

type Inbox = Mutex<Option<io::Result<Observation>>>;

fn read_camera(
    slot: &Mutex<Option<io::Result<RawFrame>>>,
    tx: &std::sync::mpsc::SyncSender<()>,
    alive: &std::sync::Weak<Inbox>,
) -> io::Result<()> {
    let mut camera = Camera::open()?;
    let mut skipped = 0;
    while alive.strong_count() > 0 {
        let before = Instant::now();
        let (image, chip) = camera.next_frame()?;
        let at = Instant::now();
        let mut latest = slot.lock().unwrap();
        if latest.is_some() {
            skipped += 1;
        }
        *latest = Some(Ok(RawFrame {
            at,
            read: at - before,
            image,
            chip,
            display_reset: camera.display_reset,
            skipped,
        }));
        drop(latest);
        // A full channel already has a wakeup for the latest frame.
        if let Err(std::sync::mpsc::TrySendError::Disconnected(_)) = tx.try_send(()) {
            break;
        }
    }
    Ok(())
}

struct Observation {
    read: Duration,
    started: Instant,
    ready: Instant,
    skipped: u64,
    spatial: Option<head_camera::Spatial>,
    at: Instant,
    signal: Option<[f64; 2]>,
    preview: Preview,
}

struct Recovery {
    origin: [f64; 2],
    filtered: [f64; 2],
    elapsed: f64,
}

#[derive(Clone, Copy, Default)]
pub enum Recenter {
    #[default]
    Idle,
    Waiting(Instant),
    Centered(Instant),
}

impl Recenter {
    pub fn pending(self) -> bool {
        matches!(self, Self::Waiting(_))
    }

    pub fn feedback(self) -> Option<&'static str> {
        match self {
            Self::Waiting(_) => Some("Face forward and hold still…"),
            Self::Centered(at) if at.elapsed() < Duration::from_millis(1200) => Some("Centered"),
            _ => None,
        }
    }
}

pub struct Capture {
    pub support: Option<crate::support::Support>,
    pub recenter: Recenter,
    pub fallback: Arc<std::sync::atomic::AtomicBool>,
    pub lean: crate::spatial::Lean,
    inbox: Arc<Inbox>,
    pub preview: Option<Preview>,
    history: VecDeque<(Instant, [f64; 2])>,
    pub calibration: Calibration,
    centered: bool,
    pub using_saved: bool,
    face_visible: bool,
    smooth: [f64; 2],
    pub glance: f64,
    lead: f64,
    recovery: Option<Recovery>,
    last_tick: Instant,
    pub timing: crate::engine::Timing,
}

impl Capture {
    const CENTER_FRAMES: usize = 12;

    #[cfg(test)]
    pub fn start(wake: std::thread::Thread) -> io::Result<Self> {
        Self::open(wake, false)
    }

    pub fn open(wake: std::thread::Thread, support_camera: bool) -> io::Result<Self> {
        let mut capture = Self::new(Calibration::enabled());
        if support_camera {
            capture.support = crate::support::Support::start();
        }
        let fallback = capture.fallback.clone();
        let settings = crate::processing::Settings::load();
        let worker = Arc::downgrade(&capture.inbox);
        std::thread::Builder::new()
            .name("headway-mesh".into())
            .spawn(move || {
                let run = || -> io::Result<()> {
                    let mut model = crate::processing::Model::new(settings, fallback)?;
                    // Only the newest raw image is useful. Drain USB while inference
                    // is running, overwriting any waiting image instead of blocking.
                    let pending = Arc::new(Mutex::new(None));
                    let slot = pending.clone();
                    let (tx, rx) = std::sync::mpsc::sync_channel(1);
                    let alive = worker.clone();
                    std::thread::Builder::new()
                        .name("headway-usb".into())
                        .spawn(move || {
                            if let Err(e) = read_camera(&slot, &tx, &alive) {
                                *slot.lock().unwrap() = Some(Err(e));
                                let _ = tx.try_send(());
                            }
                        })?;
                    let mut replaced = 0;
                    while rx.recv().is_ok() {
                        let Some(raw) = pending.lock().unwrap().take() else {
                            continue;
                        };
                        let RawFrame {
                            at,
                            read,
                            mut image,
                            chip,
                            display_reset,
                            skipped,
                        } = raw?;
                        if worker.strong_count() == 0 {
                            return Ok(());
                        }
                        let started = Instant::now();
                        image.enhance();
                        let pose = model.pose(&image)?;
                        let ready = Instant::now();
                        let Some(inbox) = worker.upgrade() else {
                            return Ok(());
                        };
                        let mut latest = inbox.lock().unwrap();
                        if latest.is_some() {
                            replaced += 1;
                        }
                        *latest = Some(Ok(Observation {
                            read,
                            at,
                            started,
                            ready,
                            skipped: skipped + replaced,
                            signal: pose.map(|p| p.angles),
                            spatial: pose.and_then(|p| p.spatial),
                            preview: Preview {
                                image,
                                chip,
                                display_reset,
                                eyelids: pose.map(|p| p.eyes),
                            },
                        }));
                        drop(latest);
                        wake.unpark();
                    }
                    Err(io::Error::other("Camera worker stopped"))
                };
                if let Err(e) = run()
                    && let Some(inbox) = worker.upgrade()
                {
                    *inbox.lock().unwrap() = Some(Err(e));
                    wake.unpark();
                }
            })?;
        Ok(capture)
    }

    #[cfg(test)]
    pub fn simulated(point: Option<[f64; 2]>) -> Self {
        let mut c = Self::new(None);
        if let Some(point) = point {
            c.face_visible = true;
            c.history = VecDeque::from([(Instant::now(), point); 12]);
        }
        c
    }

    fn new(saved: Option<Calibration>) -> Self {
        Self {
            support: None,
            recenter: Recenter::Idle,
            fallback: Default::default(),
            lean: Default::default(),
            face_visible: false,
            inbox: Arc::new(Mutex::new(None)),
            preview: None,
            history: VecDeque::new(),
            calibration: saved.unwrap_or_default(),
            centered: saved.is_some(),
            using_saved: saved.is_some(),
            smooth: [0.; 2],
            glance: 0.,
            lead: 0.,
            recovery: None,
            last_tick: Instant::now(),
            timing: Default::default(),
        }
    }

    pub fn face_in_view(&self) -> bool {
        self.face_visible
            && self
                .history
                .back()
                .is_some_and(|(stamp, _)| stamp.elapsed() <= Duration::from_millis(120))
    }

    pub fn sample_since(&self, since: Instant) -> Option<[f64; 2]> {
        if !self.face_in_view() || self.history.front()?.0 < since || self.history.len() < 10 {
            return None;
        }
        let mut avg = [0.; 2];
        for (_, v) in &self.history {
            for i in 0..2 {
                avg[i] += v[i] / self.history.len() as f64;
            }
        }
        // Reject a moving face or a sudden jump during capture.
        self.history
            .iter()
            .all(|(_, [x, y])| (x - avg[0]).hypot(y - avg[1]) <= 0.06)
            .then_some(avg)
    }

    pub fn select(&mut self, saved: Option<Calibration>) {
        self.recenter = Recenter::Idle;
        self.calibration = saved.unwrap_or_default();
        self.using_saved = saved.is_some();
        self.centered = saved.is_some();
        self.history.clear();
        self.lean = Default::default();
        self.smooth = [0.; 2];
        self.glance = 0.;
        self.lead = 0.;
        self.recovery = None;
    }

    #[cfg(test)]
    pub fn diagnostic_frame(&mut self) -> Option<(Preview, Option<[f64; 2]>, [f64; 2])> {
        let frame = self.preview.take()?;
        let raw = self
            .history
            .back()
            .filter(|_| self.face_visible)
            .map(|p| p.1);
        Some((frame, raw, self.smooth))
    }

    pub fn centering(&self) -> bool {
        !self.centered
    }

    pub fn toggle_recenter(&mut self) {
        self.recenter = if self.recenter.pending() {
            Recenter::Idle
        } else {
            // Allow time to look back from the button before collecting a new window.
            Recenter::Waiting(Instant::now() + Duration::from_millis(450))
        };
    }

    fn recenter_since(&mut self, since: Instant) -> bool {
        if self
            .history
            .iter()
            .rev()
            .nth(Self::CENTER_FRAMES - 1)
            .is_none_or(|(t, _)| *t < since)
        {
            return false;
        }
        self.try_center(false)
    }

    fn stable_center(&self) -> Option<[f64; 2]> {
        // Use distinct camera samples. Reject a sweep even if its midpoint
        // looks straight ahead. Never move the reference during recovery.
        const N: usize = Capture::CENTER_FRAMES;
        if !self.face_in_view() || self.history.len() < N {
            return None;
        }
        let mut center = [0.; 2];
        for (axis, value) in center.iter_mut().enumerate() {
            let mut a: [f64; N] =
                std::array::from_fn(|i| self.history[self.history.len() - N + i].1[axis]);
            let drift = (a[..4].iter().sum::<f64>() - a[N - 4..].iter().sum::<f64>()).abs() / 4.;
            a.sort_unstable_by(f64::total_cmp);
            if drift > 0.035 || a[N - 2] - a[1] > 0.10 {
                return None;
            }
            *value = (a[N / 2 - 1] + a[N / 2]) * 0.5;
        }
        Some(center)
    }

    fn try_center(&mut self, automatic: bool) -> bool {
        let Some(center) = self.stable_center() else {
            return false;
        };
        // Avoid centering on a mirror glance. Manual centering also works
        // with a tracker mounted well off to one side.
        if automatic && center[0].abs() > 0.32 {
            return false;
        }
        self.lean.recenter();
        self.calibration.center = center;
        self.centered = true;
        self.smooth = [0.; 2];
        self.glance = 0.;
        self.lead = 0.;
        self.recovery = None;
        true
    }

    pub fn poll(&mut self) -> io::Result<Option<[f64; 2]>> {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().min(0.05);
        self.last_tick = now;
        let mut fresh = false;
        if let Some(frame) = self.inbox.lock().unwrap().take() {
            let frame = frame?;
            self.timing.begin(
                frame.read,
                frame.at,
                frame.started,
                frame.ready,
                frame.skipped,
            );
            if frame.at.elapsed() < Duration::from_millis(140) {
                if let (Some(point), Some(angles)) = (frame.spatial, frame.signal) {
                    self.lean
                        .observe(frame.at, point, frame.preview.chip, angles);
                }
                self.preview = Some(frame.preview);
                self.face_visible = frame.signal.is_some();
                if let Some(signal) = frame.signal {
                    if self.centered
                        && self.history.back().is_none_or(|(at, _)| {
                            frame.at.duration_since(*at) > Duration::from_millis(140)
                        })
                    {
                        self.recovery = Some(Recovery {
                            origin: self.smooth,
                            filtered: self.smooth,
                            elapsed: 0.,
                        });
                    }
                    if self.history.back().is_some_and(|(at, _)| {
                        frame.at.duration_since(*at) > Duration::from_millis(120)
                    }) {
                        self.history.clear();
                    }
                    if let Some(support) = &mut self.support {
                        support.observe(frame.at, signal);
                    }
                    self.history.push_back((frame.at, signal));
                    fresh = true;
                    while self.history.len() > 14 {
                        self.history.pop_front();
                    }
                } else {
                    if !self.centered {
                        self.history.clear();
                    }
                    // A missed face breaks the manual sample window, even
                    // when the tracking filter can coast through the gap.
                    if let Recenter::Waiting(since) = &mut self.recenter {
                        *since = (*since).max(frame.at);
                    }
                }
            }
        }
        self.lean.update(now, dt);
        self.history
            .retain(|(at, _)| at.elapsed() < Duration::from_millis(550));
        if let Recenter::Waiting(since) = self.recenter {
            if fresh && self.recenter_since(since) {
                self.recenter = Recenter::Centered(now);
                return Ok(Some([0.; 2]));
            }
        } else if !self.centered {
            self.try_center(true);
        }
        if !self.centered {
            return Ok(None);
        }
        let Some(&(stamp, _)) = self.history.back() else {
            self.smooth = [0.; 2];
            self.glance = 0.;
            self.lead = 0.;
            self.recovery = None;
            return Ok(None);
        };
        let lost = stamp.elapsed() > Duration::from_millis(140);
        // As in tobii-linux's tracking consistency study, only advance the
        // estimator on a new measurement. Output and loss decay keep their own clock.
        if !lost && !fresh {
            if stamp.elapsed() > Duration::from_millis(45) || !self.face_visible {
                self.lead = 0.;
                self.glance = 0.;
            }
            return Ok(Some(self.predicted()));
        }
        let dt = if lost {
            dt
        } else {
            self.history
                .iter()
                .rev()
                .nth(1)
                .map_or(0., |(previous, _)| {
                    stamp
                        .saturating_duration_since(*previous)
                        .as_secs_f64()
                        .min(0.05)
                })
        };
        self.glance = 0.;
        self.lead = 0.;
        let target = if lost {
            [0.; 2]
        } else {
            let mut recent = self.history.iter().rev().take(7).map(|&(at, raw)| {
                let assisted = self
                    .support
                    .as_ref()
                    .map_or(raw, |camera| camera.apply(at, raw));
                self.calibration.tracking_map(assisted)
            });
            let (Some(a), Some(b), Some(c)) = (recent.next(), recent.next(), recent.next()) else {
                return Ok(Some(self.smooth));
            };
            let mut yaw = median(a[0], b[0], c[0]);
            if self.recovery.is_none() {
                let previous_dt = self.history[self.history.len() - 2]
                    .0
                    .duration_since(self.history[self.history.len() - 3].0);
                if previous_dt <= Duration::from_millis(45) {
                    (yaw, self.glance, self.lead) = glance_yaw(a[0], b[0], c[0], dt);
                }
            }
            let pitch = median(a[1], b[1], c[1]);
            // At rest pitch is noisier. Average the middle five estimates,
            // switching smoothly to the recent median for deliberate nods.
            let pitch = match (recent.next(), recent.next(), recent.next(), recent.next()) {
                (Some(d), Some(e), Some(f), Some(g)) => {
                    let mut values = [a[1], b[1], c[1], d[1], e[1], f[1], g[1]];
                    values.sort_unstable_by(f64::total_cmp);
                    let steady = values[1..6].iter().sum::<f64>() / 5.;
                    let change = (pitch - median(e[1], f[1], g[1])).abs();
                    let t = ((change - 0.18) / 0.24).clamp(0., 1.);
                    steady + t * t * (3. - 2. * t) * (pitch - steady)
                }
                _ => pitch,
            };
            [yaw, pitch]
        };
        // Blend from the last displayed position after the median has
        // three fresh frames. Brief blinks never enter this path.
        if lost {
            self.recovery = None;
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.elapsed += dt;
            let t = (recovery.elapsed / 0.32).min(1.);
            let weight = t * t * (3. - 2. * t);
            for (i, value) in recovery.filtered.iter_mut().enumerate() {
                *value = follow(*value, target[i], dt, false);
                let start = recovery.origin[i];
                self.smooth[i] = start + weight * (*value - start);
            }
            if t >= 1. {
                self.recovery = None;
            }
        } else {
            for (axis, (value, t)) in self.smooth.iter_mut().zip(target).enumerate() {
                let held = follow(*value, t, dt, lost);
                *value = if axis == 0 {
                    held + self.glance * (t - held)
                } else {
                    held
                };
            }
        }
        Ok(Some(self.predicted()))
    }

    fn predicted(&self) -> [f64; 2] {
        [self.smooth[0] + self.lead, self.smooth[1]]
    }
}

// Only lead a confirmed turn. Limit the latest increment by the preceding
// one so a single bad landmark cannot turn a small glance into a full sweep.
fn glance_yaw(newest: f64, middle: f64, oldest: f64, dt: f64) -> (f64, f64, f64) {
    let median = median(newest, middle, oldest);
    let first = middle - oldest;
    let second = newest - middle;
    if first * second <= 0. || !(0.008..=0.045).contains(&dt) {
        return (median, 0., 0.);
    }
    let step = first.abs().min(second.abs());
    // Let a slowing turn reach its endpoint. A large first step must
    // still be confirmed by a second step in the same direction.
    // A turn may begin partway through the first frame. Use the mean
    // step for an accelerating turn, capped by the smaller increment so
    // an isolated spike after ordinary noise cannot unlock fast movement.
    let mean = (first.abs() + second.abs()) * 0.5;
    let evidence = first.abs().max(mean).min(2. * step);
    let strength = ((evidence - 0.075) / 0.09).clamp(0., 1.);
    let weight = strength * strength * (3. - 2. * strength);
    let advance = second.abs().min(1.25 * first.abs());
    // The short lead is output-only. Never integrate it into the next estimate.
    let lead = (step * 0.016 / dt).min(0.08);
    (
        median + weight * advance.copysign(second),
        weight,
        weight * lead.copysign(second),
    )
}

fn median(a: f64, b: f64, c: f64) -> f64 {
    a.clamp(b.min(c), b.max(c))
}

// Distances are fractions of calibrated travel. Stabilize a held pose anywhere
// in the range, independently on each axis. Larger moves shorten the lag.
fn follow(current: f64, target: f64, dt: f64, lost: bool) -> f64 {
    let delta = target - current;
    let (step, tau) = if lost {
        (delta, 0.09)
    } else {
        let travel = (delta.abs() - 0.018).max(0.);
        // Reduce lag progressively as movement builds. A steep transition
        // here makes small turns stick and then catch up in a rush.
        let tau = 0.022 + 0.32 / (1. + (travel / 0.06).powi(3));
        (travel.copysign(delta), tau)
    };
    current + step * (1. - (-dt / tau).exp())
}

#[cfg(test)]
impl Capture {
    pub fn inject(&mut self, signal: Option<[f64; 2]>, interval: Duration) -> Option<[f64; 2]> {
        let at = Instant::now();
        self.last_tick = at - interval;
        // Space synthetic camera samples independently of test execution speed.
        for (index, (t, _)) in self.history.iter_mut().rev().enumerate() {
            *t = (*t).min(at - interval * (index as u32 + 1));
        }
        let image = Image {
            width: 1,
            height: 1,
            stride: 1,
            pixels: vec![0],
        };
        *self.inbox.lock().unwrap() = Some(Ok(Observation {
            at,
            started: at,
            ready: at,
            read: Duration::ZERO,
            skipped: 0,
            signal,
            preview: Preview {
                image,
                display_reset: false,
                chip: None,
                eyelids: None,
            },
            spatial: None,
        }));
        self.poll().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(c: &mut Capture, signal: Option<[f64; 2]>) -> Option<[f64; 2]> {
        c.inject(signal, Duration::from_millis(16))
    }
    #[test]
    fn auto_center_rejects_turns_then_stays_fixed_through_glances_and_loss() {
        let mut c = Capture::new(None);
        for i in 0..28 {
            assert_eq!(frame(&mut c, Some([i as f64 * 0.02, 0.48])), None);
        }
        for _ in 0..20 {
            assert_eq!(frame(&mut c, Some([0.54, 0.48])), None);
        }
        frame(&mut c, None);
        for _ in 0..11 {
            assert_eq!(frame(&mut c, Some([-0.03, 0.48])), None);
        }
        assert_eq!(frame(&mut c, Some([-0.03, 0.48])), Some([0.; 2]));
        for sign in [-1., 1.] {
            for _ in 0..240 {
                frame(&mut c, Some([-0.03 + sign * 0.35, 0.48]));
            }
            assert!(c.smooth[0] * sign > 0.95);
            for (t, _) in &mut c.history {
                *t -= Duration::from_secs(1);
            }
            assert_eq!(frame(&mut c, None), None);
            assert_eq!(c.calibration.center, [-0.03, 0.48]);
        }
    }

    #[test]
    fn pending_center_waits_through_motion_and_face_loss_then_commits_once() {
        let mut c = Capture::new(Some(Calibration::default()));
        let original = c.calibration.center;
        c.toggle_recenter();
        for _ in 0..15 {
            frame(&mut c, Some([0.3, 0.1]));
        }
        assert!(c.recenter.pending());
        assert_eq!(c.calibration.center, original);
        // Model a request that has already waited past the old cockpit timeout.
        c.recenter = Recenter::Waiting(Instant::now() - Duration::from_secs(5));
        c.history.clear();
        for n in 0..16 {
            frame(&mut c, Some([n as f64 * 0.01, 0.1]));
        }
        assert!(c.recenter.pending());
        frame(&mut c, None);
        let point = [0.12, 0.1];
        for _ in 0..11 {
            c.inject(Some(point), Duration::ZERO);
        }
        assert!(c.recenter.pending());
        assert_eq!(c.calibration.center, original);
        assert_eq!(c.inject(Some(point), Duration::ZERO), Some([0.; 2]));
        assert_eq!(c.recenter.feedback(), Some("Centered"));
        assert_eq!(c.calibration.center, point);
        for _ in 0..20 {
            frame(&mut c, Some([-0.16, 0.]));
        }
        assert_eq!(c.calibration.center, point);
    }

    #[test]
    fn cancelling_recenter_preserves_previous_reference() {
        let mut c = Capture::new(Some(Calibration::default()));
        let original = c.calibration.center;
        c.toggle_recenter();
        c.toggle_recenter();
        assert!(c.recenter.feedback().is_none());
        for _ in 0..20 {
            frame(&mut c, Some([0.25, 0.12]));
        }
        assert_eq!(c.calibration.center, original);
    }

    #[test]
    fn cockpit_recenter_ignores_toolbar_glance_and_requires_fresh_steady_samples() {
        let mut c = Capture::simulated(Some([0., 0.3]));
        let since = Instant::now();
        assert!(!c.recenter_since(since));
        assert_eq!(c.calibration.center, [0.; 2]);
        c.history = VecDeque::from([(since, [0.01, 0.12]); 12]);
        c.face_visible = false;
        assert!(!c.recenter_since(since));
        c.face_visible = true;
        assert!(c.recenter_since(since));
        assert_eq!(c.calibration.center, [0.01, 0.12]);
        assert_eq!(c.smooth, [0.; 2]);
    }

    #[test]
    fn switching_to_automatic_drops_saved_asymmetry_and_cross_axis_correction() {
        let saved = Calibration::fit(
            [0.4, 0.6],
            [
                [0., 0.],
                [-0.3, -0.05],
                [0.45, -0.08],
                [0.06, 0.2],
                [-0.03, -0.13],
            ],
        )
        .unwrap();
        let mut c = Capture::new(Some(saved));
        c.select(None);
        assert!(c.centering());
        for _ in 0..12 {
            frame(&mut c, Some([0.02, 0.48]));
        }
        for pitch in [-0.12, 0., 0.12] {
            let at = |yaw| c.calibration.tracking_map([0.02 + yaw, 0.48 + pitch]);
            assert!((at(-0.2)[0] + at(0.2)[0]).abs() < 1e-10);
            assert!((at(0.2)[0] - 0.2 / 0.35).abs() < 1e-10);
            assert_eq!(at(0.2)[1], at(-0.2)[1]);
        }
        c.select(Some(saved));
        assert_eq!(c.calibration, saved);
        assert!(!c.centering());
    }

    #[test]
    fn lost_face_cannot_calibrate_and_returns_to_neutral() {
        let mut c = Capture::new(None);
        let start = Instant::now() - Duration::from_millis(300);
        assert_eq!(frame(&mut c, None), None);
        for _ in 0..12 {
            frame(&mut c, Some([0.; 2]));
        }
        assert_eq!(c.sample_since(start), Some([0.; 2]));
        assert!(
            c.sample_since(Instant::now() + Duration::from_secs(1))
                .is_none()
        );
        frame(&mut c, None);
        assert!(c.sample_since(start).is_none());
        assert_eq!(frame(&mut c, Some([0.16, 0.])), Some([0.; 2]));
        let turn = frame(&mut c, Some([0.16, 0.])).unwrap()[0];
        assert!(turn > 0.);
        assert!(c.sample_since(start).is_none());
        assert!(frame(&mut c, None).unwrap()[0] >= turn);
        for (t, _) in &mut c.history {
            *t -= Duration::from_millis(220);
        }
        let before = c.smooth[0];
        assert!(frame(&mut c, None).unwrap()[0] < before);
        for (t, _) in &mut c.history {
            *t -= Duration::from_millis(550);
        }
        assert_eq!(frame(&mut c, None), None);
        assert_eq!(c.smooth, [0.; 2]);
        for _ in 0..2 {
            assert_eq!(frame(&mut c, Some([-0.16, 0.])), Some([0.; 2]));
        }
        assert!(frame(&mut c, Some([-0.16, 0.])).unwrap()[0] < 0.);
        assert!(c.sample_since(start).is_none());
    }

    #[test]
    fn reacquisition_eases_in_even_without_output_smoothing() {
        let mut c = Capture::new(Some(Calibration::default()));
        let mut last = 0.;
        for _ in 0..28 {
            let yaw = frame(&mut c, Some([0.35, 0.])).unwrap()[0];
            assert!(yaw >= last && yaw - last < 0.1);
            last = yaw;
        }
        assert!(last > 0.95);
        assert!(c.recovery.is_none());
        assert!(frame(&mut c, None).unwrap()[0] > 0.95);
    }

    #[test]
    fn second_dropout_decays_from_the_displayed_angle() {
        let mut c = Capture::new(Some(Calibration::default()));
        for _ in 0..7 {
            frame(&mut c, Some([0.35, 0.]));
        }
        let displayed = c.smooth[0];
        assert!(displayed > 0. && displayed < 0.3);
        for (t, _) in &mut c.history {
            *t -= Duration::from_millis(170);
        }
        let decayed = frame(&mut c, None).unwrap()[0];
        assert!(decayed > 0. && decayed < displayed);
        assert_eq!(frame(&mut c, Some([-0.35, 0.])).unwrap()[0], decayed);
    }

    #[test]
    fn heartbeats_do_not_reapply_camera_measurements() {
        let mut c = Capture::new(Some(Calibration::default()));
        for _ in 0..28 {
            frame(&mut c, Some([0.; 2]));
        }
        for _ in 0..3 {
            frame(&mut c, Some([0.1, 0.06]));
        }
        let held = c.smooth;
        assert!(held[0] > 0.);
        for _ in 0..6 {
            c.last_tick = Instant::now() - Duration::from_millis(16);
            assert_eq!(c.poll().unwrap(), Some(held));
        }
        assert_eq!(frame(&mut c, None), Some(held));
    }

    #[test]
    fn fast_yaw_requires_confirmation_and_expires_on_loss_or_reversal() {
        for sign in [-1., 1.] {
            assert_eq!(glance_yaw(0.5 * sign, 0., 0., 0.03), (0., 0., 0.));
            assert_eq!(glance_yaw(0.2 * sign, 0.4 * sign, 0.2 * sign, 0.03).2, 0.);
            assert_eq!(glance_yaw(0.4 * sign, 0.2 * sign, 0., 0.06).2, 0.);
            assert_eq!(glance_yaw(0.04 * sign, 0.02 * sign, 0., 0.03).2, 0.);
            let mut c = Capture::simulated(None);
            let dt = Duration::from_millis(30);
            for _ in 0..15 {
                c.inject(Some([0., 0.]), dt);
            }
            c.inject(Some([0.07 * sign, 0.]), dt);
            let predicted = c.inject(Some([0.14 * sign, 0.]), dt).unwrap();
            assert!(c.glance > 0.99);
            assert!((predicted[0] * sign - 0.48).abs() < 1e-6);
            assert_eq!(predicted[1], 0.);
            assert_eq!(c.inject(None, dt), Some(c.smooth));
            assert_eq!(c.lead, 0.);
            assert_eq!(c.glance, 0.);
        }
    }

    #[test]
    fn small_movements_and_a_spike_after_noise_do_not_trigger_glance() {
        let dt = Duration::from_millis(30);
        for sign in [-1., 1.] {
            let mut c = Capture::simulated(None);
            for _ in 0..15 {
                c.inject(Some([0.; 2]), dt);
            }
            // Small sustained movement, a held glance with sub-degree noise,
            // then a one-frame excursion in the same direction as that noise.
            for degrees in [0.4_f64, 1.0, 1.9, 2.4, 2.1, 2.3, 2.8, 17.0, 2.8, 2.2, 2.0] {
                c.inject(Some([sign * degrees.to_radians(), 0.]), dt);
                assert_eq!((c.glance, c.lead), (0., 0.), "yaw {degrees}");
            }
        }
    }

    #[test]
    fn rejects_one_frame_spikes_on_both_axes() {
        let mut c = Capture::new(Some(Calibration::default()));
        for value in [0., 0., 0., 1., 0., 0., -1., 0., 0.] {
            assert_eq!(frame(&mut c, Some([value, -value])), Some([0.; 2]));
        }
    }

    #[test]
    fn pitch_settles_with_alternating_noise_and_still_follows_a_nod() {
        let mut c = Capture::new(Some(Calibration::default()));
        let mut peak = 0.0_f64;
        for i in 0..96 {
            let pitch = [0.045, 0.038, -0.042, -0.04, 0.015, -0.016][i % 6];
            let y = frame(&mut c, Some([0., pitch])).unwrap()[1];
            if i >= 32 {
                peak = peak.max(y.abs());
            }
        }
        assert!(peak < 0.035, "pitch peak {peak}");
        for _ in 0..6 {
            frame(&mut c, Some([0., -0.24]));
        }
        assert!(c.smooth[1] < -0.85);
    }

    #[test]
    fn follows_a_small_sustained_turn_without_waiting_for_a_large_error() {
        let mut current = 0.;
        for _ in 0..6 {
            current = follow(current, 0.12, 0.016, false);
        }
        assert!((0.05..0.12).contains(&current), "travel {current}");
    }

    #[test]
    fn steadies_an_off_center_pose_and_follows_a_turn() {
        // Camera at 33 Hz with two display updates per frame.
        let mut current = 0.4;
        let mut previous = [0.4; 2];
        let mut peak = 0.0_f64;
        for i in 0..108 {
            let raw = 0.4 + [0.08, -0.05, 0.06, -0.08, 0.05, -0.06][i % 6];
            let t = median(raw, previous[0], previous[1]);
            previous = [raw, previous[0]];
            for _ in 0..2 {
                current = follow(current, t, 0.015, false);
                peak = peak.max((current - 0.4).abs());
            }
        }
        assert!(peak < 0.01, "peak jitter {peak}");
        for _ in 0..4 {
            let t = median(-0.6, previous[0], previous[1]);
            previous = [-0.6, previous[0]];
            for _ in 0..2 {
                current = follow(current, t, 0.015, false);
            }
        }
        assert!(current < -0.48, "turn reached {current}");
    }
}

#[cfg(test)]
mod benchmark;
