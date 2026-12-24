use crate::capture::Capture;
use head_motion::{Pose, wire::MAX_AGE_MS};
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::{Duration, Instant},
};
fn decode(data: &[u8]) -> Option<Pose> {
    if data.len() != 48 {
        return None;
    }
    let yaw = f64::from_le_bytes(data[24..32].try_into().ok()?);
    let pitch = f64::from_le_bytes(data[32..40].try_into().ok()?);
    (yaw.abs() <= 180. && pitch.abs() <= 180.).then_some(Pose { yaw, pitch })
}

pub enum Live {
    Infrared(Box<Capture>),
    External(External),
}
impl Live {
    pub fn open(wake: std::thread::Thread, support_camera: bool) -> io::Result<Self> {
        if let Ok(value) = std::env::var("HEAD_MOTION_INPUT_PORT") {
            let port = value.parse().map_err(io::Error::other)?;
            if port == 0 || port == head_motion::wire::PORT {
                return Err(io::Error::other("Choose a separate input port."));
            }
            let input = UdpSocket::bind((Ipv4Addr::LOCALHOST, port))?;
            input.set_nonblocking(true)?;
            Ok(Self::External(External {
                input,
                last: None,
                center: Pose::default(),
            }))
        } else {
            Ok(Self::Infrared(Box::new(Capture::open(
                wake,
                support_camera,
            )?)))
        }
    }
    pub fn toggle_recenter(&mut self) {
        match self {
            Self::Infrared(camera) => camera.toggle_recenter(),
            Self::External(feed) => {
                if let Some((_, pose)) = feed.last {
                    feed.center = pose;
                }
            }
        }
    }
}

pub struct External {
    input: UdpSocket,
    last: Option<(Instant, Pose)>,
    center: Pose,
}
impl External {
    pub fn poll(&mut self) -> io::Result<Option<Pose>> {
        let mut data = [0; 49];
        for _ in 0..64 {
            match self.input.recv(&mut data) {
                Ok(len) => {
                    if let Some(pose) = decode(&data[..len]) {
                        self.last = Some((Instant::now(), pose));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        self.last = self
            .last
            .filter(|(t, _)| t.elapsed() <= Duration::from_millis(MAX_AGE_MS));
        Ok(self.last.map(|(_, p)| Pose {
            yaw: p.yaw - self.center.yaw,
            pitch: p.pitch - self.center.pitch,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_six_double_packets() {
        let mut data = [0; 49];
        data[24..32].copy_from_slice(&12.5_f64.to_le_bytes());
        data[32..40].copy_from_slice(&(-7.0_f64).to_le_bytes());
        assert_eq!(
            decode(&data[..48]),
            Some(Pose {
                yaw: 12.5,
                pitch: -7.
            })
        );
        assert_eq!(decode(&data[..47]), None);
        assert_eq!(decode(&data), None);
        data[24..32].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(decode(&data[..48]), None);
    }
}
