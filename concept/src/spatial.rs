//! Session-relative roll and lean. Never persist camera coordinates.
use head_camera::Spatial;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Lean {
    samples: VecDeque<Spatial>,
    last: Option<Instant>,
    center: Option<Spatial>,
    output: [f64; 4],
}

impl Lean {
    pub fn observe(&mut self, at: Instant, point: Spatial) {
        if self
            .last
            .is_some_and(|last| at.saturating_duration_since(last) > Duration::from_millis(140))
        {
            self.samples.clear();
        }
        self.last = Some(at);
        self.samples.push_back(point);
        if self.samples.len() > 11 {
            self.samples.pop_front();
        }
        if self.center.is_none() && self.samples.len() == 11 {
            self.recenter();
        }
    }

    pub fn recenter(&mut self) {
        if self.samples.len() >= 5 {
            self.center = Some(Spatial {
                roll: self.middle(|p| p.roll),
                origin: std::array::from_fn(|i| self.middle(|p| p.origin[i])),
                pixels_per_mm: self.middle(|p| p.pixels_per_mm),
            });
        } else {
            self.center = None;
        }
        self.output = [0.; 4];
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
            for i in 0..4 {
                let mut axis = rows.map(|row| row[i]);
                axis.sort_unstable_by(f64::total_cmp);
                let value = axis[2];
                let zone = [1.5, 5., 5., 15.][i];
                let limit = [45., 250., 200., 300.][i];
                goal[i] = (value.abs() - zone).clamp(0., limit).copysign(value);
            }
        }
        for (i, (value, target)) in self.output.iter_mut().zip(goal).enumerate() {
            let tau = if i == 3 { 0.15 } else { 0.085 };
            *value += (target - *value) * (1. - (-dt / tau).exp());
        }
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
        lean.observe(now, if i == 12 { moved } else { center });
        lean.update(now, 0.03);
    }
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
    for _ in 0..25 {
        now += Duration::from_millis(30);
        lean.observe(now, moved);
        lean.update(now, 0.03);
    }
    let (roll, [x, y, z]) = lean.pose().unwrap();
    assert!(roll > 9. && x > 44. && y > 19. && z < -80.);
    lean.update(now + Duration::from_millis(560), 0.03);
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
    for _ in 0..15 {
        now += Duration::from_millis(80);
        lean.observe(now, moved);
        lean.update(now, 0.03);
    }
    assert!(lean.pose().unwrap().0 > 8.);
    lean.recenter();
    lean.update(now, 0.03);
    assert_eq!(lean.pose(), Some((0., [0.; 3])));
}
