use crate::debug_log;
use crate::game_output::Mode;
use crate::live::Live;
use head_motion::{MAX_PITCH, MAX_YAW, Pose, screen_response, sender::Sender};
use std::{io, time::Instant};

#[derive(Default)]
pub struct Motion {
    pub live: Option<Live>,
    pub sender: Option<Sender>,
    pub mode: Mode,
    discovery: Option<head_motion::tobii::Discovery>,
    pub error: Option<String>,
    pub last: Pose,
    pub was_connected: bool,
    pub game_connected: bool,
    transmitting: bool,
    response: Response,
}

impl Motion {
    pub fn reset_response(&mut self) {
        self.response = Response::default();
    }

    pub fn start_output(&mut self, display: Option<[u32; 2]>) -> io::Result<()> {
        debug_log::record(format_args!(
            "output_start_requested mode={} display={display:?}",
            self.mode.log_name()
        ));
        let sender = match self.mode {
            Mode::TrackIr => Sender::open()?,
            Mode::NativeTobii => {
                let size = display.ok_or_else(|| io::Error::other("Game display unavailable."))?;
                let sender = Sender::open_on(head_motion::wire::NATIVE_PORT)?;
                self.discovery = Some(
                    head_motion::tobii::Discovery::open_logged(size, |event| {
                        debug_log::record(format_args!("tobii_discovery event={event:?}"));
                    })
                    .map_err(|e| {
                        io::Error::other(format!("Could not start Native Tobii discovery. {e}"))
                    })?,
                );
                sender
            }
        };
        self.sender = Some(sender);
        debug_log::record(format_args!("output_started mode={}", self.mode.log_name()));
        Ok(())
    }

    pub fn stop(&mut self, reason: &str) {
        self.reset_response();
        if let Some(sender) = self.sender.take() {
            debug_log::record(format_args!(
                "output_stopped mode={} reason={reason} acknowledged={}",
                self.mode.log_name(),
                self.game_connected
            ));
            let _ = sender.send(Pose::default());
        }
        self.discovery = None;
        self.transmitting = false;
        self.game_connected = false;
        self.was_connected = false;
    }

    pub fn tick(
        &mut self,
        [sx, sy, zone, curve, smoothing]: [f64; 5],
        invert: [bool; 2],
        paused: bool,
    ) -> io::Result<String> {
        if self
            .discovery
            .as_ref()
            .is_some_and(|service| !service.running())
        {
            self.stop("discovery-worker-exited");
            self.error = Some("Native Tobii discovery stopped. Start output to retry.".into());
        }
        let profile = [sx, sy, zone];
        let shape = |v| softened(v, zone / 100., curve / 100.);
        let (pose, available, mut state) = match &mut self.live {
            Some(Live::Infrared(camera)) => match camera.poll()? {
                Some([x, y]) => (
                    camera_response(shape(x), shape(y), profile),
                    true,
                    "Tracking".to_string(),
                ),
                None => (Pose::default(), false, "Looking for face".into()),
            },
            Some(Live::External(feed)) => match feed.poll()? {
                Some(p) => (
                    screen_response(shape(p.yaw / MAX_YAW), shape(-p.pitch / MAX_PITCH), profile),
                    true,
                    "UDP input".into(),
                ),
                None => (Pose::default(), false, "Waiting for UDP".into()),
            },
            None => (Pose::default(), false, "Tracker off".into()),
        };
        self.last = if paused || !available {
            self.reset_response();
            Pose::default()
        } else {
            self.response.update(pose, smoothing, Instant::now())
        };
        if let Some(sender) = &mut self.sender {
            let connected = sender.connected();
            if connected != self.game_connected {
                debug_log::record(format_args!(
                    "game_ack mode={} state={} paused={paused} input_available={available}",
                    self.mode.log_name(),
                    if connected { "received" } else { "expired" }
                ));
                self.game_connected = connected;
            }
            self.was_connected |= self.game_connected;
            if !paused && available {
                // The native Tobii camera interprets pitch in the opposite
                // direction from TrackIR. Apply the profile on top of that.
                let invert_pitch = invert[1] ^ (self.mode == Mode::NativeTobii);
                sender.send(Pose {
                    yaw: if invert[0] {
                        -self.last.yaw
                    } else {
                        self.last.yaw
                    },
                    pitch: if invert_pitch {
                        -self.last.pitch
                    } else {
                        self.last.pitch
                    },
                })?;
                if !self.transmitting {
                    debug_log::record(format_args!(
                        "pose_sending mode={} state=active",
                        self.mode.log_name()
                    ));
                    self.transmitting = true;
                }
                state.push_str(if self.game_connected {
                    " · Game connected"
                } else if self.was_connected {
                    " · No game response"
                } else {
                    " · Waiting for game"
                });
            } else if self.transmitting {
                sender.send(Pose::default())?;
                self.transmitting = false;
                debug_log::record(format_args!(
                    "pose_sending mode={} state=suspended reason={}",
                    self.mode.log_name(),
                    if paused {
                        "paused"
                    } else {
                        "input-unavailable"
                    }
                ));
            }
        }
        if paused {
            state = "Paused".into();
        }
        Ok(state)
    }
}

