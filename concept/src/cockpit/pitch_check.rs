use super::*;
use crate::{capture::Capture, engine::Worker, live::Live, profiles::Profiles};
use std::time::{Duration, Instant};

#[derive(Default, Copy, Clone)]
struct Hold {
    total: u32,
    valid: u32,
    raw: f64,
    pitch: f64,
    pitch2: f64,
    height: f64,
    depth: f64,
}

#[test]
#[ignore = "interactive fullscreen test with a physical camera"]
fn guided_pitch() {
    gtk::init().unwrap();
    let profiles = Profiles::load(&Profiles::path()).unwrap();
    let profile = &profiles.items[profiles.selected];
    let shared = Shared::default();
    let worker = Worker::spawn(&shared).unwrap();
    {
        let mut m = shared.lock().unwrap();
        m.settings.values = profile.values;
        m.settings.invert = profile.invert;
        m.settings.spatial = profiles.spatial;
        m.mode = Mode::load();
    }
    let win = gtk::Window::builder()
        .title("Headway · Pitch check")
        .build();
    let area = gtk::DrawingArea::new();
    win.set_child(Some(&area));
    let stage = Rc::new(Cell::new(None::<usize>));
    let phase = stage.clone();
    let instructions = [
        "Face forward",
        "Raise your chin slightly",
        "Face forward",
        "Lower your chin slightly",
        "Face forward",
    ];
    area.set_draw_func(move |_, c, w, h| {
        let i = phase.get();
        let x = w as f64 / 2.;
        let y = h as f64
            * match i {
                Some(1) => 0.20,
                Some(3) => 0.80,
                _ => 0.5,
            };
        c.set_source_rgb(0.055, 0.085, 0.12);
        c.paint().unwrap();
        c.set_source_rgb(0.38, 0.95, 0.81);
        c.arc(x, y, 13., 0., std::f64::consts::TAU);
        c.fill().unwrap();
        for (msg, size, dy) in [
            (
                i.map_or("Press Space to start", |n| instructions[n]),
                24.,
                -48.,
            ),
            (
                "Point your nose toward the dot and hold still · Esc to exit",
                16.,
                62.,
            ),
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
    let mut holds = [Hold::default(); 5];
    let opened = Instant::now();
    let ctx = glib::MainContext::default();
    while win.is_visible() && opened.elapsed() < Duration::from_secs(90) {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
        let Some(t) = start.get() else { continue };
        let elapsed = t.elapsed().as_millis() as usize;
        let i = elapsed / 3200;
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
        let cmd = m.command();
        let pitch = view_angles(m.mode, cmd.yaw, cmd.pitch).1;
        let [_, height, depth] = m.extra.unwrap_or_default().1;
        let Some(Live::Infrared(cam)) = &mut m.live else {
            continue;
        };
        let Some((_, raw, _)) = cam.diagnostic_frame() else {
            continue;
        };
        if elapsed % 3200 < 1400 {
            continue;
        }
        let h = &mut holds[i];
        h.total += 1;
        if let Some([_, v]) = raw
            && !cam.centering()
        {
            h.valid += 1;
            h.raw += (v - cam.calibration.center[1]).to_degrees();
            h.pitch += pitch;
            h.pitch2 += pitch * pitch;
            h.height += f64::from(height);
            h.depth += f64::from(depth);
        }
    }
    shared.lock().unwrap().live = None;
    win.close();
    for (i, h) in holds.iter().enumerate() {
        if h.valid == 0 {
            println!("{} no valid samples", instructions[i]);
            continue;
        }
        let n = f64::from(h.valid);
        println!(
            "{} {}/{} raw offset {:.2}° view {:.2}° SD {:.2}° vertical {:.1}mm depth {:.1}mm",
            instructions[i],
            h.valid,
            h.total,
            h.raw / n,
            h.pitch / n,
            (h.pitch2 / n - (h.pitch / n).powi(2)).max(0.).sqrt(),
            h.height / n,
            h.depth / n
        );
    }
}
