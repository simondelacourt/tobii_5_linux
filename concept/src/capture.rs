use crate::placement::Calibration;
use head_camera::{Camera, Image, Tracker};
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

struct Observation {
    spatial: Option<head_camera::Spatial>,
    at: Instant,
    signal: Option<[f64; 2]>,
    image: Image,
}

struct Recovery {
    origin: [f64; 2],
    filtered: [f64; 2],
    elapsed: f64,
}

pub struct Capture {
    pub lean: crate::spatial::Lean,
    inbox: Arc<Mutex<Option<io::Result<Observation>>>>,
    pub image: Option<Image>,
    history: VecDeque<(Instant, [f64; 2])>,
    pub calibration: Calibration,
    centered: bool,
    pub using_saved: bool,
    face_visible: bool,
    smooth: [f64; 2],
    recovery: Option<Recovery>,
    last_tick: Instant,
}

impl Capture {
    pub fn start() -> io::Result<Self> {
        let capture = Self::new(Calibration::enabled());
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
                        let pose = model.pose(&image)?;
                        let signal = pose.map(|p| p.angles);
                        let spatial = pose.and_then(|p| p.spatial);
                        if let Some(inbox) = worker.upgrade() {
                            *inbox.lock().unwrap() = Some(Ok(Observation {
                                at,
                                signal,
                                image,
                                spatial,
                            }));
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
            lean: Default::default(),
            face_visible: false,
            inbox: Arc::new(Mutex::new(None)),
            image: None,
            history: VecDeque::new(),
            calibration: saved.unwrap_or_default(),
            centered: saved.is_some(),
            using_saved: saved.is_some(),
            smooth: [0.; 2],
            recovery: None,
            last_tick: Instant::now(),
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
        self.calibration = saved.unwrap_or_default();
        self.using_saved = saved.is_some();
        self.centered = saved.is_some();
        self.history.clear();
        self.lean = Default::default();
        self.smooth = [0.; 2];
        self.recovery = None;
    }

    pub fn centering(&self) -> bool {
        !self.centered
    }

    pub fn recenter(&mut self) {
        self.try_center(false);
    }

    pub fn stable_center(&self) -> Option<[f64; 2]> {
        // Use distinct camera samples. Reject a sweep even if its midpoint
        // looks straight ahead. Never move the reference during recovery.
        const N: usize = 12;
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

    fn try_center(&mut self, automatic: bool) {
        let Some(center) = self.stable_center() else {
            return;
        };
        // Avoid centering on a mirror glance. Manual centering also works
        // with a tracker mounted well off to one side.
        if automatic && center[0].abs() > 0.32 {
            return;
        }
        self.lean.recenter();
        self.calibration.center = center;
        self.centered = true;
        self.smooth = [0.; 2];
        self.recovery = None;
    }

    pub fn poll(&mut self) -> io::Result<Option<[f64; 2]>> {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f64().min(0.05);
        self.last_tick = now;
        if let Some(frame) = self.inbox.lock().unwrap().take() {
            let frame = frame?;
            if let Some(point) = frame.spatial {
                self.lean.observe(frame.at, point);
            }
            self.image = Some(frame.image);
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
                self.history.push_back((frame.at, signal));
                while self.history.len() > 14 {
                    self.history.pop_front();
                }
            } else if !self.centered {
                self.history.clear();
            }
        }
        self.lean.update(now, dt);
        self.history
            .retain(|(at, _)| at.elapsed() < Duration::from_millis(550));
        if !self.centered {
            self.try_center(true);
        }
        if !self.centered {
            return Ok(None);
        }
        let Some(&(stamp, _)) = self.history.back() else {
            self.smooth = [0.; 2];
            self.recovery = None;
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
                .take(7)
                .map(|(_, raw)| self.calibration.tracking_map(*raw));
            let (Some(a), Some(b), Some(c)) = (recent.next(), recent.next(), recent.next()) else {
                return Ok(Some(self.smooth));
            };
            let yaw = median(a[0], b[0], c[0]);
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
            for (value, t) in self.smooth.iter_mut().zip(target) {
                *value = follow(*value, t, dt, lost);
            }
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
        // Reduce lag progressively as movement builds. A steep transition
        // here makes small turns stick and then catch up in a rush.
        let tau = 0.022 + 0.32 / (1. + (travel / 0.06).powi(3));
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
        *c.inbox.lock().unwrap() = Some(Ok(Observation {
            at,
            signal,
            image,
            spatial: None,
        }));
        c.poll().unwrap()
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
        let start = Instant::now();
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