// A calibrated travel is one unit. Compress large turns progressively so
// increased sensitivity does not cause a hard stop near the center.
fn camera_response(x: f64, y: f64, [sx, sy, zone]: [f64; 3]) -> Pose {
    let axis = |v: f64, k: f64| {
        let travel = (v.abs() - zone / 100.).max(0.);
        v.signum() * (travel * k / 50.).tanh()
    };
    Pose {
        yaw: axis(x, sx) * MAX_YAW,
        pitch: axis(y, sy) * MAX_PITCH,
    }
}

#[test]
fn turns_beyond_calibration_still_move() {
    let pose = |x| camera_response(x, x, [60., 50., 6.]);
    assert_eq!(pose(0.05), Pose::default());
    assert!(pose(1.3).yaw > pose(1.).yaw);
    assert!(pose(-1.3).pitch < pose(-1.).pitch);
}

// Reduce the slope at the dead-zone boundary. At full travel both the
// value and slope join the original mapping, including extended turns.
fn softened(v: f64, zone: f64, amount: f64) -> f64 {
    let t = ((v.abs() - zone) / (1. - zone)).clamp(0., 1.);
    v - (v.abs() - zone).max(0.).copysign(v) * amount * (1. - t).powi(2)
}

#[derive(Default)]
struct Response {
    at: Option<Instant>,
    first: Pose,
    output: Pose,
}

impl Response {
    fn update(&mut self, target: Pose, smoothing: f64, now: Instant) -> Pose {
        let dt = self
            .at
            .replace(now)
            .map_or(0.016, |last| now.duration_since(last).as_secs_f64());
        if smoothing == 0. {
            self.first = target;
            self.output = target;
            return target;
        }
        // Exact step of two identical low-pass stages in series. A turn
        // starts gently and settles without overshoot regardless of GTK cadence.
        let ratio = dt / (smoothing * 0.001);
        let decay = (-ratio).exp();
        let advance = |first: &mut f64, output: &mut f64, goal: f64| {
            let delta = *first - goal;
            *output = goal + (*output - goal + ratio * delta) * decay;
            *first = goal + delta * decay;
            if (*output - goal).abs() < 0.0001 && (*first - goal).abs() < 0.0001 {
                *output = goal;
                *first = goal;
            }
        };
        advance(&mut self.first.yaw, &mut self.output.yaw, target.yaw);
        advance(&mut self.first.pitch, &mut self.output.pitch, target.pitch);
        self.output
    }
}

#[test]
fn curve_preserves_neutral_direction_and_full_travel() {
    for sign in [-1., 1.] {
        for x in [0., 0.06, 1., 1.4] {
            assert_eq!(softened(sign * x, 0.06, 0.75), sign * x);
        }
        let mut previous = 0.;
        for i in 1..=100 {
            let x = i as f64 / 100.;
            let mapped = sign * softened(sign * x, 0.06, 1.);
            assert!(mapped >= previous && mapped <= x);
            previous = mapped;
        }
    }
    assert!(softened(0.2, 0.06, 0.5) < 0.16);
}

#[test]
fn smoothing_reduces_jitter_and_settles_without_overshoot() {
    use std::time::Duration;
    let mut response = Response::default();
    let mut now = Instant::now();
    let mut step = |yaw, ms, amount| {
        now += Duration::from_millis(ms);
        response.update(Pose { yaw, pitch: -yaw }, amount, now)
    };
    step(20., 16, 0.);
    let mut peak: f64 = 0.;
    for i in 0..120 {
        let p = step(if i % 6 < 3 { 21. } else { 19. }, 16, 45.);
        if i >= 60 {
            peak = peak.max((p.yaw - 20.).abs());
        }
    }
    eprintln!("Off-center jitter peak {peak:.3} degrees");
    assert!(peak < 0.2);
    step(0., 16, 0.);
    let mut end = 0.;
    for _ in 0..12 {
        let p = step(60., 16, 45.);
        assert!(p.yaw >= end && p.yaw <= 60. && p.pitch == -p.yaw);
        end = p.yaw;
    }
    assert!(end > 54.);
    step(0., 16, 0.);
    assert!((step(60., 192, 45.).yaw - end).abs() < 1e-9);
    assert_eq!(step(0., 16, 0.), Pose::default());
}
