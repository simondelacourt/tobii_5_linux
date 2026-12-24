//! Synthetic head angles to output commands. No camera, sockets or GTK.
use super::*;
use crate::{capture::Capture, profiles::Profiles};
use std::time::Duration;

fn replay(values: [f64; 5], mode: Mode, sign: f64, phase: u64) -> [u64; 5] {
    let [sx, sy, zone, curve, smoothing] = values;
    let mut capture = Capture::simulated(None);
    let mut turn = TurnLimit::default();
    let mut response = Response::default();
    let start = Instant::now();
    let angle = 15_f64.to_radians();
    let map = |x| camera_response(camera_yaw(x, zone, curve, mode), 0., [sx, sy, zone], mode);
    let full = map(angle / 0.35).yaw;
    let mut times = [u64::MAX; 5];
    let mut peak = 0.0_f64;
    // Warm up for 600 ms, turn for 120 ms, hold 150 ms, return over 120 ms.
    for i in 0..62 {
        let ms = i * 30 + phase;
        let t = ms.saturating_sub(600);
        let fraction = (t.min(390 - t.min(390)) as f64 / 120.).min(1.);
        let Some([x, _]) = capture.inject(
            Some([sign * angle * fraction, 0.]),
            Duration::from_millis(30),
        ) else {
            continue;
        };
        for offset in [0, 16] {
            let at = start + Duration::from_millis(ms + offset);
            let goal = turn.camera(map(x), smoothing, at, capture.glance);
            let ratio = sign * response.infrared(goal, smoothing, at, capture.glance).yaw / full;
            peak = peak.max(ratio);
            assert!(ratio.is_finite());
            let elapsed = (ms + offset).saturating_sub(600);
            for (idx, level) in [0.1, 0.5, 0.9].into_iter().enumerate() {
                if ratio >= level {
                    times[idx] = times[idx].min(elapsed);
                }
            }
            if elapsed >= 270 && ratio <= 0.1 {
                times[3] = times[3].min(elapsed - 270);
            }
        }
    }
    times[4] = ((peak - 1.).max(0.) * 1000.).round() as u64;
    times
}

#[test]
fn glance_is_symmetric() {
    let profiles = Profiles::default();
    let settings = profiles.items[0].values;
    for mode in [Mode::NativeTobii, Mode::TrackIr] {
        for phase in (0..30).step_by(5) {
            let times = replay(settings, mode, 1., phase);
            assert_eq!(times, replay(settings, mode, -1., phase));
            assert!(
                times[2] < 270 && times[3] < 270 && times[4] <= 160,
                "{times:?}"
            );
        }
    }
}

#[test]
fn confirmed_turns_reach_the_target_quickly_with_limited_overshoot() {
    // At 33 Hz a 15° turn starts anywhere within the first camera frame.
    // Test the full sweep of onset phases, including a partial first step.
    let values = [61., 38., 2., 42., 32.];
    let runs: Vec<_> = (0..30)
        .map(|phase| replay(values, Mode::NativeTobii, 1., phase))
        .collect();
    for (i, limit) in [60, 88, 126, 124].into_iter().enumerate() {
        let mut times: Vec<_> = runs.iter().map(|r| r[i]).collect();
        times.sort_unstable();
        assert!(times[15] <= limit, "metric {i}: {times:?}");
    }
    assert!(runs.iter().all(|r| r[4] <= 80));
}

#[test]
fn quick_turns_leave_pitch_and_ordinary_yaw_smoothing_unchanged() {
    let mut control = Response::default();
    let mut adaptive = Response::default();
    let mut now = Instant::now();
    for (i, value) in [0.1, 0.3, -0.2, 0.4, 12., 22., 22., 21.]
        .into_iter()
        .enumerate()
    {
        now += Duration::from_millis(15);
        let goal = Pose {
            yaw: value,
            pitch: -value,
        };
        let reference = control.infrared(goal, 32., now, 0.);
        let fast = adaptive.infrared(goal, 32., now, if (4..=5).contains(&i) { 1. } else { 0. });
        assert_eq!(fast.pitch, reference.pitch);
        if i < 4 {
            assert_eq!(fast.yaw, reference.yaw);
        } else if i <= 5 {
            assert!(fast.yaw > reference.yaw && fast.yaw <= value);
        }
    }
}

#[test]
#[ignore = "reads the active profile and output mode"]
fn glance_profile() {
    let profiles = Profiles::load(&Profiles::path()).unwrap();
    let mut values = profiles.items[profiles.selected].values;
    for smoothing in [values[4], 0.] {
        values[4] = smoothing;
        let mode = Mode::load();
        let runs: Vec<_> = (0..30)
            .map(|phase| replay(values, mode, 1., phase))
            .collect();
        let metrics: [_; 5] = std::array::from_fn(|i| {
            let mut times: Vec<_> = runs.iter().map(|r| r[i]).collect();
            times.sort_unstable();
            [times[0], times[15], times[29]]
                .map(|t| {
                    if t == u64::MAX {
                        "missed".to_string()
                    } else {
                        t.to_string()
                    }
                })
                .join("/")
        });
        println!(
            "profile={values:?} mode={} min/median/max ms at 10%,50%,90%,return, overshoot per mille {metrics:?}",
            mode.log_name()
        );
    }
}
