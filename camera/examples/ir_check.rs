use head_camera::Camera;
use std::time::{Duration, Instant};
fn main() -> std::io::Result<()> {
    let mut camera = Camera::open()?;
    let first = camera.next_image()?;
    println!(
        "IR {}x{} stride {}",
        first.width, first.height, first.stride
    );
    let start = Instant::now();
    let mut n = 0;
    let mut changed = 0;
    while start.elapsed() < Duration::from_secs(4) {
        let frame = camera.next_image()?;
        n += 1;
        if frame.pixels != first.pixels {
            changed += 1;
        }
    }
    println!(
        "{n} frames, {changed} differ from first, {:.1} fps",
        n as f64 / start.elapsed().as_secs_f64()
    );
    Ok(())
}
