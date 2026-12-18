//! Native synthetic sender. Never opens a device or changes a game profile.
use head_motion::{sender::Sender, test_sequence};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

fn main() -> std::io::Result<()> {
    let sender = Sender::open()?;
    for (hold, pose) in test_sequence() {
        println!("Yaw {}°, pitch {}°", pose.yaw, pose.pitch);
        let end = Instant::now() + hold;
        while Instant::now() < end {
            sender.send(pose)?;
            sleep(Duration::from_millis(16));
        }
    }
    Ok(())
}
