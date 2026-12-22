use super::*;
use crate::{capture::Capture, engine::Worker, live::Live, profiles::Profiles};
use std::time::{Duration, Instant};

#[derive(Default, Copy, Clone)]
struct Stats {
    n: u32,
    mean: f64,
    m2: f64,
    peak: f64,
}
impl Stats {
    fn add(&mut self, v: f64) {
        self.n += 1;
        let delta = v - self.mean;
        self.mean += delta / self.n as f64;
        self.m2 += delta * (v - self.mean);
        self.peak = self.peak.max(v.abs());
    }
    fn sd(self) -> f64 {
        (self.m2 / self.n.max(1) as f64).sqrt()
    }
}
#[derive(Default, Copy, Clone)]
struct Hold {
    total: u32,
    valid: u32,
    eye_source: u32,
    fallback: bool,
    values: [Stats; 13],
}
#[test]
#[ignore = "interactive fullscreen test with a physical camera"]
fn guided_position() {
    gtk::init().unwrap();
    let profiles = Profiles::load(&Profiles::path()).unwrap();
    let profile = &profiles.items[profiles.selected];
    let shared = Shared::default();
    let worker = Worker::spawn(&shared).unwrap();
    {
        let mut m = shared.lock().unwrap();
        m.settings.values = profile.values;
        m.settings.invert = profile.invert;
        m.settings.spatial = true;
        m.mode = Mode::load();
    }
    let win = gtk::Window::builder()
        .title("Headway · Position check")
        .build();
    let area = gtk::DrawingArea::new();
    win.set_child(Some(&area));
    let stage = Rc::new(Cell::new(None::<usize>));
    let phase = stage.clone();
    const STEPS: [(&str, f64, f64); 15] = [
        ("Face forward and hold still", 0., 0.),
        ("Turn left · Keep shoulders still", -0.3, 0.),
        ("Return to center", 0., 0.),
        ("Turn right · Keep shoulders still", 0.3, 0.),
        ("Return to center", 0., 0.),
        ("Nod up", 0., -0.27),
        ("Return to center", 0., 0.),
        ("Nod down", 0., 0.27),
        ("Return to center", 0., 0.),
        ("Lean left · Keep facing forward", 0., 0.),
        ("Return to center", 0., 0.),
        ("Lean right · Keep facing forward", 0., 0.),
        ("Return to center", 0., 0.),
        ("Lean forward · Keep your chin level", 0., 0.),
        ("Return to center", 0., 0.),
    ];
    area.set_draw_func(move |_, c, w, h| {
        let i = phase.get();
        let (message, dx, dy) = i.map_or(("Press Space to start", 0., 0.), |n| STEPS[n]);
        let x = w as f64 * (0.5 + dx);
        let y = h as f64 * (0.5 + dy);
        c.set_source_rgb(0.055, 0.085, 0.12);
        c.paint().unwrap();
        c.set_source_rgb(0.38, 0.95, 0.81);
        c.arc(x, y, 13., 0., std::f64::consts::TAU);
        c.fill().unwrap();
        for (msg, size, dy) in [
            (message, 24., -48.),
            ("Hold until the next prompt · Esc to exit", 16., 62.),
        ] {
            c.set_font_size(size);
            let text = c.text_extents(msg).unwrap();
            c.move_to(x - text.width() / 2., y + dy);
            c.show_text(msg).unwrap();
        }
    });
    let start = Rc::new(Cell::new(None::<Instant>));
    let trigger = start.clone();
    let key = gtk::EventControllerKey::new();
    let window = win.downgrade();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gdk::Key::Escape
            && let Some(w) = window.upgrade()
        {
            w.close();
        }
        if k == gdk::Key::space && trigger.get().is_none() {
            trigger.set(Some(Instant::now()));
        }
        glib::Propagation::Stop
    });
    win.add_controller(key);
    win.fullscreen();
    win.present();
    let mut holds = [Hold::default(); STEPS.len()];
    let opened = Instant::now();
    let ctx = glib::MainContext::default();
    while win.is_visible() && opened.elapsed() < Duration::from_secs(90) {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
        let Some(t) = start.get() else { continue };
        let elapsed = t.elapsed().as_millis() as usize;
        let i = elapsed.saturating_sub(3000) / 2600;
        if i >= holds.len() {
            break;
        }
        if stage.replace(Some(i)) != Some(i) {
            area.queue_draw();
            if i == 0 {
                shared.lock().unwrap().live = Some(Live::Infrared(Box::new(
                    Capture::start(worker.thread()).unwrap(),
                )));
            }
        }
        let mut m = shared.lock().unwrap();
        if let Some(e) = m.error.take() {
            drop(m);
            win.close();
            panic!("{e}");
        }
        let extra = m.extra;
        let Some(Live::Infrared(cam)) = &mut m.live else {
            continue;
        };
        let Some((_, raw, _)) = cam.diagnostic_frame() else {
            continue;
        };
        if elapsed < 3000 || (i > 0 && (elapsed - 3000) % 2600 < 1200) {
            continue;
        }
        let h = &mut holds[i];
        h.total += 1;
        h.fallback |= cam.fallback.load(std::sync::atomic::Ordering::Relaxed);
        let (Some(raw), Some((mesh, eyes, source)), Some((roll, xyz))) =
            (raw, cam.lean.diagnostic(), extra)
        else {
            continue;
        };
        h.valid += 1;
        h.eye_source += u32::from(source);
        for (j, angle) in raw.into_iter().enumerate() {
            h.values[j].add((angle - cam.calibration.center[j]).to_degrees());
        }
        for j in 0..3 {
            if let Some(pair) = eyes {
                h.values[2 + j].add(pair[j]);
            }
            h.values[5 + j].add(mesh[1 + j]);
            h.values[8 + j].add(xyz[j] as f64);
        }
        h.values[11].add(roll as f64);
        h.values[12].add(mesh[0]);
    }
    shared.lock().unwrap().live = None;
    win.close();
    if stage.get() != Some(STEPS.len() - 1) {
        println!("Cancelled");
        return;
    }
    println!(
        "mean relative to initial hold / SD, yaw pitch | eyes XYZ | mesh XYZ | output XYZ | output roll mesh roll"
    );
    for (i, h) in holds.iter().enumerate() {
        print!(
            "{} valid={}/{} eyes={} source_eye={} cpu_fallback={} ",
            STEPS[i].0, h.valid, h.total, h.values[2].n, h.eye_source, h.fallback
        );
        for (j, v) in h.values.iter().enumerate() {
            if [2, 5, 8, 11].contains(&j) {
                print!("| ");
            }
            let base = holds[0].values[j];
            if v.n == 0 || base.n == 0 {
                print!("-- ");
            } else {
                print!("{:.1}/{:.1} ", v.mean - base.mean, v.sd());
            }
        }
        println!();
    }
    println!(
        "Initial output peak XYZ and roll {:?}",
        [8, 9, 10, 11].map(|j| holds[0].values[j].peak)
    );
}
