fn main() {
    println!("hold_ms,yaw_deg,pitch_deg");
    for (hold, pose) in head_motion::test_sequence() {
        println!("{},{},{}", hold.as_millis(), pose.yaw, pose.pitch);
        std::thread::sleep(hold);
    }
}
