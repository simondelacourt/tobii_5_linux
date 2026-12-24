use crate::capture::Recenter;
use crate::debug_log;
use crate::game_output::Mode;
use crate::live::Live;
use head_motion::{MAX_PITCH, MAX_YAW, Pose, screen_response, sender::Sender};
use std::{io, time::Instant};

#[derive(Default)]
pub struct Motion {
    pub settings: crate::engine::Settings,
    pub label: String,
    pub live: Option<Live>,
    pub sender: Option<Sender>,
    pub mode: Mode,
    discovery: Option<head_motion::tobii::Discovery>,
    pub error: Option<String>,
    pub last: Pose,
    pub extra: Option<(f32, [f32; 3])>,
    pub was_connected: bool,
    pub game_connected: bool,
    transmitting: bool,
    response: Response,
    turn: TurnLimit,
    #[cfg(test)]
    pub comparison: Option<Comparison>,
}

impl Motion {
    /// Cockpit and calibration can open the input without a game sender.
    pub fn ensure_input(&mut self, wake: &std::thread::Thread) -> bool {
        if self.live.is_some() {
            return true;
        }
        self.error = None;
        match Live::open(wake.clone(), self.mode != Mode::FlightGear) {
            Ok(source) => {
                self.live = Some(source);
                debug_log::record(format_args!("tracker_started"));
                wake.unpark();
                true
            }
            Err(error) => {
                debug_log::record(format_args!("tracker_start_failed error={error}"));
                self.error = Some(error.to_string());
                false
            }
        }
    }

    pub fn stop_tracking(&mut self, reason: &str) {
        self.stop(reason);
        self.live = None;
        self.last = Pose::default();
        self.extra = None;
        self.label = "Tracker off".into();
        debug_log::record(format_args!("tracker_stopped"));
    }

    pub fn recenter_status(&self) -> Recenter {
        match &self.live {
            Some(Live::Infrared(camera)) => camera.recenter,
            _ => Recenter::Idle,
        }
    }

    pub fn cancel_recenter(&mut self) {
        if let Some(Live::Infrared(camera)) = &mut self.live {
            camera.recenter = Recenter::Idle;
        }
    }

    pub fn toggle_recenter(&mut self) {
        if self.settings.paused {
            return;
        }
        if let Some(live) = &mut self.live {
            live.toggle_recenter();
            if matches!(live, Live::External(_)) {
                self.reset_response();
            }
        }
    }

    pub fn reset_response(&mut self) {
        self.response = Response::default();
        #[cfg(test)]
        if let Some(c) = &mut self.comparison {
            c.rc5 = Response::default();
        }
        self.turn = TurnLimit::default();
    }

    pub fn select_mode(&mut self, mode: Mode) {
        if self.sender.is_some() || self.mode == mode {
            return;
        }
        debug_log::record(format_args!(
            "mode_changed source=radio from={} to={} output_active={}",
            self.mode.log_name(),
            mode.log_name(),
            self.sender.is_some()
        ));
        self.reset_response();
        if mode == Mode::FlightGear
            && let Some(Live::Infrared(c)) = &mut self.live
        {
            c.support = None;
        }
        self.mode = mode;
        self.error = mode.save().err().map(|error| {
            debug_log::record(format_args!("mode_save_failed error={:?}", error.kind()));
            format!("Could not save output mode. {error}")
        });
    }

