use crate::live::Live;
use head_motion::{MAX_PITCH, MAX_YAW, Pose, screen_response, sender::Sender, test_sequence};
use std::{io, time::Instant};

#[derive(Default)]
pub struct Motion {
    pub live: Option<Live>,
    pub test: Option<Instant>,
    pub sender: Option<Sender>,
    pub error: Option<String>,
    pub last: Pose,
    transmitting: bool,
}

impl Motion {
    pub fn stop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Pose::default());
        }
        self.transmitting = false;
    }

    pub fn tick(
        &mut self,
        drag: (f64, f64),
        profile: [f64; 3],
        paused: bool,
    ) -> io::Result<String> {
        let (mut pose, available, mut state) = match &mut self.live {
            Some(Live::Infrared(camera)) => match camera.poll()? {
                Some([x, y]) => (camera_response(x, y, profile), true, "Tracking".to_string()),
                None => (Pose::default(), false, "Looking for face".into()),
            },
            Some(Live::External(feed)) => match feed.poll()? {
                Some(p) => (
                    screen_response(p.yaw / MAX_YAW, -p.pitch / MAX_PITCH, profile),
                    true,
                    "UDP input".into(),
                ),
                None => (Pose::default(), false, "Waiting for UDP".into()),
            },
            None => (
                screen_response(drag.0, drag.1, profile),
                true,
                "Preview".into(),
            ),
        };
        if let Some(start) = self.test {
            let mut elapsed = start.elapsed();
            let step = test_sequence().find(|(hold, _)| {
                if elapsed < *hold {
                    true
                } else {
                    elapsed -= *hold;
                    false
                }
            });
            if let Some((_, target)) = step {
                pose = target;
                state = "Test".into();
            } else {
                self.test = None;
            }
        }
        self.last = if paused { Pose::default() } else { pose };
        if let Some(sender) = &self.sender {
            if !paused && available {
                sender.send(self.last)?;
                self.transmitting = true;
                state.push_str(" · Sending");
            } else if self.transmitting {
                sender.send(Pose::default())?;
                self.transmitting = false;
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
