//! Native synthetic sender. Never opens a device or changes a game profile.
use head_motion::{
    test_sequence,
    wire::{PORT, Sample},
};
use std::{
    net::{Ipv4Addr, UdpSocket},
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn main() -> std::io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    for (hold, pose) in test_sequence() {
        println!("Yaw {}°, pitch {}°", pose.yaw, pose.pitch);
        let end = Instant::now() + hold;
        while Instant::now() < end {
            let time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(std::io::Error::other)?
                .as_millis() as u64;
            let sample = Sample {
                time,
                yaw: pose.yaw as f32,
                pitch: pose.pitch as f32,
            };
            socket.send_to(&sample.encode(), (Ipv4Addr::LOCALHOST, PORT))?;
            sleep(Duration::from_millis(16));
        }
    }
    Ok(())
}
