use crate::placement::Calibration;
use head_camera::{Camera, Image, Tracker};
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Observation {
    at: Instant,
    signal: Option<[f64; 2]>,
    image: Image,
}

pub struct Capture {
    inbox: Arc<Mutex<Option<io::Result<Observation>>>>,
    pub image: Option<Image>,
    history: VecDeque<(Instant, [f64; 2])>,
    pub calibration: Calibration,
    centered: bool,
    face_visible: bool,
    smooth: [f64; 2],
    last_tick: Instant,
}

impl Capture {
    pub fn start() -> io::Result<Self> {
        let capture = Self::new(Calibration::load());
        let inbox = &capture.inbox;
        let worker = Arc::downgrade(inbox);
        std::thread::Builder::new()
            .name("tobii-ir".into())
            .spawn(move || {
                let run = || -> io::Result<()> {
                    let mut model = Tracker::new()?;
                    let mut camera = Camera::open()?;
                    while worker.strong_count() > 0 {
                        let mut image = camera.next_image()?;
                        let at = Instant::now();
                        image.enhance();
                        let signal = model.direction(&image)?;
                        if let Some(inbox) = worker.upgrade() {
                            *inbox.lock().unwrap() = Some(Ok(Observation { at, signal, image }));
                        }
                    }
                    Ok(())
                };
                if let Err(e) = run()
                    && let Some(inbox) = worker.upgrade()
                {
                    *inbox.lock().unwrap() = Some(Err(e));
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
            face_visible: false,
            inbox: Arc::new(Mutex::new(None)),
            image: None,
            history: VecDeque::new(),
            calibration: saved.unwrap_or_default(),
            centered: saved.is_some(),
            smooth: [0.; 2],
            last_tick: Instant::now(),
        }
    }

    pub fn sample_since(&self, since: Instant) -> Option<[f64; 2]> {
        let &(last, _) = self.history.back()?;
        if !self.face_visible
            || self.history.front()?.0 < since
            || last.elapsed() > Duration::from_millis(120)
            || self.history.len() < 10
        {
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

    pub fn apply(&mut self, calibration: Calibration) {
        self.calibration = calibration;
        self.centered = true;
        self.smooth = [0.; 2];
    }

    pub fn recenter(&mut self) {
        if let Some(center) = self
            .history
            .front()
            .and_then(|(at, _)| self.sample_since(*at))
        {
            self.calibration.center = center;
            self.centered = true;
            self.smooth = [0.; 2];
        }
    }

    pub fn poll(&mut self) -> io::Result<Option<[f64; 2]>> {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().min(0.05);
        self.last_tick = now;
        if let Some(frame) = self.inbox.lock().unwrap().take() {
            let frame = frame?;
            self.image = Some(frame.image);
            self.face_visible = frame.signal.is_some();
            if let Some(signal) = frame.signal {
                if self.history.back().is_some_and(|(at, _)| {
                    frame.at.duration_since(*at) > Duration::from_millis(120)
                }) {
                    self.history.clear();
                }
                self.history.push_back((frame.at, signal));
                while self.history.len() > 14 {
                    self.history.pop_front();
                }
            }
        }
        self.history
            .retain(|(at, _)| at.elapsed() < Duration::from_millis(550));
        if !self.centered {
            self.recenter();
        }
        if !self.centered {
            return Ok(None);
        }
        let Some(&(stamp, _)) = self.history.back() else {
            self.smooth = [0.; 2];
            return Ok(None);
        };
        let lost = stamp.elapsed() > Duration::from_millis(140);
        // Use distinct camera frames, even when GTK polls the same frame twice.
        let target = if lost {
            [0.; 2]
        } else {
            let mut recent = self
                .history
                .iter()
                .rev()
                .take(3)
                .map(|(_, raw)| self.calibration.map(*raw));
            let (Some(a), Some(b), Some(c)) = (recent.next(), recent.next(), recent.next()) else {
                return Ok(Some(self.smooth));
            };
            std::array::from_fn(|i| median(a[i], b[i], c[i]))
        };
        for (value, t) in self.smooth.iter_mut().zip(target) {
            *value = follow(*value, t, dt, lost);
        }
        Ok(Some(self.smooth))
    }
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
        let tau = 0.025 + 0.22 / (1. + (travel / 0.11).powi(5));
        (travel.copysign(delta), tau)
    };
    current + step * (1. - (-dt / tau).exp())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(c: &mut Capture, signal: Option<[f64; 2]>) -> Option<[f64; 2]> {
        let at = Instant::now();
        c.last_tick = at - Duration::from_millis(16);
        let image = Image {
            width: 1,
            height: 1,
            stride: 1,
            pixels: vec![0],
        };
        *c.inbox.lock().unwrap() = Some(Ok(Observation { at, signal, image }));
        c.poll().unwrap()
    }
    #[test]
    fn lost_face_cannot_calibrate_and_returns_to_neutral() {
        let mut c = Capture::new(None);
        let start = Instant::now();
        assert_eq!(frame(&mut c, None), None);
        for _ in 0..10 {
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
    fn rejects_one_frame_spikes_on_both_axes() {
        let mut c = Capture::new(Some(Calibration::default()));
        for value in [0., 0., 0., 1., 0., 0., -1., 0., 0.] {
            assert_eq!(frame(&mut c, Some([value, -value])), Some([0.; 2]));
        }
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
