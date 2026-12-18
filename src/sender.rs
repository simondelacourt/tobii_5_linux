//! Nonblocking native output to the local game receiver.
use crate::{
    Pose,
    wire::{PORT, Sample},
};
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Sender(UdpSocket, Option<Instant>, u16);

impl Sender {
    pub fn open() -> io::Result<Self> {
        Self::open_on(PORT)
    }

    pub fn open_on(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Self(socket, None, port))
    }

    pub fn connected(&mut self) -> bool {
        let mut buf = [0; 5];
        for _ in 0..32 {
            let Ok((len, peer)) = self.0.recv_from(&mut buf) else {
                break;
            };
            if peer.port() == self.2
                && peer.ip() == Ipv4Addr::LOCALHOST
                && &buf[..len] == crate::wire::ACK
            {
                self.1 = Some(Instant::now());
            }
        }
        self.1
            .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
    }

    pub fn send(&self, pose: Pose) -> io::Result<()> {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_millis() as u64;
        let sample = Sample {
            time,
            yaw: pose.yaw as f32,
            pitch: pose.pitch as f32,
        };
        self.0
            .send_to(&sample.encode(), (Ipv4Addr::LOCALHOST, self.2))?;
        Ok(())
    }
}
