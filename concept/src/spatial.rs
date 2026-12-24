//! Session-relative roll and lean. Never persist camera coordinates.
use head_camera::{Eyes, Spatial};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Lean {
    samples: VecDeque<Spatial>,
    rotations: VecDeque<[f64; 2]>,
    rotation_center: [f64; 2],
    held: [f64; 4],
    last: Option<Instant>,
    center: Option<Spatial>,
    eyes: VecDeque<Option<[f64; 3]>>,
    eye_center: Option<[f64; 3]>,
    last_trusted: Option<Instant>,
    output: [f64; 4],
}

// Match the existing image-relative axes. Tracker X points toward the
// wearer's right, opposite image X. Both sources use positive Z away.
fn eye_position(eyes: Eyes) -> Option<[f64; 3]> {
    let [Some(a), Some(b)] = eyes.raw else {
        return None;
    };
    let separation = (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]);
    if !(35.0..=90.0).contains(&separation)
        || ![a[2], b[2]].iter().all(|z| (200.0..=1500.0).contains(z))
    {
        return None;
    }
    Some([-(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., (a[2] + b[2]) / 2.])
}

impl Lean {
    pub fn observe(&mut self, at: Instant, point: Spatial, chip: Option<Eyes>, angles: [f64; 2]) {
        if self
            .last
            .is_some_and(|last| at.saturating_duration_since(last) > Duration::from_millis(140))
        {
            self.samples.clear();
            self.rotations.clear();
            self.eyes.clear();
        }
        self.last = Some(at);
        self.samples.push_back(point);
        self.rotations.push_back(angles);
        let pair = chip.and_then(eye_position);

        self.eyes.push_back(pair);
        if self.samples.len() > 11 {
            self.samples.pop_front();
            self.rotations.pop_front();
            self.eyes.pop_front();
        }
        if self.center.is_none() && self.samples.len() == 11 {
            self.recenter();
        }
    }

    pub fn recenter(&mut self) {
        if self.samples.len() >= 5 {
            self.rotation_center = std::array::from_fn(|i| self.rotation_median(i, 11));
            self.center = Some(Spatial {
                roll: self.middle(|p| p.roll),
                origin: std::array::from_fn(|i| self.middle(|p| p.origin[i])),
                pixels_per_mm: self.middle(|p| p.pixels_per_mm),
            });
        } else {
            self.center = None;
        }
        // Choose one translation source until recenter. Never jump between
        // face size and eye depth on a blink (see tobii-linux in ATTRIBUTION).
        self.last_trusted = None;
        self.eye_center = self
            .eyes
            .back()
            .copied()
            .flatten()
            .and_then(|_| self.eye_median(5, 11));
        self.output = [0.; 4];
        self.held = [0.; 4];
    }

    fn rotation_median(&self, axis: usize, count: usize) -> f64 {
        let n = self.rotations.len().min(count);
        let mut values = [0.; 11];
        for (v, p) in values.iter_mut().zip(self.rotations.iter().rev().take(n)) {
            *v = p[axis];
        }
        values[..n].sort_unstable_by(f64::total_cmp);
        values[n / 2]
    }

    fn eye_median(&self, minimum: usize, window: usize) -> Option<[f64; 3]> {
        let mut points = [[0.; 3]; 11];
        let mut n = 0;
        for p in self.eyes.iter().rev().take(window).flatten().copied() {
            points[n] = p;
            n += 1;
        }
        if n < minimum {
            return None;
        }
        Some(std::array::from_fn(|i| {
            points[..n].sort_unstable_by(|a, b| a[i].total_cmp(&b[i]));
            points[n / 2][i]
        }))
    }

    fn middle(&self, f: impl Fn(Spatial) -> f64) -> f64 {
        let mut values = [0.; 11];
        for (dst, sample) in values.iter_mut().zip(&self.samples) {
            *dst = f(*sample);
        }
        let n = self.samples.len();
        values[..n].sort_unstable_by(f64::total_cmp);
        values[n / 2]
    }

