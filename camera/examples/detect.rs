use head_camera::{Camera, Detector};
use std::time::Instant;
fn main() -> std::io::Result<()> {
    let mut model = Detector::new()?;
    let mut camera = Camera::open()?;
    let mut counts = [0usize; 2];
    let mut score = [0.; 2];
    let mut elapsed = 0.;
    let frames = 90;
    for _ in 0..frames {
        let mut frame = camera.next_image()?;
        for i in 0..2 {
            if i == 1 {
                frame.enhance();
            }
            let start = Instant::now();
            if let Some(face) = model.detect(&frame)? {
                score[i] += face.confidence;
                if face.confidence >= 0.65 {
                    counts[i] += 1;
                }
            }
            elapsed += start.elapsed().as_secs_f32();
        }
    }
    println!(
        "Detections above 0.65 for {frames} frames: raw {}, enhanced {}. Mean scores {:.2}, {:.2}. {:.1} ms per inference",
        counts[0],
        counts[1],
        score[0] / frames as f32,
        score[1] / frames as f32,
        elapsed * 500. / frames as f32
    );
    Ok(())
}
