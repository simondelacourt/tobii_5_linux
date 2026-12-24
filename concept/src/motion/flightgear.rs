//! Camera-free comparison with the Flight Lab triangular yaw test.
//! Run only with the parked test aircraft and the readback protocol enabled.
use super::*;
use crate::capture::Capture;
use std::{net::UdpSocket, thread, time::Duration};

struct Report {
    received: Instant,
    values: [f64; 6],
    sequence: i32,
    fps: f64,
}
fn report(socket: &UdpSocket) -> io::Result<Report> {
    let mut b = [0; 61];
    let (n, from) = socket.recv_from(&mut b)?;
    let received = Instant::now();
    if n != 60 || !from.ip().is_loopback() {
        return Err(io::Error::other("Unexpected FlightGear report"));
    }
    let read = |i: usize| f64::from_ne_bytes(b[i..i + 8].try_into().unwrap());
    Ok(Report {
        received,
        values: std::array::from_fn(|i| read(8 * i)),
        sequence: i32::from_ne_bytes(b[48..52].try_into().unwrap()),
        fps: read(52),
    })
}
fn percentile(a: &mut [f64], p: f64) -> f64 {
    a.sort_by(f64::total_cmp);
    a[((a.len() - 1) as f64 * p).round() as usize]
}

#[test]
#[ignore = "moves the active FlightGear pilot view via localhost"]
fn flightgear_readback() -> io::Result<()> {
    let rx = UdpSocket::bind(("127.0.0.1", 5549))?;
    rx.set_read_timeout(Some(Duration::from_secs(2)))?;
    let initial = report(&rx)?.values;
    let sender = Sender::flightgear()?;
    // Check add-on translation and automatic release before measuring yaw.
    sender.send_pose(
        Pose {
            yaw: 4.,
            pitch: -2.,
        },
        Some((1., [50., 30., -70.])),
    )?;
    let stop = Instant::now() + Duration::from_secs(2);
    let mut seen = false;
    while Instant::now() < stop {
        let r = report(&rx)?;
        if r.sequence == 1 && (r.values[3] - initial[3] + 0.05).abs() < 0.001 {
            println!("Pilot view initial {initial:?} shifted {:?}", r.values);
            for (j, d) in [4., 2., 1., -0.05, 0.03, -0.07].iter().enumerate() {
                assert!((r.values[j] - initial[j] - d).abs() < 0.01);
            }
            seen = true;
            break;
        }
    }
    assert!(seen, "No pilot offset from the add-on");
    let stop = Instant::now() + Duration::from_secs(2);
    while Instant::now() < stop {
        let r = report(&rx)?;
        if (0..6).all(|j| (r.values[j] - initial[j]).abs() < 0.001) {
            seen = false;
            break;
        }
    }
    assert!(!seen, "View failed to return after lost input");
    println!("Seat restored");
    let mut times = vec![Instant::now(); 2];
    let mut fps = Vec::new();
    let mut delays = Vec::new();
    let mut previous = 1;
    let mut reports = Vec::new();
    rx.set_nonblocking(true)?;
    let drain = || -> io::Result<Vec<Report>> {
        let mut frames = Vec::new();
        loop {
            match report(&rx) {
                Ok(r) => frames.push(r),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        Ok(frames)
    };
    for (speed, count) in [(3, 1), (12, 3), (60, 3)] {
        let half: i32 = 360 / speed;
        let mut rows = Vec::new();
        for trial in 0..count {
            let sign = if trial % 2 == 0 { 1. } else { -1. };
            let mut camera = Capture::simulated(None);
            let mut limiter = TurnLimit::default();
            let mut response = Response::default();
            let start = Instant::now() + Duration::from_millis(650);
            reports.clear();
            for frame in -18..=2 * half + 18 {
                let t = frame as f64 / 30.;
                let angle = sign * (half - (half - frame).abs()).max(0) as f64 * speed as f64 / 30.;
                let mut x = 0.;
                for sub in [0., 0.016, 0.032] {
                    let due = start - Duration::from_millis(610)
                        + Duration::from_secs_f64(t + 0.610 + sub);
                    loop {
                        for r in drain()? {
                            if r.sequence > previous && (r.sequence as usize) < times.len() {
                                delays.push(
                                    r.received
                                        .duration_since(times[r.sequence as usize])
                                        .as_secs_f64()
                                        * 1000.,
                                );
                                previous = r.sequence;
                            }
                            if r.received >= start {
                                let v = sign
                                    * ((r.values[0] - initial[0] + 180.).rem_euclid(360.) - 180.);
                                reports.push((
                                    r.received.duration_since(start).as_secs_f64() * 1000.,
                                    v,
                                ));
                                fps.push(r.fps);
                            }
                        }
                        if Instant::now() >= due {
                            break;
                        }
                        thread::sleep(Duration::from_micros(300));
                    }
                    if sub == 0. {
                        x = camera
                            .inject(
                                Some([angle.to_radians(), 0.]),
                                Duration::from_secs_f64(1. / 30.),
                            )
                            .map_or(0., |p| p[0]);
                    }
                    // Unit small-angle gain, zero user dead zone and curve.
                    let sx = 50. * 0.35_f64.to_degrees() / MAX_YAW;
                    let mapped = camera_response(
                        camera_yaw(x, 0., 0., Mode::FlightGear),
                        0.,
                        [sx, 50., 0.],
                        Mode::FlightGear,
                    );
                    let now = Instant::now();
                    let goal = limiter.camera(mapped, 55., now, camera.glance);
                    let output = response.infrared(goal, 55., now, camera.glance);
                    times.push(now);
                    sender.send(output)?;
                }
            }
            let first = |limit| {
                reports
                    .iter()
                    .find(|r| r.1 >= limit)
                    .map_or(f64::NAN, |r| r.0)
            };
            let peak = reports.iter().map(|r| r.1).fold(0., f64::max);
            assert!(peak > 0.5, "Camera did not follow turn");
            let reversal = 12000. / speed as f64;
            rows.push([
                first(0.5),
                first(6.) - reversal / 2.,
                first(peak) - reversal,
                peak,
            ]);
        }
        let medians: [f64; 4] = std::array::from_fn(|i| {
            percentile(&mut rows.iter().map(|r| r[i]).collect::<Vec<_>>(), 0.5)
        });
        println!("{speed} deg/s onset mid reversal peak {medians:.2?} trials {rows:.2?}");
    }
    sender.send(Pose::default())?;
    println!(
        "FPS {:.1} matched {} UDP ms median {:.2} p95 {:.2}",
        percentile(&mut fps, 0.5),
        delays.len(),
        percentile(&mut delays, 0.5),
        percentile(&mut delays, 0.95)
    );
    Ok(())
}
