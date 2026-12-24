//! Relative host timing for seated sideways leans. No files or game output.
use head_camera::{Camera, Tracker};
use std::{
    io,
    sync::mpsc,
    time::{Duration, Instant},
};

const PROMPTS: [&str; 9] = [
    "Center",
    "Lean left",
    "Center",
    "Lean right",
    "Center",
    "Lean left",
    "Center",
    "Lean right",
    "Center",
];
const PERIOD: f64 = 2.;
type Trace = Vec<(f64, f64)>;

fn median(mut xs: Vec<f64>) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    Some((xs[(xs.len() - 1) / 2] + xs[xs.len() / 2]) * 0.5)
}
fn endpoint(trace: &Trace, end: f64) -> Option<(f64, f64)> {
    let xs: Vec<_> = trace
        .iter()
        .filter(|(t, _)| *t >= end - 0.55 && *t < end)
        .map(|p| p.1)
        .collect();
    if xs.len() < 9 {
        return None;
    }
    let center = median(xs.clone())?;
    Some((
        center,
        median(xs.iter().map(|x| (x - center).abs()).collect())?,
    ))
}
// Linear interpolation only between adjacent valid readings. Require a second
// reading past threshold and reject gaps wider than a normal frame interval.
fn movement(trace: &Trace, start: f64, k: f64) -> Option<(f64, f64, f64)> {
    let (a, noise) = endpoint(trace, start)?;
    let (b, jitter) = endpoint(trace, start + PERIOD)?;
    let delta = b - a;
    if delta.abs() < 0.025 || delta.abs() < 8. * noise.max(jitter) {
        return None;
    }
    let w = trace.windows(3).find(|w| {
        let [x, y, z] = [w[0], w[1], w[2]].map(|p| (p.1 - a) / delta);
        w[0].0 >= start - 0.05 && w[2].0 < start + PERIOD && x < k && y >= k && z >= k
    })?;
    if w[1].0 - w[0].0 > 0.05 || w[2].0 - w[1].0 > 0.05 {
        return None;
    }
    let t = w[0].0 + (w[1].0 - w[0].0) * (a + k * delta - w[0].1) / (w[1].1 - w[0].1);
    Some((t, delta, jitter / delta.abs() * 100.))
}

