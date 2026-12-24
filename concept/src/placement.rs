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
    // Difference between positive travel and the mean of both directions.
    bias: [f64; 2],
    // Pitch observed during pure left and right turns, per unit of yaw.
    turn_pitch: [f64; 2],
}
impl Default for Calibration {
    fn default() -> Self {
        Self {
            marks: [0.39, 0.61],
            center: [0.; 2],
            horizontal: [0.35, 0.],
            vertical: [0., 0.24],
            bias: [0.; 2],
            turn_pitch: [0.; 2],
        }
    }
}
fn smoothstep(value: f64) -> f64 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn delta(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

const MIN_HORIZONTAL: f64 = 0.16;
const MIN_VERTICAL: f64 = 0.075;

impl Calibration {
    pub(crate) fn fit(
        marks: [f64; 2],
        [center, left, right, up, down]: [[f64; 2]; 5],
    ) -> Result<Self, (u32, &'static str)> {
        let points = [center, left, right, up, down];
        for index in 2..=5 {
            check_direction(index, points[index - 1], &points)
                .map_err(|reason| ((index - 1) as u32, reason))?;
        }

        // Estimate camera tilt from opposite movements. A common chin dip
        // during both turns cancels out instead of being judged against the
        // (potentially much smaller) nod range.
        let mut horizontal = delta(right, left).map(|x| x * 0.5);
        let mut vertical = delta(up, down).map(|x| x * 0.5);
        let det = cross(horizontal, vertical);
        let h = horizontal[0].hypot(horizontal[1]);
        let v = vertical[0].hypot(vertical[1]);
        if det.abs() < h * v * 60_f64.to_radians().sin() {
            // Inverting nearly parallel axes would amplify small errors.
            // Use each movement's primary component independently instead.
            horizontal[1] = 0.;
            vertical[0] = 0.;
        }

        // Short, steady movements still establish direction. Limit gain
        // by setting a minimum scale rather than rejecting those samples.
        for (vector, axis, minimum) in [
            (&mut horizontal, 0, MIN_HORIZONTAL),
            (&mut vertical, 1, MIN_VERTICAL),
        ] {
            if vector[axis].abs() < minimum {
                let scale = minimum / vector[axis].abs();
                *vector = vector.map(|component| component * scale);
                vector[axis] = minimum.copysign(vector[axis]);
            }
        }
        let result = Self {
            marks,
            center,
            horizontal,
            vertical,
            bias: [0.; 2],
            turn_pitch: [0.; 2],
        };
        if !result.valid() {
            return Err((0, "Check the tracker alignment and retake Center."));
        }
        let [l, r, u, d] = [left, right, up, down].map(|point| result.map(point));
        // Limit asymmetric gain for very unequal turns. A short reach on
        // one side should not make small movements on that side jumpy.
        // Compensate a common pitch offset in both turns. Never extrapolate
        // the correction beyond a calibrated turn or across opposite signs.
        let turn_pitch = if l[1] * r[1] > 0. {
            [l, r].map(|[yaw, pitch]| (pitch / yaw.abs().max(0.5)).clamp(-1., 1.))
        } else {
            [0.; 2]
        };
        Ok(Self {
            turn_pitch,
            bias: [
                ((r[0] + l[0]) * 0.5).clamp(-0.5, 0.5),
                ((u[1] + d[1]) * 0.5).clamp(-0.5, 0.5),
            ],
            ..result
        })
    }

    fn valid(&self) -> bool {
        let [a, b] = self.marks;
        let [h, v] = [self.horizontal, self.vertical].map(|[x, y]| x.hypot(y));
        a >= 0.
            && b <= 1.
            && b - a >= 0.02
            && self.turn_pitch.iter().all(|v| v.abs() <= 1.)
            && self.bias.iter().all(|v| v.abs() < 0.55)
            && self.center.iter().all(|x| x.is_finite())
            && (MIN_HORIZONTAL..1.4).contains(&h)
            && (MIN_VERTICAL..1.4).contains(&v)
            // Keep the two axes at least 60 degrees apart and reject swapped targets.
            && self.horizontal[0].abs() > 0.8*h
            && self.vertical[1].abs() > 0.8*v
            && cross(self.horizontal, self.vertical).abs() >= h * v * 60_f64.to_radians().sin()
    }
    pub fn tracking_map(&self, sample: [f64; 2]) -> [f64; 2] {
        let [yaw, pitch] = self.project(sample);
        // Keep the dead zone symmetric in estimated head angles, even if
        // one nod was much shorter. Ease into the directional gain beyond
        // center. A very short calibration must not create a steep ramp.
        let scale = self.vertical[1].abs();
        let radians = pitch * scale;
        let center_range = 0.30_f64.max(scale * (1. + self.bias[1].abs()));
        let full_range = 0.16_f64.max(scale * self.pitch_span(pitch));
        let blend = smoothstep((radians.abs() - 0.06) / (full_range - 0.06));
        let gain = (1. - blend) / center_range + blend / full_range;
        [yaw, radians * gain]
    }

    fn pitch_span(&self, pitch: f64) -> f64 {
        (1. + self.bias[1] * pitch.signum()).max(0.6)
    }

    pub fn map(&self, sample: [f64; 2]) -> [f64; 2] {
        let [yaw, pitch] = self.project(sample);
        [yaw, pitch / self.pitch_span(pitch)]
    }

    fn project(&self, sample: [f64; 2]) -> [f64; 2] {
        let d = delta(sample, self.center);
        let det = cross(self.horizontal, self.vertical);
        let coords = [
            cross(d, self.vertical) / det,
            cross(self.horizontal, d) / det,
        ];
        let correction = self.turn_pitch[usize::from(coords[0] > 0.)];
        // A tiny sideways fluctuation is not a deliberate mirror check.
        let turn = coords[0].abs().min(1.5);
        let pitch = coords[1] - correction * turn * smoothstep((turn - 0.08) / 0.37);

        [coords[0] / (1. + self.bias[0] * coords[0].signum()), pitch]
    }

    fn path() -> std::path::PathBuf {
        let key = crate::processing::Settings::load().strategy.key();
        glib::user_config_dir().join(format!("head-tracking-concept/placement-{key}.ini"))
    }
    // Alignment can be complete even when no head samples have been saved.
    // Keep an existing center and ranges intact, including after a session recenter.
    fn save_marks([left, right]: [f64; 2]) -> io::Result<()> {
        let path = Self::path();
        let file = glib::KeyFile::new();
        if path.try_exists()? {
            file.load_from_file(&path, glib::KeyFileFlags::NONE)
                .map_err(io::Error::other)?;
        }
        file.set_double("marks", "x", left);
        file.set_double("marks", "y", right);
        std::fs::create_dir_all(path.parent().unwrap())?;
        file.save_to_file(path).map_err(io::Error::other)
    }

    pub fn load_marks() -> Option<[f64; 2]> {
        let file = glib::KeyFile::new();
        file.load_from_file(Self::path(), glib::KeyFileFlags::NONE)
            .ok()?;
        let left = file.double("marks", "x").ok()?;
        let right = file.double("marks", "y").ok()?;
        (left >= 0. && right <= 1. && right - left >= 0.02).then_some([left, right])
    }

    // Older files contain a calibration but no explicit choice of tracking mode.
    pub fn enabled() -> Option<Self> {
        let file = glib::KeyFile::new();
        file.load_from_file(Self::path(), glib::KeyFileFlags::NONE)
            .ok()?;
        if file.boolean("tracking", "use-saved").unwrap_or(false) {
            Self::read(&file)
        } else {
            None
        }
    }

    pub fn select_saved(enabled: bool) -> io::Result<Option<Self>> {
        let file = glib::KeyFile::new();
        file.load_from_file(Self::path(), glib::KeyFileFlags::NONE)
            .map_err(io::Error::other)?;
        let saved = Self::read(&file).ok_or_else(|| io::Error::other("Invalid calibration"))?;
        file.set_boolean("tracking", "use-saved", enabled);
        file.save_to_file(Self::path()).map_err(io::Error::other)?;
        Ok(enabled.then_some(saved))
    }

    pub fn load() -> Option<Self> {
        let file = glib::KeyFile::new();
        file.load_from_file(Self::path(), glib::KeyFileFlags::NONE)
            .ok()?;
        Self::read(&file)
    }

    fn read(file: &glib::KeyFile) -> Option<Self> {
        let read = |key: &str| -> Option<[f64; 2]> {
            Some([file.double(key, "x").ok()?, file.double(key, "y").ok()?])
        };
        let result = Self {
            marks: read("marks")?,
            center: read("center")?,
            horizontal: read("horizontal")?,
            vertical: read("vertical")?,
            turn_pitch: if file.has_group("turn-pitch") {
                read("turn-pitch")?
            } else {
                [0.; 2]
            },
            bias: if file.has_group("bias") {
                read("bias")?
            } else {
                [0.; 2]
            },
        };
        result.valid().then_some(result)
    }
    pub fn save(&self) -> io::Result<()> {
        let file = glib::KeyFile::new();
        file.set_boolean("tracking", "use-saved", true);
        for (key, [x, y]) in [
            ("marks", self.marks),
            ("center", self.center),
            ("horizontal", self.horizontal),
            ("vertical", self.vertical),
            ("bias", self.bias),
            ("turn-pitch", self.turn_pitch),
        ] {
            file.set_double(key, "x", x);
            file.set_double(key, "y", y);
        }
        let path = Self::path();
        std::fs::create_dir_all(path.parent().unwrap())?;
        file.save_to_file(path).map_err(io::Error::other)
    }
}
use crate::{engine::Shared, live::Live};
use gtk::{gdk, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

fn measure(
    camera: &crate::capture::Capture,
    since: Instant,
    index: usize,
    samples: &[[f64; 2]; 5],
) -> Result<[f64; 2], &'static str> {
    if !camera.face_in_view() {
        return Err(if index == 4 {
            "Face lost. Lower your chin slightly until tracking returns."
        } else {
            "Keep your face in view of the tracker."
        });
    }
    if since.elapsed() < Duration::from_millis(650) {
        return Err("Hold still for a moment.");
    }
    let point = camera
        .sample_since(since)
        .ok_or("Face detected. Hold still a little longer.")?;
    if index > 1 {
        check_direction(index, point, samples)?;
    }
    Ok(point)
}

// Live readiness and the final fit must agree about each direction.
fn check_direction(
    index: usize,
    point: [f64; 2],
    samples: &[[f64; 2]; 5],
) -> Result<(), &'static str> {
    let axis = usize::from(index > 3);
    let offset = delta(point, samples[0]);
    if offset[axis].abs() < [0.08, 0.035][axis] {
        return Err(if index == 4 {
            "Face detected. Lift your chin a little, keeping your eyes on the dot."
        } else {
            "Move your head a little farther toward the dot."
        });
    }
    if offset[1 - axis].abs() >= 0.7 * offset[axis].abs() {
        return Err(if axis == 1 {
            "Face forward and nod without turning sideways."
        } else {
            "Keep your head level as you turn."
        });
    }
    if index == 3 || index == 5 {
        let opposite = delta(samples[index - 2], samples[0]);
        if offset[axis] * opposite[axis] >= 0. {
            return Err("Move to the other side of center and retry this point.");
        }
    }
    Ok(())
}

