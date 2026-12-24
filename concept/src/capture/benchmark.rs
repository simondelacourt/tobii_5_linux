//! Reproducible, camera-free model comparison. See docs/TRACKING.md.
use super::*;
use crate::{
    game_output::Mode,
    live::Live,
    motion::Motion,
    processing::{Model, Settings, Strategy},
};
use head_motion::{sender::Sender, wire};
use std::{
    net::UdpSocket,
    sync::atomic::{AtomicBool, Ordering},
};

fn frame(photo: &gtk::gdk_pixbuf::Pixbuf, index: usize) -> Image {
    // Measured Tobii image dimensions. Move a crop of the 512px astronaut
    // fixture slightly to exercise tracking rather than repeat a fixed tensor.
    let x = (85. + 12. * (index as f64 * 0.14).sin()) as usize;
    let data = photo.read_pixel_bytes();
    let stride = photo.rowstride() as usize;
    let channels = photo.n_channels() as usize;
    let mut pixels = Vec::with_capacity(280 * 280);
    for row in data.chunks(stride).take(280) {
        for p in row[x * channels..].chunks_exact(channels).take(280) {
            pixels.push(
                ((77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2])) >> 8) as u8,
            );
        }
    }
    Image {
        width: 280,
        height: 280,
        stride: 280,
        pixels,
    }
}

fn replay(photo: &gtk::gdk_pixbuf::Pixbuf, baseline: bool) -> io::Result<Vec<[f64; 2]>> {
    let settings = Settings::load();
    assert_eq!(
        settings.strategy,
        Strategy::Hybrid,
        "Select Face mesh + WHENet for this comparison"
    );
    let fallback = Arc::new(AtomicBool::new(false));
    let mut model = if baseline {
        Model::baseline(settings, fallback.clone())?
    } else {
        Model::new(settings, fallback.clone())?
    };
    let rx = UdpSocket::bind(("127.0.0.1", 0))?;
    rx.set_read_timeout(Some(Duration::from_millis(100)))?;
    let mut m = Motion::default();
    let c = Capture::new(Some(Calibration::default()));
    let inbox = c.inbox.clone();
    m.live = Some(Live::Infrared(Box::new(c)));
    m.mode = Mode::NativeTobii;
    m.sender = Some(Sender::open_on(rx.local_addr()?.port())?);
    let mut ms = Vec::new();
    let mut poses = Vec::new();
    let mut buf = [0; wire::SIZE];
    let mut next = Instant::now();
    for index in 0..180 {
        let mut image = frame(photo, index);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        let at = Instant::now();
        next = at + Duration::from_micros(30200);
        image.enhance();
        let pose = model
            .pose(&image)?
            .ok_or_else(|| io::Error::other(format!("Missing face at frame {index}")))?;
        *inbox.lock().unwrap() = Some(Ok(Observation {
            at,
            read: Duration::ZERO,
            started: at,
            ready: Instant::now(),
            skipped: 0,
            spatial: pose.spatial,
            signal: Some(pose.angles),
            preview: Preview {
                image,
                chip: None,
                display_reset: false,
                eyelids: Some(pose.eyes),
            },
        }));
        m.tick([61., 38., 2., 42., 32.], [true; 2], false, false)?;
        let n = rx.recv(&mut buf)?;
        let elapsed = at.elapsed().as_secs_f64() * 1000.;
        let t = u64::from_le_bytes(buf[4..12].try_into().unwrap());
        wire::Sample::decode(&buf[..n], t).unwrap();
        if index >= 20 {
            ms.push(elapsed);
            poses.push(pose.angles);
        }
    }
    assert!(
        !fallback.load(Ordering::Relaxed),
        "Unexpected fallback during comparison"
    );
    ms.sort_by(f64::total_cmp);
    println!(
        "{} frame to local packet (n={}): mean {:.2} ms, median {:.2} ms, p95 {:.2} ms, max {:.2} ms, >30.2 ms {}",
        if baseline { "Serial" } else { "Optimized" },
        ms.len(),
        ms.iter().sum::<f64>() / ms.len() as f64,
        ms[ms.len() / 2],
        ms[ms.len() * 95 / 100 - 1],
        ms.last().unwrap(),
        ms.iter().filter(|v| **v > 30.2).count()
    );
    Ok(poses)
}

#[test]
#[ignore = "requires local test portrait, ONNX Runtime and hybrid model files"]
fn compare_frame_latency() -> io::Result<()> {
    let photo = gtk::gdk_pixbuf::Pixbuf::from_file(std::env::var("HEADWAY_TEST_PORTRAIT").unwrap())
        .map_err(io::Error::other)?;
    assert_eq!((photo.width(), photo.height()), (512, 512));
    let baseline = replay(&photo, true)?;
    let fast = replay(&photo, false)?;
    for (i, axis) in ["yaw", "pitch"].iter().enumerate() {
        let mut diff: Vec<_> = baseline
            .iter()
            .zip(&fast)
            .map(|(a, b)| (a[i] - b[i]).abs().to_degrees())
            .collect();
        diff.sort_by(f64::total_cmp);
        println!(
            "absolute raw {axis} differences in degrees: median {:.3}, p95 {:.3}, max {:.3}",
            diff[diff.len() / 2],
            diff[diff.len() * 95 / 100 - 1],
            diff.last().unwrap()
        );
    }
    Ok(())
}