    pub fn update(&mut self, now: Instant, dt: f64) {
        let (Some(last), Some(center)) = (self.last, self.center) else {
            return;
        };
        let age = now.saturating_duration_since(last);
        if age >= Duration::from_millis(550) {
            self.output = [0.; 4];
            self.held = [0.; 4];
            return;
        }
        let mut goal = [0.; 4];
        if age <= Duration::from_millis(140) {
            if self.samples.len() < 5 {
                return;
            }
            let mut rows = [[0.; 4]; 5];
            for (row, p) in rows.iter_mut().zip(self.samples.iter().rev()) {
                *row = p.relative_to(center);
            }
            let trusted = self
                .eyes
                .back()
                .copied()
                .flatten()
                .and_then(|_| self.eye_median(3, 5));
            if trusted.is_some() {
                self.last_trusted = Some(last);
            }
            // The face and eyes move around the neck during a turn. Allow
            // more motion within neutral instead of subtracting a predicted
            // displacement (which could invent an opposite lean). Match the
            // translation median window so a turn and its return stay aligned.
            let turn = (self.rotation_median(0, 5) - self.rotation_center[0])
                .abs()
                .min(1.4);
            let nod = (self.rotation_median(1, 5) - self.rotation_center[1])
                .abs()
                .min(1.);
            let zones = [
                2. + 18. * turn.sin(),
                7. + 98. * turn.sin(),
                8. + 85. * nod.sin(),
                18. + 105. * (1. - turn.cos()) + 190. * nod.sin(),
            ];
            for i in 0..4 {
                let mut axis = rows.map(|row| row[i]);
                axis.sort_unstable_by(f64::total_cmp);
                let value = match (i, self.eye_center, trusted) {
                    // Face scale changed more during a nod than a forward
                    // lean in the guided test. Only use measured eye depth.
                    (3, None, _) => 0.,
                    (0, _, _) | (_, None, _) => axis[2],
                    (_, Some(origin), Some(current)) => current[i - 1] - origin[i - 1],
                    (_, Some(_), None) => {
                        // Hold through a short gap, then ease back to neutral.
                        if self.last_trusted.is_some_and(|t| {
                            now.saturating_duration_since(t) <= Duration::from_millis(140)
                        }) {
                            goal[i] = self.output[i];
                        }
                        continue;
                    }
                };
                let zone = zones[i];
                let limit = [45., 250., 200., 300.][i];
                // Recover the neutral allowance progressively on deliberate
                // leans, without amplifying motion close to the threshold.
                let base = [2., 7., 8., 18.][i];
                let excess = (value.abs() - zone).max(0.);
                let restored = base * (excess / (3. * base)).min(1.).powi(2);
                let target = (excess + restored).min(limit).copysign(value);
                // Suppress tiny reversals away from center too. Always release
                // completely at neutral and preserve the full travel limit.
                let band = [0.6, 2., 2., 5.][i];
                self.held[i] = if target == 0. {
                    0.
                } else {
                    self.held[i].clamp(target - band, target + band)
                };
                goal[i] = self.held[i];
            }
        }
        for (i, (value, target)) in self.output.iter_mut().zip(goal).enumerate() {
            let tau = if i == 3 { 0.15 } else { 0.085 };
            *value += (target - *value) * (1. - (-dt / tau).exp());
        }
    }

    pub fn depth_available(&self) -> bool {
        self.eye_center.is_some()
    }

    pub fn pose(&self) -> Option<(f32, [f32; 3])> {
        self.center?;
        let [roll, x, y, z] = self.output.map(|v| v as f32);
        Some((roll, [x, y, z]))
    }
}

#[test]
fn centers_filters_spikes_and_recovers_without_changing_reference() {
    let mut lean = Lean::default();
    let mut now = Instant::now();
    let center = Spatial {
        roll: 0.,
        origin: [0., 0.],
        pixels_per_mm: 0.3,
    };
    let moved = Spatial {
        roll: 0.2,
        origin: [18., -9.],
        pixels_per_mm: 0.36,
    };
    for i in 0..14 {
        now += Duration::from_millis(30);
        lean.observe(now, if i == 12 { moved } else { center }, None, [0.; 2]);
        lean.update(now, 0.03);
    }
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
    for _ in 0..25 {
        now += Duration::from_millis(30);
        lean.observe(now, moved, None, [0.; 2]);
        lean.update(now, 0.03);
    }
    let (roll, [x, y, z]) = lean.pose().unwrap();
    assert!(roll > 9. && x > 44. && y > 19. && z == 0.);
    lean.update(now + Duration::from_millis(560), 0.03);
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
    for _ in 0..15 {
        now += Duration::from_millis(80);
        lean.observe(now, moved, None, [0.; 2]);
        lean.update(now, 0.03);
    }
    assert!(lean.pose().unwrap().0 > 8.);
    lean.recenter();
    lean.update(now, 0.03);
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
}