pub fn wizard(parent: &gtk::ApplicationWindow, motion: Shared, status: gtk::Label) {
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
        "Align the lines with the two marks on the tracker. Continue saves their position.",
        "muted",
    );
    for l in [&title, &hint] {
        l.set_xalign(0.5);
        l.set_wrap(true);
        l.set_justify(gtk::Justification::Center);
        panel.append(l);
    }
    let readiness = crate::text("", "on");
    readiness.set_xalign(0.5);
    readiness.set_wrap(true);
    readiness.set_visible(false);
    panel.append(&readiness);
    let buttons = crate::row();
    buttons.set_halign(gtk::Align::Center);
    let cancel = gtk::Button::with_label("Cancel");
    let next = gtk::Button::with_label("Continue");
    buttons.append(&cancel);
    let back = gtk::Button::with_label("Back");
    back.set_visible(false);
    buttons.append(&back);
    buttons.append(&next);
    let review = crate::row();
    review.set_halign(gtk::Align::Center);
    let selection = gtk::DropDown::from_strings(&["Center", "Left", "Right", "Up", "Down"]);
    let retry = gtk::Button::with_label("Retake");
    review.append(&selection);
    review.append(&retry);
    review.set_visible(false);
    panel.append(&review);
    panel.append(&buttons);
    layer.add_overlay(&panel);
    let stage = Rc::new(Cell::new(0usize));
    let marks = match &motion.lock().unwrap().live {
        Some(Live::Infrared(camera)) => Rc::new(Cell::new(
            Calibration::load_marks().unwrap_or(camera.calibration.marks),
        )),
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
        ("Nod up slightly", 0., -0.56),
        ("Look down", 0., 1.),
    ];
    let can_capture = Rc::new(Cell::new(false));
    let lit = can_capture.clone();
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
        } else if page.get() <= targets.len() {
            if !lit.get() {
                ctx.set_source_rgb(0.75, 0.78, 0.84);
            }
            let (_, dx, dy) = targets[page.get() - 1];
            let (x, y, r) = crate::target(w, h, dx, dy);
            let y = if dy < 0. { y.max(170.).min(h * 0.4) } else { y };
            ctx.arc(x, y, r, 0., std::f64::consts::TAU);
            ctx.set_line_width(3.);
            ctx.stroke().unwrap();
            ctx.arc(
                x,
                y,
                r * if lit.get() { 0.72 } else { 0.32 },
                0.,
                std::f64::consts::TAU,
            );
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
    let samples = Rc::new(RefCell::new([[0.; 2]; 5]));
    let changed = Rc::new(Cell::new(Instant::now()));
    let resume = Rc::new(Cell::new(None::<usize>));
    let review_page = targets.len() + 1;
    {
        let (stage, motion, changed, samples) = (
            stage.clone(),
            motion.clone(),
            changed.clone(),
            samples.clone(),
        );
        area.add_tick_callback(move |area, _| {
            let index = stage.get();
            let capturing = (1..=targets.len()).contains(&index);
            readiness.set_visible(capturing);
            if capturing {
                let m = motion.lock().unwrap();
                let (ready, message) = match &m.live {
                    Some(Live::Infrared(camera)) => {
                        match measure(camera, changed.get(), index, &samples.borrow()) {
                            Ok(_) => (true, "Ready · Press Space"),
                            Err(reason) => (false, reason),
                        }
                    }
                    _ => (false, "Tracker disconnected. Cancel and reconnect."),
                };
                if can_capture.replace(ready) != ready {
                    area.queue_draw();
                }
                if readiness.text() != message {
                    readiness.set_text(message);
                }
            }
            glib::ControlFlow::Continue
        });
    }
    let show = {
        let panel = panel.downgrade();
        let marks = marks.clone();
        let (stage, changed, resume) = (stage.clone(), changed.clone(), resume.clone());
        let (back, next, review) = (back.downgrade(), next.downgrade(), review.downgrade());
        let hint = hint.clone();
        let selection = selection.clone();
        Rc::new(move |index: usize, points: [[f64; 2]; 5]| {
            let (Some(back), Some(next), Some(review)) =
                (back.upgrade(), next.upgrade(), review.upgrade())
            else {
                return;
            };
            if let Some(panel) = panel.upgrade() {
                panel.set_valign(if index == 4 {
                    gtk::Align::End
                } else {
                    gtk::Align::Start
                });
                panel.set_margin_bottom(if index == 4 { 12 } else { 0 });
            }
            stage.set(index);
            changed.set(Instant::now());
            area.set_cursor_from_name(Some("default"));
            area.queue_draw();
            let reviewing = index == review_page;
            review.set_visible(reviewing);
            back.set_visible(!reviewing && (index > 1 || resume.get().is_some()));
            next.set_sensitive(true);
            if reviewing {
                match Calibration::fit(marks.get(), points) {
                    Ok(_) => {
                        next.set_label("Save calibration");
                        title.set_text("All five points captured");
                        hint.set_text("Save to use these settings, or choose a point to retake.");
                    }
                    Err((point, message)) => {
                        next.set_label("Save center only");
                        title.set_text("Check your calibration");
                        selection.set_selected(point);
                        let ranges = if Calibration::load().is_some() {
                            "previous"
                        } else {
                            "default"
                        };
                        hint.set_text(&format!(
                            "{message}\nRetake the selected point or keep the {ranges} ranges and save just your center."
                        ));
                        crate::debug_log::record(format_args!(
                            "calibration_review retry_point={point} reason={message}"
                        ));
                    }
                }
            } else {
                next.set_label("Capture");
                let name = targets[index - 1].0;
                title.set_text(&if resume.get().is_some() {
                    format!("Retake · {name}")
                } else {
                    format!("{index} / 5 · {name}")
                });
                hint.set_text(if index == 1 {
                    "Face forward naturally. Hold still until the dot fills."
                } else if index == 4 {
                    "Lift your chin slightly. Keep your face in view."
                } else {
                    "Point your nose toward the dot and hold still."
                });
            }
        })
    };
    {
        let (show, resume, samples) = (show.clone(), resume.clone(), samples.clone());
        retry.connect_clicked(move |_| {
            resume.set(Some(review_page));
            show(selection.selected() as usize + 1, *samples.borrow());
        });
    }
    {
        let (show, resume, stage, samples) =
            (show.clone(), resume.clone(), stage.clone(), samples.clone());
        back.connect_clicked(move |_| {
            let index = resume.take().unwrap_or_else(|| {
                resume.set(Some(stage.get()));
                stage.get() - 1
            });
            show(index, *samples.borrow());
        });
    }
    let current = stage.clone();
    next.connect_clicked(move |_| {
        let index = current.get();
        let mut m = motion.lock().unwrap();
        let Some(Live::Infrared(camera)) = &mut m.live else {
            hint.set_text("Tracker disconnected. Cancel and reconnect.");
            return;
        };
        if index == 0 {
            if let Err(error) = Calibration::save_marks(marks.get()) {
                crate::debug_log::record(format_args!(
                    "alignment_save_failed error={:?}",
                    error.kind()
                ));
                hint.set_text(
                    "Could not save alignment. Check your settings directory and try again.",
                );
                return;
            }
            camera.calibration.marks = marks.get();
            status.set_text("Tracker alignment saved");
            crate::debug_log::record(format_args!("alignment_saved"));
        }
        if index == review_page {
            let points = *samples.borrow();
            let (result, full) = match Calibration::fit(marks.get(), points) {
                Ok(result) => (result, true),
                Err(_) => (
                    Calibration {
                        marks: marks.get(),
                        center: points[0],
                        ..Calibration::load().unwrap_or_default()
                    },
                    false,
                ),
            };
            if let Err(error) = result.save() {
                crate::debug_log::record(format_args!(
                    "calibration_save_failed error={:?}",
                    error.kind()
                ));
                hint.set_text("Could not save calibration. Check your settings directory.");
                return;
            }
            camera.select(Some(result));
            crate::debug_log::record(format_args!("calibration_saved full={full}"));
            status.set_text(if full {
                "Calibration saved"
            } else {
                "Center saved · Movement ranges unchanged"
            });
            drop(m);
            if let Some(w) = weak.upgrade() {
                w.close();
            }
            return;
        }
        if index > 0 {
            let Ok(point) = measure(camera, changed.get(), index, &samples.borrow()) else {
                return;
            };
            samples.borrow_mut()[index - 1] = point;
        }
        show(resume.take().unwrap_or(index + 1), *samples.borrow());
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    // Act once on release so keyboard repeat cannot advance multiple points.
    let ready = Rc::new(Cell::new(false));
    let armed = ready.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        match key {
            gdk::Key::Escape => cancel.emit_clicked(),
            gdk::Key::space if stage.get() != review_page => armed.set(true),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    keys.connect_key_released(move |_, key, _, _| {
        if key == gdk::Key::space && ready.replace(false) {
            next.emit_clicked();
        }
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
        assert!(Calibration::fit([0.4, 0.6], [[0., 0.]; 5]).is_err());
    }

    #[test]
    fn comfortable_left_right_and_nod_ranges_are_independent() {
        let points = [[0., 0.], [-0.22, 0.], [0.38, 0.], [0., 0.12], [0., -0.18]];
        let c = Calibration::fit([0.3, 0.6], points).unwrap();
        for (i, p) in points.into_iter().skip(1).enumerate() {
            let expected = [-1., 1., 1., -1.][i];
            assert!((c.map(p)[i / 2] - expected).abs() < 1e-10);
            assert!((c.map(p.map(|v| v / 2.))[i / 2] - expected / 2.).abs() < 1e-10);
        }
        assert_eq!(c.map(points[0]), [0.; 2]);
    }

    #[test]
    fn small_upward_nod_works_with_either_camera_sign() {
        for sign in [-1., 1.] {
            let up = [0., sign * 0.045];
            let down = [0., -sign * 0.11];
            let c =
                Calibration::fit([0.3, 0.6], [[0., 0.], [-0.2, 0.], [0.2, 0.], up, down]).unwrap();
            assert!((0.9..=1.).contains(&c.map(up)[1]));
            assert!((c.map(down)[1] + 1.).abs() < 1e-10);
        }
    }

    #[test]
    fn short_nods_and_a_common_chin_dip_save_both_ranges() {
        for sign in [-1., 1.] {
            let points = [
                [0., 0.],
                [-0.3, 0.055],
                [0.2, 0.055],
                [0., 0.045 * sign],
                [0., -0.04 * sign],
            ];
            let c = Calibration::fit([0.3, 0.6], points).unwrap();
            assert!(c.valid());
            assert_eq!(c.map(points[0]), [0.; 2]);
            assert!(c.map(points[1])[1].abs() < 1e-10 && c.map(points[2])[1].abs() < 1e-10);
            assert!(c.map(points[1])[0] < -0.9 && c.map(points[2])[0] > 0.9);
            assert!((0.4..0.8).contains(&c.map(points[3])[1]));
            assert!((-0.8..-0.4).contains(&c.map(points[4])[1]));
        }
    }

    #[test]
    fn live_pitch_is_balanced_near_center_and_limits_short_nod_gain() {
        for bias in [-0.5, -0.37, 0., 0.37, 0.5] {
            let c = Calibration {
                vertical: [0., 0.11],
                bias: [0., bias],
                turn_pitch: [-0.5, -0.4],
                ..Calibration::default()
            };
            for degrees in [0.5_f64, 1., 1.5] {
                let p = degrees.to_radians();
                let up = c.tracking_map([0.01, p])[1];
                let down = c.tracking_map([0.01, -p])[1];
                assert!((up + down).abs() < 1e-10);
                assert!(up < 0.1);
            }
            for sign in [-1., 1.] {
                let end = 0.16_f64.max(0.11 * (1. + sign * bias).max(0.6));
                let mut previous = 0.;
                for i in 0..=120 {
                    let p = sign * end * (i as f64 / 100.);
                    let y = sign * c.tracking_map([0., p])[1];
                    assert!(y >= previous);
                    if i == 100 {
                        assert!((y - 1.).abs() < 1e-10);
                    }
                    previous = y;
                }
            }
        }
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
            .is_err()
        );
    }
}
