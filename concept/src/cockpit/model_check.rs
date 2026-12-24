//! Offline comparison. Only the aggregate results leave this process.
//! See docs/TRACKING.md for model provenance, contracts and limitations.
use gtk::{gdk, glib, prelude::*};
use head_camera::{Camera, Image, Tracker, resample};
use ort::{session::Session, value::Tensor};
use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

type Angles = [f64; 2];
const TARGETS: [(&str, f64, f64); 9] = [
    ("Center", 0., 0.),
    ("Up", 0., -1.),
    ("Center", 0., 0.),
    ("Down", 0., 1.),
    ("Center", 0., 0.),
    ("Left", -1., 0.),
    ("Center", 0., 0.),
    ("Right", 1., 0.),
    ("Center", 0., 0.),
];

fn record() -> Vec<(usize, Image)> {
    gtk::init().unwrap();
    let win = gtk::Window::builder()
        .title("Headway · Model comparison")
        .build();
    let area = gtk::DrawingArea::new();
    win.set_child(Some(&area));
    let stage = Rc::new(Cell::new(None::<usize>));
    let phase = stage.clone();
    area.set_draw_func(move |_, c, w, h| {
        let i = phase.get();
        let (msg, dx, dy) = i.map_or(("Press Space to start", 0., 0.), |n| TARGETS[n]);
        let x = w as f64 * (0.5 + 0.29 * dx);
        let y = h as f64 * (0.5 + 0.30 * dy);
        c.set_source_rgb(0.055, 0.085, 0.12);
        c.paint().unwrap();
        c.set_source_rgb(0.38, 0.95, 0.81);
        c.arc(x, y, 13., 0., std::f64::consts::TAU);
        c.fill().unwrap();
        for (msg, size, dy) in [
            (msg, 24., -48.),
            ("Point your nose at the dot · Hold until it moves", 16., 62.),
        ] {
            c.set_font_size(size);
            let text = c.text_extents(msg).unwrap();
            c.move_to(x - text.width() / 2., y + dy);
            c.show_text(msg).unwrap();
        }
    });
    let started = Rc::new(Cell::new(false));
    let trigger = started.clone();
    let key = gtk::EventControllerKey::new();
    let window = win.downgrade();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gdk::Key::Escape
            && let Some(w) = window.upgrade()
        {
            w.close();
        }
        if k == gdk::Key::space {
            trigger.set(true);
        }
        glib::Propagation::Stop
    });
    win.add_controller(key);
    win.fullscreen();
    win.present();
    let ctx = glib::MainContext::default();
    let opened = Instant::now();
    while win.is_visible() && !started.get() && opened.elapsed() < Duration::from_secs(90) {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
    if !started.get() || !win.is_visible() {
        win.close();
        return vec![];
    }
    let mut camera = Camera::open().unwrap();
    let start = Instant::now();
    let mut frames = Vec::new();
    loop {
        while ctx.iteration(false) {}
        if !win.is_visible() {
            return vec![];
        }
        let ms = start.elapsed().as_millis() as usize;
        let i = ms / 2400;
        if i >= TARGETS.len() {
            break;
        }
        if stage.replace(Some(i)) != Some(i) {
            area.queue_draw();
        }
        let frame = camera.next_image().unwrap();
        // Keep transition frames to reproduce the actual crop history.
        frames.push((ms, frame));
    }
    win.close();
    frames
}

#[derive(Clone, Copy, Debug)]
enum Net {
    Hope,
    When,
    Six,
}
impl Net {
    fn run(self, session: &mut Session, image: &Image, crop: [f32; 3]) -> Angles {
        let n = if matches!(self, Self::Hope) { 112 } else { 224 };
        let mut pixels = resample(image, crop, n);
        for (channel, plane) in pixels.chunks_exact_mut(n * n).enumerate() {
            for pixel in plane {
                *pixel = if matches!(self, Self::When) {
                    *pixel * 255.
                } else {
                    (*pixel - [0.485, 0.456, 0.406][channel]) / [0.229, 0.224, 0.225][channel]
                };
            }
        }
        let input = Tensor::from_array(([1, 3, n, n], pixels)).unwrap();
        let result = session.run(ort::inputs![input]).unwrap();
        let (_, v) = result[0].try_extract_tensor::<f32>().unwrap();
        match self {
            Self::Hope => {
                assert_eq!(v.len(), 180);
                std::array::from_fn(|axis| {
                    v[axis * 60..axis * 60 + 60]
                        .iter()
                        .enumerate()
                        .map(|(i, &p)| i as f64 * f64::from(p))
                        .sum::<f64>()
                        * 3.
                        - 90.
                })
            }
            // PINTO's v1.0.4 ONNX graph returns yaw, roll, pitch.
            Self::When => {
                assert_eq!(v.len(), 3);
                [v[0].into(), v[2].into()]
            }
            Self::Six => six_angles(v.try_into().unwrap()),
        }
    }
}

fn six_angles(v: [f32; 6]) -> Angles {
    let [a, b, c, d, e, f] = v.map(f64::from);
    let len = a.hypot(b).hypot(c);
    let (x, y, z) = (a / len, b / len, c / len);
    let (u, w, t) = (y * f - z * e, z * d - x * f, x * e - y * d);
    [
        (-z).atan2(x.hypot(y)).to_degrees(),
        (u * y - w * x).atan2(t).to_degrees(),
    ]
}

