//! Nonblocking native output to the local game receiver.
use crate::{
    Pose,
    wire::{PORT, Sample},
};
use std::{
    io,
    net::{Ipv4Addr, UdpSocket},
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Sender(UdpSocket);

impl Sender {
    pub fn open() -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Self(socket))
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
            .send_to(&sample.encode(), (Ipv4Addr::LOCALHOST, PORT))?;
        Ok(())
    }
}
