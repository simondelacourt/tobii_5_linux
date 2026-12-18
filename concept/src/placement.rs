use gtk::glib;
use std::io;

// Marks are screen fractions. Head angles are radians. The two columns describe the user's actual
// horizontal and vertical motion as observed by this particular camera mount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    pub marks: [f64; 2],
    pub center: [f64; 2],
    horizontal: [f64; 2],
    vertical: [f64; 2],
}
impl Default for Calibration {
    fn default() -> Self {
        Self {
            marks: [0.39, 0.61],
            center: [0.; 2],
            horizontal: [0.35, 0.],
            vertical: [0., 0.24],
        }
    }
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn delta(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

impl Calibration {
    pub fn fit(marks: [f64; 2], [center, left, right, up, down]: [[f64; 2]; 5]) -> Option<Self> {
        let result = Self {
            marks,
            center,
            horizontal: delta(right, left).map(|x| x * 0.5),
            vertical: delta(up, down).map(|x| x * 0.5),
        };
        if !result.valid() {
            return None;
        }
        let [l, r, u, d] = [left, right, up, down].map(|p| result.map(p));
        (l[0] < -0.45
            && r[0] > 0.45
            && u[1] > 0.45
            && d[1] < -0.45
            && [l[1], r[1], u[0], d[0]].into_iter().all(|v| v.abs() < 0.4))
        .then_some(result)
    }
    fn valid(&self) -> bool {
        let [a, b] = self.marks;
        let [h, v] = [self.horizontal, self.vertical].map(|[x, y]| x.hypot(y));
        a >= 0.
            && b <= 1.
            && b - a >= 0.02
            && self.center.iter().all(|x| x.is_finite())
            && (0.16..1.4).contains(&h)
            && (0.095..1.4).contains(&v)
            // Keep the two axes at least 60 degrees apart and reject swapped targets.
            && self.horizontal[0].abs() > 0.8*h
            && self.vertical[1].abs() > 0.8*v
            && cross(self.horizontal, self.vertical).abs() >= h * v * 60_f64.to_radians().sin()
    }
    pub fn map(&self, sample: [f64; 2]) -> [f64; 2] {
        let d = delta(sample, self.center);
        let det = cross(self.horizontal, self.vertical);
        [
            cross(d, self.vertical) / det,
            cross(self.horizontal, d) / det,
        ]
    }

    fn path() -> std::path::PathBuf {
        glib::user_config_dir().join("head-tracking-concept/placement-mesh.ini")
    }
    pub fn load() -> Option<Self> {
        let file = glib::KeyFile::new();
        file.load_from_file(Self::path(), glib::KeyFileFlags::NONE)
            .ok()?;
        let read = |key: &str| -> Option<[f64; 2]> {
            Some([file.double(key, "x").ok()?, file.double(key, "y").ok()?])
        };
        let result = Self {
            marks: read("marks")?,
            center: read("center")?,
            horizontal: read("horizontal")?,
            vertical: read("vertical")?,
        };
        result.valid().then_some(result)
    }
    pub fn save(&self) -> io::Result<()> {
        let file = glib::KeyFile::new();
        for (key, [x, y]) in [
            ("marks", self.marks),
            ("center", self.center),
            ("horizontal", self.horizontal),
            ("vertical", self.vertical),
        ] {
            file.set_double(key, "x", x);
            file.set_double(key, "y", y);
        }
        let path = Self::path();
        std::fs::create_dir_all(path.parent().unwrap())?;
        file.save_to_file(path).map_err(io::Error::other)
    }
}
use crate::{Motion, live::Live};
use gtk::{gdk, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

pub fn wizard(parent: &gtk::ApplicationWindow, motion: Rc<RefCell<Motion>>, status: gtk::Label) {
    let monitor = parent
        .surface()
        .and_then(|s| s.display().monitor_at_surface(&s));
    let win = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .title("Calibrate Tobii")
        .decorated(false)
        .default_width(900)
        .default_height(600)
        .build();
    let layer = gtk::Overlay::new();
    layer.add_css_class("placement");
    let area = gtk::DrawingArea::new();
    area.set_cursor_from_name(Some("ew-resize"));
    layer.set_child(Some(&area));
    win.set_child(Some(&layer));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 7);
    panel.set_valign(gtk::Align::Start);
    panel.set_halign(gtk::Align::Center);
    panel.set_margin_top(12);
    panel.add_css_class("wizard");
    let title = crate::text("Align the tracker", "heading");
    let hint = crate::text(
        "Drag both lines over the white marks on the bar below this screen.",
        "muted",
    );
    for l in [&title, &hint] {
        l.set_xalign(0.5);
        l.set_wrap(true);
        l.set_justify(gtk::Justification::Center);
        panel.append(l);
    }
    let buttons = crate::row();
    buttons.set_halign(gtk::Align::Center);
    let cancel = gtk::Button::with_label("Cancel");
    let next = gtk::Button::with_label("Continue");
    buttons.append(&cancel);
    buttons.append(&next);
    panel.append(&buttons);
    layer.add_overlay(&panel);
    let stage = Rc::new(Cell::new(0usize));
    let marks = match &motion.borrow().live {
        Some(Live::Infrared(camera)) => Rc::new(Cell::new(camera.calibration.marks)),
        _ => return,
    };
    let alignment = |[a, b]: [f64; 2]| {
        let offset = ((a + b - 1.) * 50.).round() as i32;
        if offset == 0 {
            "Tracker centered".to_string()
        } else {
            format!(
                "Tracker center · {}% of screen width {} of center",
                offset.abs(),
                if offset < 0 { "left" } else { "right" }
            )
        }
    };
    title.set_text(&alignment(marks.get()));
    let feedback = title.clone();
    let (page, positions) = (stage.clone(), marks.clone());
    let targets = [
        ("Face the center", 0., 0.),
        ("Turn left", -1., 0.),
        ("Turn right", 1., 0.),
        ("Look up", 0., -1.),
        ("Look down", 0., 1.),
    ];
    area.set_draw_func(move |_, ctx, w, h| {
        let (w, h) = (w as f64, h as f64);
        ctx.set_source_rgb(0.47, 0.91, 0.82);
        if page.get() == 0 {
            for x in positions.get().map(|x| x * w) {
                ctx.set_dash(&[9., 7.], 0.);
                ctx.set_line_width(2.);
                ctx.move_to(x, h * 0.26);
                ctx.line_to(x, h);
                ctx.stroke().unwrap();
                ctx.set_dash(&[], 0.);
                ctx.arc(x, h * 0.72, 12., 0., std::f64::consts::TAU);
                ctx.fill().unwrap();
                ctx.rectangle(x - 3., h - 32., 6., 32.);
                ctx.fill().unwrap();
            }
        } else {
            let (_, dx, dy) = targets[page.get() - 1];
            let (x, y, r) = crate::target(w, h, dx, dy);
            let y = if dy < 0. { y.max(170.).min(h * 0.4) } else { y };
            ctx.arc(x, y, r, 0., std::f64::consts::TAU);
            ctx.set_line_width(3.);
            ctx.stroke().unwrap();
            ctx.arc(x, y, r * 0.38, 0., std::f64::consts::TAU);
            ctx.fill().unwrap();
        }
    });
    let drag = gtk::GestureDrag::new();
    let origin = Rc::new(Cell::new((0usize, 0.)));
    let (positions, start) = (marks.clone(), origin.clone());
    drag.connect_drag_begin(move |gesture, x, _| {
        let coords = positions.get();
        let width = gesture.widget().unwrap().width() as f64;
        let i = usize::from(x > width * (coords[0] + coords[1]) / 2.);
        start.set((i, coords[i]));
    });
    let (positions, page) = (marks.clone(), stage.clone());
    drag.connect_drag_update(move |gesture, dx, _| {
        if page.get() != 0 {
            return;
        }
        let widget = gesture.widget().unwrap();
        let (i, x) = origin.get();
        let mut coords = positions.get();
        let value = x + dx / widget.width().max(1) as f64;
        // Leave a gap between the two handles.
        coords[i] = if i == 0 {
            value.clamp(0., (coords[1] - 0.03).max(0.))
        } else {
            value.clamp((coords[0] + 0.03).min(1.), 1.)
        };
        positions.set(coords);
        feedback.set_text(&alignment(coords));
        widget.queue_draw();
    });
    area.add_controller(drag);
    let weak = win.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.close()
        }
    });
    let weak = win.downgrade();
    let samples = RefCell::new([[0.; 2]; 5]);
    let changed = Cell::new(Instant::now());
    next.connect_clicked(move |b| {
        let index = stage.get();
        let mut m = motion.borrow_mut();
        let Some(Live::Infrared(camera)) = &mut m.live else {
            hint.set_text("Tracker disconnected. Cancel and reconnect.");
            return;
        };
        if index > 0 {
            if changed.get().elapsed() < Duration::from_millis(650) {
                return;
            }
            let Some(point) = camera.sample_since(changed.get()) else {
                hint.set_text("Keep your face in view and hold still before capturing.");
                return;
            };
            samples.borrow_mut()[index - 1] = point;
        }
        if index == targets.len() {
            let Some(result) = Calibration::fit(marks.get(), *samples.borrow()) else {
                stage.set(1);
                title.set_text("1 / 5 · Face the center");
                hint.set_text("Try wider turns. Keep your head level for left and right, then nod straight up and down.");
                changed.set(Instant::now());
                b.set_label("Capture");
                area.queue_draw();
                return;
            };
            if result.save().is_err() {
                hint.set_text("Could not save calibration. Check your settings directory.");
                return;
            }
            camera.apply(result);
            status.set_text("Calibration saved");
            drop(m);
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            return;
        }
        stage.set(index + 1);
        changed.set(Instant::now());
        title.set_text(&format!("{} / 5 · {}", index + 1, targets[index].0));
        hint.set_text("Turn your head toward the dot. Hold for a second, then press Space.");
        b.set_label(if index == 4 { "Save" } else { "Capture" });
        area.set_cursor_from_name(Some("default"));
        area.queue_draw();
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Escape => cancel.emit_clicked(),
            gdk::Key::space => next.emit_clicked(),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    win.add_controller(keys);
    win.present();
    if let Some(monitor) = monitor {
        win.fullscreen_on_monitor(&monitor);
    } else {
        win.fullscreen();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrects_mirrored_and_tilted_axes() {
        let points = [
            [0., 0.],
            [0.2, 0.04],
            [-0.2, -0.04],
            [-0.02, 0.1],
            [0.02, -0.1],
        ];
        let c = Calibration::fit([0.3, 0.55], points).unwrap();
        assert_eq!(c.map(points[1]), [-1., 0.]);
        assert_eq!(c.map(points[3]), [0., 1.]);
        assert!(Calibration::fit([0.4, 0.6], [[0., 0.]; 5]).is_none());
    }

    #[test]
    fn rejects_amplifying_or_crossed_calibrations() {
        let c = Calibration::default();
        for vertical in [[0., 0.035], [0.2, 0.106], [0.12, 0.16]] {
            assert!(!Calibration { vertical, ..c }.valid());
        }
        assert!(
            Calibration::fit(
                c.marks,
                [[0., 0.], [-0.3, 0.], [0.3, 0.], [0.15, 0.2], [0.15, -0.2]]
            )
            .is_none()
        );
    }
}
