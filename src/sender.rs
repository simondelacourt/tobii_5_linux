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

pub const FLIGHTGEAR_PORT: u16 = 5548;
pub struct Sender(
    UdpSocket,
    Option<Instant>,
    u16,
    Option<std::cell::Cell<i32>>,
);

impl Sender {
    pub fn open() -> io::Result<Self> {
        Self::open_on(PORT)
    }

    pub fn open_on(port: u16) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Self(socket, None, port, None))
    }

    pub fn flightgear() -> io::Result<Self> {
        let mut sender = Self::open_on(FLIGHTGEAR_PORT)?;
        sender.3 = Some(std::cell::Cell::new(0));
        Ok(sender)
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
        self.send_pose(pose, None)
    }

    pub fn send_pose(&self, pose: Pose, spatial: Option<(f32, [f32; 3])>) -> io::Result<()> {
        if let Some(seq) = &self.3 {
            let next = seq.get().wrapping_add(1);
            let packet = flightgear_packet(pose, spatial, next)?;
            self.0.send_to(&packet, (Ipv4Addr::LOCALHOST, self.2))?;
            seq.set(next);
            return Ok(());
        }
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_millis() as u64;
        let (roll, position) = spatial.unwrap_or_default();
        let sample = Sample {
            roll,
            position,
            time,
            yaw: pose.yaw as f32,
            pitch: pose.pitch as f32,
        };
        let mut bytes = sample.encode();
        let packet = if spatial.is_some() {
            &bytes[..]
        } else {
            bytes[..4].copy_from_slice(b"HM01");
            &bytes[..crate::wire::LEGACY_SIZE]
        };
        self.0.send_to(packet, (Ipv4Addr::LOCALHOST, self.2))?;
        Ok(())
    }
}

// FlightGear generic protocol (flightgear/Headway/FGData/Protocol/headway.xml).
// Incoming angles use the same scene rotation as the TrackIR output. In the
// pilot view heading is left-positive, pitch up-positive and Z aft-positive.
fn flightgear_packet(
    pose: Pose,
    spatial: Option<(f32, [f32; 3])>,
    seq: i32,
) -> io::Result<[u8; 52]> {
    let (roll, [x, y, z]) = spatial.unwrap_or_default();
    let values = [
        pose.yaw,
        -pose.pitch,
        f64::from(roll),
        -f64::from(x) / 1000.,
        f64::from(y) / 1000.,
        f64::from(z) / 1000.,
    ];
    let mut packet = [0; 52];
    for (out, v) in packet.chunks_exact_mut(8).zip(values) {
        if !v.is_finite() {
            return Err(io::Error::other("Invalid FlightGear pose"));
        }
        out.copy_from_slice(&v.to_ne_bytes());
    }
    packet[48..].copy_from_slice(&seq.to_ne_bytes());
    Ok(packet)
}

#[test]
fn flightgear_sends_relative_metres_then_releases_the_seat() -> io::Result<()> {
    let rx = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    rx.set_read_timeout(Some(Duration::from_secs(1)))?;
    let mut sender = Sender::flightgear()?;
    sender.2 = rx.local_addr()?.port();
    sender.send_pose(
        Pose {
            yaw: 20.,
            pitch: -12.,
        },
        Some((2., [60., 30., -70.])),
    )?;
    sender.send(Pose::default())?;
    for (i, want) in [[20., 12., 2., -0.06, 0.03, -0.07], [0.; 6]]
        .into_iter()
        .enumerate()
    {
        let mut packet = [0; 64];
        assert_eq!(rx.recv(&mut packet)?, 52);
        for (v, w) in packet.chunks_exact(8).zip(want) {
            assert_eq!(f64::from_ne_bytes(v.try_into().unwrap()), w);
        }
        assert_eq!(
            i32::from_ne_bytes(packet[48..52].try_into().unwrap()),
            i as i32 + 1
        );
    }
    Ok(())
}