// Continuous comparison over short stretches that remain visible in both streams.
// Compare changes over 90 ms. Never bridge a missing frame.
fn lag(eyes: &Trace, ir: &Trace) -> Option<(i32, f64, usize)> {
    let value = |t: f64| {
        let i = ir.partition_point(|p| p.0 < t);
        let &(a, x) = ir.get(i.checked_sub(1)?)?;
        let &(b, y) = ir.get(i)?;
        (b - a <= 0.05 && b > a).then_some(x + (y - x) * (t - a) / (b - a))
    };
    let pairs: Vec<_> = eyes
        .windows(4)
        .filter(|w| w.windows(2).all(|p| p[1].0 - p[0].0 < 0.05))
        .filter(|w| w[3].0 - w[0].0 > 0.07)
        .collect();
    (-100..=100)
        .filter_map(|ms| {
            let offset = ms as f64 / 1000.;
            let (mut xx, mut xy, mut yy, mut n) = (0., 0., 0., 0);
            for w in &pairs {
                if let (Some(a), Some(b)) = (value(w[0].0 + offset), value(w[3].0 + offset)) {
                    let x = w[3].1 - w[0].1;
                    let y = b - a;
                    xx += x * x;
                    xy += x * y;
                    yy += y * y;
                    n += 1;
                }
            }
            (n > 40 && xx > 0.001 && yy > 0.001).then(|| (ms, xy / (xx * yy).sqrt(), n))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn main() -> io::Result<()> {
    let mut model = Tracker::new()?;
    let mut camera = Camera::open()?;
    let (tx, rx) = mpsc::sync_channel(1);
    let start = Instant::now();
    let reader = std::thread::spawn(move || -> io::Result<_> {
        let mut eyes = Trace::new();

        let mut dropped = 0;
        for (count, prompt) in PROMPTS.into_iter().enumerate() {
            println!("{prompt}");
            while start.elapsed() < Duration::from_secs_f64(PERIOD * (count + 1) as f64) {
                let image = camera.observe_frame(|at, e| {
                    if let [Some(l), Some(r)] = e.raw {
                        let x = 0.5 * (l[0] / l[2] + r[0] / r[2]);
                        eyes.push(((at - start).as_secs_f64(), x));
                    }
                })?;
                match tx.try_send((Instant::now(), image)) {
                    Ok(()) => {}
                    Err(mpsc::TrySendError::Full(_)) => dropped += 1,
                    Err(_) => return Err(io::Error::other("IR worker stopped")),
                }
            }
        }
        Ok((eyes, dropped))
    });
    let mut ir = Trace::new();
    let mut ready = Trace::new();
    let mut cost = vec![];
    for (at, mut image) in rx {
        image.enhance();
        if let Some(p) = model.pose(&image)? {
            let end = Instant::now();
            let x = -(p.eyes[0][0] + p.eyes[1][0]) / (image.width as f64 * 2.);
            ir.push(((at - start).as_secs_f64(), x));
            ready.push(((end - start).as_secs_f64(), x));
            cost.push((end - at).as_secs_f64() * 1000.);
        }
    }
    let (eyes, dropped) = reader.join().unwrap()?;
    println!(
        "Valid samples: EyeChip {}, IR {}, queue drops {dropped}, median IR processing ms {:?}",
        eyes.len(),
        ir.len(),
        median(cost)
    );
    println!(
        "EyeChip lead (ms), correlation and valid windows vs arrival {:?}, vs IR output {:?}",
        lag(&eyes, &ir),
        lag(&eyes, &ready)
    );
    for level in [0.2, 0.5, 0.8] {
        let mut leads = vec![];
        let (mut jitter, mut other) = (vec![], vec![]);
        for i in 1..PROMPTS.len() {
            let t = i as f64 * PERIOD;
            if let (Some((eye, dx, j)), Some((pose, dy, k))) =
                (movement(&eyes, t, level), movement(&ready, t, level))
                && dx * dy > 0.
            {
                leads.push((pose - eye) * 1000.);
                jitter.push(j);
                other.push(k);
            }
        }
        println!(
            "{}% paired {}/8, earlier {} median lead ms {:?}, held MAD % chip {:?} IR {:?}",
            level * 100.,
            leads.len(),
            leads.iter().filter(|v| **v > 0.).count(),
            median(leads),
            median(jitter),
            median(other)
        );
    }
    Ok(())
}

#[test]
fn detects_lag_and_rejects_missing_transition() {
    let trace = |lag: f64| {
        (0..400)
            .map(|i| {
                let t = i as f64 / 100.;
                (t, ((t - 2.2 - lag) * 2.).clamp(0., 1.))
            })
            .collect::<Trace>()
    };
    let a = movement(&trace(0.), 2., 0.5).unwrap().0;
    let mut b = trace(0.03);
    assert!((movement(&b, 2., 0.5).unwrap().0 - a - 0.03).abs() < 1e-8);
    b.retain(|p| p.0 < 2.4 || p.0 > 2.6);
    assert!(movement(&b, 2., 0.5).is_none());
}

#[test]
fn continuous_lag_sign() {
    let trace = |lag: f64| {
        (0..180)
            .map(|i| {
                let t = i as f64 * 0.03;
                (t, ((t - lag) * 7.).sin() * 0.1)
            })
            .collect::<Trace>()
    };
    assert_eq!(lag(&trace(0.), &trace(0.03)).unwrap().0, 30);
    assert_eq!(lag(&trace(0.03), &trace(0.)).unwrap().0, -30);
}