#[test]
fn eye_position_rejects_bad_pairs_and_separates_nods_from_leans() {
    let pair = |x: f64, z: f64| Eyes {
        raw: [Some([x - 32., 0., z]), Some([x + 32., 0., z])],
        ..Default::default()
    };
    assert!(eye_position(Eyes::default()).is_none());
    assert!(eye_position(pair(0., f64::NAN)).is_none());
    let mut invalid = pair(0., 600.);
    invalid.raw[0] = invalid.raw[1];
    assert!(eye_position(invalid).is_none());
    let mut lean = Lean::default();
    let mut now = Instant::now();
    let mut step = |lean: &mut Lean, scale, chip| {
        now += Duration::from_millis(30);
        lean.observe(
            now,
            Spatial {
                roll: 0.,
                origin: [0., 0.],
                pixels_per_mm: scale,
            },
            chip,
            [0.; 2],
        );
        lean.update(now, 0.03);
    };
    for _ in 0..12 {
        step(&mut lean, 0.3, Some(pair(0., 600.)));
    }
    for _ in 0..18 {
        step(&mut lean, 0.36, Some(pair(0., 600.)));
    }
    assert_eq!(lean.pose().unwrap().1, [0.; 3]);
    for _ in 0..24 {
        step(&mut lean, 0.36, Some(pair(-30., 670.)));
    }
    let pos = lean.pose().unwrap().1;
    assert!(pos[0] > 24. && pos[2] > 50.);
    for _ in 0..4 {
        step(&mut lean, 0.36, None);
    }
    assert_eq!(lean.pose().unwrap().1, pos);
    for _ in 0..40 {
        step(&mut lean, 0.36, None);
    }
    assert!(lean.pose().unwrap().1[2].abs() < 0.1);
    for _ in 0..12 {
        step(&mut lean, 0.36, Some(pair(10., 610.)));
    }
    lean.recenter();
    step(&mut lean, 0.36, Some(pair(10., 610.)));
    assert_eq!(lean.pose().unwrap().1, [0.; 3]);
}

#[cfg(test)]
impl Lean {
    pub fn diagnostic(&self) -> Option<([f64; 4], Option<[f64; 3]>, bool)> {
        let mesh = self.samples.back()?.relative_to(self.center?);
        let eyes = self.eyes.back().copied().flatten();
        Some((mesh, eyes, self.eye_center.is_some()))
    }
}

#[test]
fn turns_and_nods_do_not_slide_the_seat_but_deliberate_lean_survives() {
    fn hold(angles: [f64; 2], x: f64, y: f64, z: f64) -> [f32; 3] {
        let mut lean = Lean::default();
        let start = Instant::now();
        for i in 0..55 {
            let at = start + Duration::from_millis(i * 30);
            let scale = if i < 15 { 1. } else { 600. / (600. + z) };
            let point = Spatial {
                roll: 0.,
                origin: if i < 15 {
                    [0., 0.]
                } else {
                    [x * scale, -y * scale]
                },
                pixels_per_mm: scale,
            };
            lean.observe(at, point, None, if i < 15 { [0.; 2] } else { angles });
            lean.update(at, 0.03);
        }
        lean.pose().unwrap().1
    }
    for sign in [-1., 1.] {
        assert_eq!(hold([sign * 0.52, 0.], -sign * 53.5, -5., 1.3), [0.; 3]);
        assert_eq!(hold([0., sign * 0.18], 1.3, 10.6, 49.7), [0.; 3]);
        let moved = hold([0., 0.], sign * 50., sign * 40., -90.);
        assert!(moved[0] * sign as f32 > 38. && moved[1] * sign as f32 > 28. && moved[2] == 0.);
    }
}