#[test]
fn six_rotation_axes() {
    for sign in [-1., 1.] {
        let (s, c) = (sign * 0.25f32).sin_cos();
        let yaw = six_angles([c, 0., -s, 0., 1., 0.]);
        let pitch = six_angles([1., 0., 0., 0., c, s]);
        assert!((yaw[0] - f64::from(sign) * 0.25_f64.to_degrees()).abs() < 1e-4);
        assert!(yaw[1].abs() < 1e-5 && pitch[0].abs() < 1e-5);
        assert!((pitch[1] - yaw[0]).abs() < 1e-4);
    }
}

#[derive(Default, Copy, Clone)]
struct Hold {
    n: u32,
    mean: Angles,
    m2: Angles,
}
impl Hold {
    fn push(&mut self, values: Angles) {
        self.n += 1;
        for (i, v) in values.into_iter().enumerate() {
            let delta = v - self.mean[i];
            self.mean[i] += delta / f64::from(self.n);
            self.m2[i] += delta * (v - self.mean[i]);
        }
    }
}

fn report(name: &str, holds: &[Hold; 9], mut timings: Vec<Duration>) {
    timings.sort();
    println!(
        "{name} median {:?} p95 {:?}",
        timings[timings.len() / 2],
        timings[timings.len() * 95 / 100]
    );
    if holds.iter().any(|h| h.n == 0) {
        println!("Missing hold, cannot compare.");
        return;
    }
    let centers: Vec<_> = holds.iter().step_by(2).collect();
    for axis in 0..2 {
        let v: Vec<_> = holds
            .iter()
            .map(|h| h.mean[axis] - holds[0].mean[axis])
            .collect();
        let n = centers.iter().map(|h| h.n).sum::<u32>();
        let noise = (centers.iter().map(|h| h.m2[axis]).sum::<f64>() / f64::from(n)).sqrt();
        let spread = v
            .iter()
            .step_by(2)
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            - v.iter().step_by(2).copied().fold(f64::INFINITY, f64::min);
        let i = if axis == 0 { 5 } else { 1 };
        let span = (v[i] - v[i + 2]).abs();
        let local = [1, 3, 5, 7].map(|i| v[i] - (v[i - 1] + v[i + 1]) * 0.5);
        println!("Local changes for up/down/left/right {local:.2?}");
        println!(
            "{} offsets {v:.2?} within-center SD {noise:.2} return span {spread:.2} motion span {span:.2} SD/span {:.2}%",
            ["yaw", "pitch"][axis],
            100. * noise / span
        );
    }
}

#[test]
#[ignore = "opt-in 21.6 second in-memory IR capture, external evaluation models"]
fn compare_networks() {
    let dir = PathBuf::from(std::env::var_os("HEADWAY_POSE_MODELS").unwrap());
    let mut tracker = Tracker::new().unwrap();
    let mut models = [
        (Net::Hope, "hope.onnx"),
        (Net::When, "when.onnx"),
        (Net::Six, "six.onnx"),
    ]
    .map(|(net, file)| {
        let mut session = Session::builder()
            .unwrap()
            .with_intra_threads(2)
            .unwrap()
            .commit_from_file(dir.join(file))
            .unwrap();
        let mock = Image {
            width: 224,
            height: 224,
            stride: 224,
            pixels: vec![127; 224 * 224],
        };
        let result = net.run(&mut session, &mock, [112., 112., 224.]);
        assert!(result.iter().all(|v| v.is_finite()));
        println!("{net:?} ready");
        (net, session)
    });
    if std::env::var_os("HEADWAY_MODELS_DRY_RUN").is_some() {
        return;
    }
    let frames = record();
    if frames.is_empty() {
        return;
    }
    println!("Camera released. Replaying {} frames.", frames.len());
    let mut holds = [[Hold::default(); 9]; 4];
    let mut timing: [Vec<Duration>; 4] = Default::default();
    let mut pipeline = Vec::new();
    let mut accepted = 0;
    for (ms, mut image) in frames {
        image.enhance();
        let start = Instant::now();
        let Some((pose, crop)) = tracker.pose_with_crop(&image).unwrap() else {
            continue;
        };
        pipeline.push(start.elapsed());
        // Time a single mesh pass on that same crop, excluding detection and retries.
        let start = Instant::now();
        tracker.fit_region(&image, crop).unwrap().unwrap();
        timing[0].push(start.elapsed());
        let mut angles = [[0.; 2]; 4];
        angles[0] = pose.angles.map(f64::to_degrees);
        for (i, (net, session)) in models.iter_mut().enumerate() {
            let start = Instant::now();
            angles[i + 1] = net.run(session, &image, crop);
            timing[i + 1].push(start.elapsed());
        }
        if angles.iter().flatten().all(|v| v.is_finite()) {
            accepted += 1;
            if ms % 2400 >= 1200 {
                for (row, v) in holds.iter_mut().zip(angles) {
                    row[ms / 2400].push(v);
                }
            }
        }
    }
    println!(
        "Matched frames {accepted}, held samples {:?}",
        holds[0].map(|h| h.n)
    );
    assert!(accepted > 0);
    pipeline.sort();
    println!(
        "Headway including detector median {:?} p95 {:?}",
        pipeline[pipeline.len() / 2],
        pipeline[pipeline.len() * 95 / 100]
    );
    for ((name, stats), times) in ["Headway mesh", "Hopenet-MBV2", "WHENet", "6DRepNet"]
        .into_iter()
        .zip(holds)
        .zip(timing)
    {
        report(name, &stats, times);
    }
}