    pub fn start_output(&mut self, display: Option<[u32; 2]>) -> io::Result<()> {
        debug_log::record(format_args!(
            "output_start_requested mode={} display={display:?}",
            self.mode.log_name()
        ));
        let sender = match self.mode {
            Mode::TrackIr => Sender::open()?,
            Mode::FlightGear => Sender::flightgear()?,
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

    pub fn command(&self) -> Pose {
        self.mapped_command(self.settings.invert)
    }

    fn mapped_command(&self, invert: [bool; 2]) -> Pose {
        let invert_pitch = invert[1] ^ (self.mode == Mode::NativeTobii);
        Pose {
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
        }
    }

    pub fn tick(
        &mut self,
        [sx, sy, zone, curve, smoothing]: [f64; 5],
        invert: [bool; 2],
        paused: bool,
        spatial: bool,
    ) -> io::Result<String> {
        if self
            .discovery
            .as_ref()
            .is_some_and(|service| !service.running())
        {
            self.stop("discovery-worker-exited");
            self.error = Some("Native Tobii discovery stopped. Start tracking to retry.".into());
        }
        let profile = [sx, sy, zone];
        let shape = |v| softened(v, zone / 100., curve / 100.);
        let pending = self.recenter_status().pending();
        let (pose, available, mut state) = match &mut self.live {
            Some(Live::Infrared(camera)) => match camera.poll()? {
                Some([x, y]) => (
                    camera_response(
                        camera_yaw(x, zone, curve, self.mode),
                        shape(y),
                        profile,
                        self.mode,
                    ),
                    true,
                    "Tracking".to_string(),
                ),
                None if camera.centering() && camera.face_in_view() => {
                    (Pose::default(), false, "Centering · Hold still".into())
                }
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
        if pending && matches!(self.recenter_status(), Recenter::Centered(_)) {
            self.reset_response();
        }
        self.last = if paused || !available {
            self.reset_response();
            Pose::default()
        } else {
            let now = Instant::now();
            if let Some(Live::Infrared(c)) = &self.live {
                let target = self.turn.camera(pose, smoothing, now, c.glance);
                let output = self.response.infrared(target, smoothing, now, c.glance);
                #[cfg(test)]
                if let Some(c) = &mut self.comparison {
                    c.observe(target, output, smoothing, now);
                }
                output
            } else {
                self.response.update(pose, smoothing, now)
            }
        };
        self.extra = match &self.live {
            Some(Live::Infrared(camera))
                if (spatial || self.settings.roll) && !paused && available =>
            {
                camera.lean.pose().map(|(r, p)| {
                    (
                        if self.settings.roll { r } else { 0. },
                        if spatial { p } else { [0.; 3] },
                    )
                })
            }
            _ => None,
        };
        let command = self.mapped_command(invert);
        let filter_end = Instant::now();
        if let Some(sender) = &mut self.sender {
            let connected = self.mode != Mode::FlightGear && sender.connected();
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
                sender.send_pose(command, self.extra)?;
                if !self.transmitting {
                    debug_log::record(format_args!(
                        "pose_sending mode={} state=active",
                        self.mode.log_name()
                    ));
                    self.transmitting = true;
                }
                state.push_str(if self.mode == Mode::FlightGear {
                    " · Sending to FlightGear"
                } else if self.game_connected {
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
        if let Some(Live::Infrared(camera)) = &mut self.live {
            camera.timing.finish(filter_end, filter_end.elapsed());
        }
        if paused {
            state = format!("Paused · {}", self.mode.label());
        }
        Ok(state)
    }
}

// Games using native head angles apply a second camera response. Keep
// more of the initial yaw slope without changing the configured end angle.
fn camera_yaw(x: f64, zone: f64, curve: f64, mode: Mode) -> f64 {
    let factor = if mode == Mode::NativeTobii { 0.5 } else { 1. };
    softened(x, zone / 100., curve / 100. * factor)
}

#[test]
fn native_small_turns_start_earlier_with_the_same_dead_zone_and_reach() {
    for sign in [-1., 1.] {
        let yaw = |x, mode| camera_yaw(sign * x, 10., 75., mode) * sign;
        for x in [0., 0.1, 1., 1.4] {
            assert_eq!(yaw(x, Mode::NativeTobii), yaw(x, Mode::TrackIr));
        }
        assert!(yaw(0.2, Mode::NativeTobii) > yaw(0.2, Mode::TrackIr));
        assert_eq!(yaw(0.2, Mode::TrackIr), softened(0.2, 0.1, 0.75));
    }
}

// A calibrated travel is one unit. Compress large turns progressively so
// increased sensitivity does not cause a hard stop near the center.
fn camera_response(x: f64, y: f64, [sx, sy, zone]: [f64; 3], mode: Mode) -> Pose {
    let axis = |v: f64, k: f64| {
        let travel = (v.abs() - zone / 100.).max(0.);
        v.signum() * (travel * k / 50.).tanh()
    };
    // Games apply their own yaw gain to native head poses. Reserve the
    // top of the slider for games configured with little or no gain.
    let yaw_gain = match mode {
        Mode::TrackIr | Mode::FlightGear => sx,
        Mode::NativeTobii => sx * (sx / 100.).powi(2),
    };
    Pose {
        yaw: axis(x, yaw_gain) * MAX_YAW,
        pitch: axis(y, sy) * MAX_PITCH,
    }
}

#[test]
fn short_downward_calibration_does_not_defeat_center_dead_zone() {
    let c = crate::placement::Calibration::fit(
        [0.4, 0.6],
        [
            [0., 0.],
            [-0.32, -0.025],
            [0.44, -0.09],
            [0.04, 0.155],
            [-0.04, -0.07],
        ],
    )
    .unwrap();
    let output = |degrees: f64, zone: f64| {
        let [_, y] = c.tracking_map([0., degrees.to_radians()]);
        camera_response(
            0.,
            softened(y, zone / 100., 0.75),
            [40., 35., zone],
            Mode::TrackIr,
        )
        .pitch
    };
    for sign in [-1., 1.] {
        assert_eq!(output(sign * 1.5, 10.), 0.);
        assert_eq!(output(sign * 3., 30.), 0.);
        assert!(sign * output(sign * 7., 30.) > 5.);
    }
    assert!((output(2., 10.) + output(-2., 10.)).abs() < 1e-8);
}

#[test]
fn turns_beyond_calibration_still_move() {
    let pose = |x| camera_response(x, x, [60., 50., 6.], Mode::TrackIr);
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

// Limit the angle entering the output filter. This bounds speed
// without building up a queue of old poses when a turn reverses.
#[derive(Default)]
struct TurnLimit {
    at: Option<Instant>,
    pose: Pose,
}

impl TurnLimit {
    #[cfg(test)]
    fn update(&mut self, goal: Pose, smoothing: f64, now: Instant) -> Pose {
        self.camera(goal, smoothing, now, 0.)
    }
    fn camera(&mut self, goal: Pose, smoothing: f64, now: Instant, glance: f64) -> Pose {
        let dt = self
            .at
            .replace(now)
            .map_or(0.016, |at| now.duration_since(at).as_secs_f64().min(0.05));
        if smoothing == 0. {
            self.pose = goal;
        } else {
            // A confirmed glance temporarily raises the yaw speed limit.
            // Pitch keeps the selected limit even during rapid turns.
            let fraction = dt / (smoothing * 0.008);
            let approach =
                |value: f64, target: f64, limit: f64| value + (target - value).clamp(-limit, limit);
            self.pose.yaw = approach(
                self.pose.yaw,
                goal.yaw,
                MAX_YAW * fraction * (1. + 2. * glance),
            );
            self.pose.pitch = approach(self.pose.pitch, goal.pitch, MAX_PITCH * fraction);
        }
        self.pose
    }
}

#[test]
fn native_camera_leaves_yaw_gain_to_the_game() {
    let pose = |mode, gain| camera_response(1., -1., [gain, 50., 6.], mode);
    let native = pose(Mode::NativeTobii, 60.);
    let track = pose(Mode::TrackIr, 60.);
    assert!((32. ..34.).contains(&native.yaw));
    assert!((68. ..70.).contains(&track.yaw));
    assert_eq!(native.pitch, track.pitch);
    assert_eq!(pose(Mode::NativeTobii, 100.), pose(Mode::TrackIr, 100.));
}

#[test]
fn bounded_turns_reverse_immediately_and_settle_at_any_frame_rate() {
    use std::time::Duration;
    let goal = Pose {
        yaw: MAX_YAW,
        pitch: -MAX_PITCH,
    };
    let start = Instant::now();
    for ms in [8, 16, 32] {
        let mut limiter = TurnLimit::default();
        limiter.update(Pose::default(), 45., start);
        let mut now = start;
        for _ in 0..(160 / ms) {
            now += Duration::from_millis(ms);
            limiter.update(goal, 45., now);
        }
        let p = limiter.pose;
        assert!((p.yaw / MAX_YAW - 160. / 360.).abs() < 1e-8);
        assert!((p.pitch / MAX_PITCH + 160. / 360.).abs() < 1e-8);
        now += Duration::from_secs(2);
        let back = limiter.update(Pose::default(), 45., now);
        assert!(back.yaw < p.yaw && back.yaw > 0.);
        for _ in 0..(512 / ms) {
            now += Duration::from_millis(ms);
            limiter.update(goal, 45., now);
        }
        assert_eq!(limiter.pose, goal);
        assert_eq!(limiter.update(Pose::default(), 0., now), Pose::default());
    }
}

#[derive(Default)]
struct Response {
    at: Option<Instant>,
    first: Pose,
    output: Pose,
}

impl Response {
    // Camera tracking already has a median and adaptive stabilization.
    // Keep a single continuous-time low-pass after the slew limit.
    fn infrared(&mut self, goal: Pose, smoothing: f64, now: Instant, glance: f64) -> Pose {
        let dt = self
            .at
            .replace(now)
            .map_or(0.016, |last| now.duration_since(last).as_secs_f64());
        // The camera confirms quick turns with two agreeing increments.
        // During that window only, shorten the yaw time constant by up to
        // 2x. The normal filter resumes on a hold, reversal or stale frame.
        let step = |value: f64, target: f64, speed: f64| {
            if smoothing == 0. || (target - value).abs() < 0.0001 {
                target
            } else {
                let alpha = -(-dt * speed / (smoothing * 0.001)).exp_m1();
                value + (target - value) * alpha
            }
        };
        self.output = Pose {
            yaw: step(self.output.yaw, goal.yaw, 1. + glance),
            pitch: step(self.output.pitch, goal.pitch, 1.),
        };
        self.output
    }

    // External UDP sources keep the original two-stage response.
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
        // starts gently and settles without overshoot regardless of output cadence.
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

#[test]
fn compare_ir_response_with_rc5_at_70_percent() {
    use std::time::Duration;
    let start = Instant::now();
    for ms in [8, 16, 32] {
        let mut old = Response::default();
        let mut new = Response::default();
        let mut limit = TurnLimit::default();
        let mut half = [None; 2];
        let mut peak = [0.0_f64; 2];
        let mut errors = [0.0_f64; 2];
        for i in 0..=3200 / ms {
            let time = i * ms;
            let at = start + Duration::from_millis(time);
            let input = if i == 0 {
                0.
            } else if time <= 1600 {
                10.
            } else if (time / 96) % 2 == 0 {
                10.1
            } else {
                9.9
            };
            let goal = limit.update(
                Pose {
                    yaw: input,
                    pitch: -input * MAX_PITCH / MAX_YAW,
                },
                70.,
                at,
            );
            for (j, p) in [old.update(goal, 70., at), new.infrared(goal, 70., at, 0.)]
                .into_iter()
                .enumerate()
            {
                assert!((p.yaw / MAX_YAW + p.pitch / MAX_PITCH).abs() < 0.00001);
                if p.yaw >= 5. {
                    half[j].get_or_insert(time);
                }
                if time <= 1600 {
                    assert!((0. ..=10.).contains(&p.yaw));
                }
                if time == 1600 {
                    assert_eq!(p.yaw, 10.);
                }
                if time >= 2000 {
                    peak[j] = peak[j].max((p.yaw - 10.).abs());
                    errors[j] += (p.yaw - 10.).powi(2);
                }
            }
        }
        let rms = errors.map(|x| (x / ((3200 / ms) - (1999 / ms)) as f64).sqrt());
        eprintln!(
            "{ms} ms interval, RC5 vs single stage: half {:?} ms, jitter RMS {:?}, peak {:?}",
            half, rms, peak
        );
        assert!(half[1].unwrap() < half[0].unwrap());
        assert!(peak[1] < 0.08);
        assert_eq!(
            new.infrared(Pose::default(), 0., start + Duration::from_secs(4), 0.),
            Pose::default()
        );
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Comparison {
    rc5: Response,
    count: u32,
    stats: [[(f64, f64); 2]; 3],
}

#[cfg(test)]
impl Comparison {
    fn observe(&mut self, target: Pose, output: Pose, smoothing: f64, now: Instant) {
        let baseline = self.rc5.update(target, smoothing, now);
        self.count += 1;
        for (axes, pose) in self.stats.iter_mut().zip([target, baseline, output]) {
            for ((mean, sum), value) in axes.iter_mut().zip([pose.yaw, pose.pitch]) {
                let delta = value - *mean;
                *mean += delta / f64::from(self.count);
                *sum += delta * (value - *mean);
            }
        }
    }

    pub fn reset_stats(&mut self) {
        self.count = 0;
        self.stats = Default::default();
    }

    pub fn report(&self) {
        assert!(self.count > 0);
        for (label, axes) in [
            "before final smoothing",
            "RC5 smoothing",
            "Phase 1 smoothing",
        ]
        .into_iter()
        .zip(self.stats)
        {
            let rms = axes.map(|(_, sum)| (sum / f64::from(self.count)).sqrt());
            println!("{label} yaw/pitch RMS degrees={rms:.4?}");
        }
    }
}

#[cfg(test)]
mod glance;

#[cfg(test)]
mod flightgear;
