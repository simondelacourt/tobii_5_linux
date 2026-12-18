//! Camera angles in degrees. Positive yaw looks right and positive pitch looks up.
//! Each game adapter must verify its own axis conventions.

pub mod sender;
pub mod tobii;
pub mod wire;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub yaw: f64,
    pub pitch: f64,
}

pub const MAX_YAW: f64 = 85.;
pub const MAX_PITCH: f64 = 60.;

/// Map normalized screen movement (right and down positive) using the
/// horizontal sensitivity, vertical sensitivity and dead zone percentages.
pub fn screen_response(x: f64, y: f64, [horizontal, vertical, dead_zone]: [f64; 3]) -> Pose {
    let axis = |value: f64, sensitivity: f64| {
        value.signum() * ((value.abs() - dead_zone / 100.).max(0.) * sensitivity / 50.).min(1.)
    };
    Pose {
        yaw: axis(x, horizontal) * MAX_YAW,
        pitch: axis(-y, vertical) * MAX_PITCH,
    }
}

/// Absolute camera commands bypass the profile so adapter tests are repeatable.
pub fn test_sequence() -> impl Iterator<Item = (std::time::Duration, Pose)> {
    let neutral = Pose::default();
    [
        Pose {
            yaw: 20.,
            pitch: 0.,
        },
        Pose {
            yaw: -20.,
            pitch: 0.,
        },
        Pose {
            yaw: 0.,
            pitch: 10.,
        },
        Pose {
            yaw: 0.,
            pitch: -10.,
        },
    ]
    .into_iter()
    .flat_map(move |pose| [neutral, pose])
    .chain([neutral])
    .map(|pose| (std::time::Duration::from_secs(2), pose))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_preserves_direction_and_limits() {
        let settings = [100., 50., 10.];
        assert_eq!(screen_response(-0.1, 0.05, settings), Pose::default());
        let pose = screen_response(0.6, -0.6, settings);
        assert_eq!(
            pose,
            Pose {
                yaw: 85.,
                pitch: 30.
            }
        );
        assert_eq!(
            screen_response(-1., 1., [100., 100., 0.]),
            Pose {
                yaw: -85.,
                pitch: -60.
            }
        );
    }

    #[test]
    fn output_probe_isolates_each_axis_and_recenters() {
        let steps: Vec<_> = test_sequence().collect();
        assert_eq!(steps.len(), 9);
        for (i, (hold, pose)) in steps.iter().enumerate() {
            assert_eq!(*hold, std::time::Duration::from_secs(2));
            if i % 2 == 0 {
                assert_eq!(*pose, Pose::default());
            }
        }
        let turns: Vec<_> = steps
            .iter()
            .skip(1)
            .step_by(2)
            .map(|(_, p)| (p.yaw, p.pitch))
            .collect();
        assert_eq!(turns, [(20., 0.), (-20., 0.), (0., 10.), (0., -10.)]);
    }
}
