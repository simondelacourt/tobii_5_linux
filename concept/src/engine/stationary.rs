//! Aggregate spread by time scale. Retain one prior value per signal to
//! measure consecutive changes. Never bridge missing detections.
use crate::capture::Preview;
use head_camera::Tracker;
use head_motion::Pose;
use std::io;

#[derive(Default)]
struct Moments {
    n: u32,
    mean: f64,
    m2: f64,
}
impl Moments {
    fn push(&mut self, value: f64) {
        self.n += 1;
        let delta = value - self.mean;
        self.mean += delta / f64::from(self.n);
        self.m2 += delta * (value - self.mean);
    }
}

#[derive(Default)]
struct Signal {
    total: Moments,
    second: Moments,
    bucket: u64,
    within: f64,
    previous: Option<f64>,
    steps: u32,
    squared_steps: f64,
}
impl Signal {
    fn push(&mut self, bucket: u64, value: Option<f64>) {
        let last = std::mem::replace(&mut self.previous, value);
        let Some(value) = value else { return };
        if let Some(last) = last {
            self.steps += 1;
            self.squared_steps += (value - last).powi(2);
        }
        if bucket != self.bucket {
            self.within += self.second.m2;
            self.bucket = bucket;
            self.second = Moments::default();
        }
        self.total.push(value);
        self.second.push(value);
    }

    fn metrics(&self) -> [f64; 4] {
        let n = f64::from(self.total.n);
        let within = self.within + self.second.m2;
        [
            (self.total.m2 / n).sqrt(),
            ((self.total.m2 - within).max(0.) / n).sqrt(),
            (within / n).sqrt(),
            (self.squared_steps / f64::from(self.steps)).sqrt(),
        ]
    }
}

const LABELS: [&str; 12] = [
    "EyeChip X/Y mm",
    "EyeChip depth / eye separation mm",
    "IR eyelids midpoint px",
    "raw IR deg",
    "paired raw deg",
    "paired fixed crop deg",
    "raw minus fixed deg",
    "stabilized % travel",
    "output deg",
    "baseline crop deg",
    "paired baseline deg",
    "paired adaptive deg",
];
pub(super) struct Measurements {
    fixed: Tracker,
    baseline: Tracker,
    signals: [[Signal; 2]; LABELS.len()],
}

impl Measurements {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            fixed: Tracker::new()?,
            baseline: Tracker::new()?,
            signals: Default::default(),
        })
    }
    pub fn observe(
        &mut self,
        second: u64,
        frame: Preview,
        raw: Option<[f64; 2]>,
        filtered: [f64; 2],
        output: Pose,
    ) -> io::Result<()> {
        let pair = match frame.chip.unwrap_or_default().raw {
            [Some(a), Some(b)] => Some((a, b)),
            _ => None,
        };
        let midpoint = |(a, b): ([f64; 3], [f64; 3])| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        let depth = pair.map(|(a, b)| {
            [
                (a[2] + b[2]) / 2.,
                (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]),
            ]
        });
        let eyes = frame
            .eyelids
            .map(|[a, b]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]);
        let angles = raw.map(|p| p.map(f64::to_degrees));
        let paired = angles.zip(
            self.fixed
                .stationary_pose(&frame.image)?
                .map(|p| p.angles.map(f64::to_degrees)),
        );
        let baseline = self
            .baseline
            .baseline_pose(&frame.image)?
            .map(|p| p.angles.map(f64::to_degrees));
        let observations = [
            pair.map(midpoint),
            depth,
            eyes,
            angles,
            paired.map(|p| p.0),
            paired.map(|p| p.1),
            paired.map(|(a, b)| [a[0] - b[0], a[1] - b[1]]),
            Some(filtered.map(|x| x * 100.)),
            Some([output.yaw, output.pitch]),
            baseline,
            angles.and(baseline),
            baseline.and(angles),
        ];
        for (axes, point) in self.signals.iter_mut().zip(observations) {
            for (i, s) in axes.iter_mut().enumerate() {
                s.push(second, point.map(|v| v[i]));
            }
        }
        Ok(())
    }
    pub fn report(&self) {
        println!(
            "Each axis: overall SD, between-second SD, within-second SD, successive change RMS"
        );
        for (label, [x, y]) in LABELS.into_iter().zip(&self.signals) {
            println!(
                "{label} n={} {:.3?} {:.3?}",
                x.total.n,
                x.metrics(),
                y.metrics()
            );
        }
    }
}

#[test]
fn separates_slow_offsets_from_steps_and_skips_gaps() {
    let mut s = Signal::default();
    for (sec, v) in [
        (0, Some(1.)),
        (0, Some(3.)),
        (0, None),
        (1, Some(5.)),
        (1, Some(7.)),
    ] {
        s.push(sec, v);
    }
    assert_eq!(s.steps, 2);
    assert_eq!(s.metrics(), [5f64.sqrt(), 2., 1., 2.]);
}
