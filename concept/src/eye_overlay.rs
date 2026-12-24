use crate::capture::Preview;
use crate::infrared::texture;
use gtk::gdk;
use gtk::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

type Point = [f64; 2];

#[derive(Default, Clone, Copy)]
struct Marks {
    size: Point,
    image: Option<[Point; 2]>,
    chip: [Option<Point>; 2],
}
impl Marks {
    fn difference(self) -> Option<f64> {
        let [Some(a), Some(b)] = self.chip else {
            return None;
        };
        let [c, d] = self.image?;
        let distance = |x: Point, y: Point| (x[0] - y[0]).hypot(x[1] - y[1]);
        Some((distance(a, c) + distance(b, d)) / 2.)
    }
    fn draw(&self, c: &gtk::cairo::Context, w: i32, h: i32) {
        let [iw, ih] = self.size;
        if iw == 0. || ih == 0. {
            return;
        }
        let scale = (w as f64 / iw).min(h as f64 / ih);
        c.translate(w as f64 / 2., h as f64 / 2.);
        c.rectangle(-iw * scale / 2., -ih * scale / 2., iw * scale, ih * scale);
        c.clip();
        let marker = |[x, y]: Point, chip: bool| {
            let (x, y) = (x * scale, y * scale);
            if chip {
                c.arc(x, y, 7., 0., std::f64::consts::TAU);
            } else {
                c.move_to(x - 4., y);
                c.line_to(x + 4., y);
                c.move_to(x, y - 4.);
                c.line_to(x, y + 4.);
            }
            c.set_line_width(4.);
            c.set_source_rgba(0., 0., 0., 0.8);
            c.stroke_preserve().unwrap();
            c.set_line_width(2.);
            if chip {
                c.set_source_rgb(1., 0.74, 0.22);
            } else {
                c.set_source_rgb(0.28, 1., 0.92);
            }
            c.stroke().unwrap();
        };
        for p in self.chip.iter().flatten() {
            marker(*p, true);
        }
        for p in self.image.iter().flatten() {
            marker(*p, false);
        }
    }
}

// Fit a single pinhole scale and offset during alignment. The camera looks
// toward the wearer, so tracker right and up map to image left and up.
// Freeze the fit for the entire comparison, including face loss.
#[derive(Default)]
struct Alignment {
    samples: Vec<[f64; 3]>,
    fit: Option<[f64; 3]>,
}
impl Alignment {
    fn project(&mut self, frame: &Preview) -> Marks {
        let size = [frame.image.width as f64, frame.image.height as f64];
        let image = frame
            .eyelids
            .filter(|pair| pair.iter().flatten().all(|v| v.is_finite()));
        let mut rays = frame
            .chip
            .unwrap_or_default()
            .raw
            .map(|eye| eye.and_then(|[x, y, z]| (z > 0.).then_some([-x / z, -y / z])));
        rays.reverse();
        if self.fit.is_none() {
            if let ([Some(l), Some(r)], Some([a, b])) = (rays, image)
                && r[0] - l[0] > 0.02
                && (l[1] - r[1]).abs() < 0.025
                && (a[1] - b[1]).abs() < 8.
                && b[0] - a[0] > 6.
            {
                let f = (b[0] - a[0]) / (r[0] - l[0]);
                let offset = |i: usize| (a[i] + b[i] - f * (l[i] + r[i])) * 0.5;
                self.samples.push([f, offset(0), offset(1)]);
                if self.samples.len() == 12 {
                    self.fit = Some(std::array::from_fn(|i| {
                        self.samples.sort_by(|a, b| a[i].total_cmp(&b[i]));
                        (self.samples[5][i] + self.samples[6][i]) * 0.5
                    }));
                    self.samples.clear();
                }
            } else {
                self.samples.clear();
            }
        }
        let chip = rays.map(|ray| {
            let [x, y] = ray?;
            let [f, ox, oy] = self.fit?;
            Some([f * x + ox, f * y + oy])
        });
        Marks { size, image, chip }
    }
}

#[derive(Default)]
struct Summary {
    frames: u32,
    ir: u32,
    chip: u32,
    paired: u32,
    total: f64,
    missing_run: u32,
    longest_run: u32,
    gaps: u32,
    short_missing: u32,
    one_eye: u32,
    ir_only: u32,
    last_good: Option<Instant>,
}
impl Summary {
    fn sample(&mut self, m: Marks) {
        self.sample_at(m, Instant::now())
    }
    fn sample_at(&mut self, m: Marks, now: Instant) {
        self.frames += 1;
        self.ir += u32::from(m.image.is_some());
        if m.chip.iter().all(Option::is_some) {
            self.chip += 1;
            // Only count short gaps bracketed by actual measurements.
            if self.missing_run <= 2
                && self
                    .last_good
                    .is_some_and(|t| now.duration_since(t) <= Duration::from_millis(100))
            {
                self.short_missing += self.missing_run;
            }
            self.last_good = Some(now);
            self.missing_run = 0;
        } else {
            self.one_eye += u32::from(m.chip.iter().any(Option::is_some));
            self.ir_only += u32::from(m.image.is_some());
            self.gaps += u32::from(self.missing_run == 0);
            self.missing_run += 1;
            self.longest_run = self.longest_run.max(self.missing_run);
        }
        if let Some(distance) = m.difference() {
            self.paired += 1;
            self.total += distance;
        }
    }
    fn report(&self) -> String {
        let difference = if self.paired > 0 {
            format!("{:.1} px mean gap", self.total / self.paired as f64)
        } else {
            "No paired frames".into()
        };
        format!(
            "{} frames · IR {} · EyeChip {} · Both {} · {difference}\nEyeChip gaps {} · Longest {} frames · Short gaps cover {}/{} missing frames\nOne eye {} · IR available during gaps {}",
            self.frames,
            self.ir,
            self.chip,
            self.paired,
            self.gaps,
            self.longest_run,
            self.short_missing,
            self.frames - self.chip,
            self.one_eye,
            self.ir_only
        )
    }
}

#[derive(Default)]
struct State {
    alignment: Alignment,
    marks: Marks,
    started: Option<Instant>,
    summary: Summary,
}
pub struct View {
    pub widget: gtk::Box,
    picture: gtk::Picture,
    layer: gtk::DrawingArea,
    status: gtk::Label,
    compare: gtk::Button,
    state: Rc<RefCell<State>>,
}
impl View {
    pub fn new() -> Self {
        let state = Rc::new(RefCell::new(State::default()));
        let picture = gtk::Picture::new();
        picture.set_can_shrink(true);
        picture.set_size_request(-1, 236);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&picture));
        let layer = gtk::DrawingArea::new();
        let draw = state.clone();
        layer.set_draw_func(move |_, c, w, h| draw.borrow().marks.draw(c, w, h));
        overlay.add_overlay(&layer);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
        widget.append(&overlay);
        let legend = gtk::Label::new(None);
        legend.set_markup("<span foreground='#48ffea'>＋ IR eye openings</span>    <span foreground='#ffbd38'>○ EyeChip centers</span>");
        legend.set_wrap(true);
        widget.append(&legend);
        let status = crate::text("Face forward to align the markers.", "muted");
        status.set_wrap(true);
        status.set_justify(gtk::Justification::Center);
        widget.append(&status);
        let controls = crate::row();
        controls.set_halign(gtk::Align::Center);
        let reset = gtk::Button::with_label("Realign");
        let compare = gtk::Button::with_label("Compare 10 s");
        compare.set_sensitive(false);
        let s = state.clone();
        let start = compare.clone();
        reset.connect_clicked(move |_| {
            *s.borrow_mut() = State::default();
            start.set_sensitive(false);
        });
        let s = state.clone();
        compare.connect_clicked(move |b| {
            let mut s = s.borrow_mut();
            s.summary = Summary::default();
            s.started = Some(Instant::now());
            b.set_sensitive(false);
        });
        controls.append(&reset);
        controls.append(&compare);
        widget.append(&controls);
        Self {
            widget,
            picture,
            layer,
            status,
            compare,
            state,
        }
    }
    pub fn clear(&self) {
        if self.picture.paintable().is_some() {
            self.picture.set_paintable(None::<&gdk::Paintable>);
            *self.state.borrow_mut() = State::default();
            self.compare.set_sensitive(false);
            self.status.set_text("Face forward to align the markers.");
        }
    }
    pub fn update(&self, frame: &Preview) {
        self.picture.set_paintable(Some(&texture(&frame.image)));
        let mut s = self.state.borrow_mut();
        let marks = s.alignment.project(frame);
        s.marks = marks;
        self.layer.queue_draw();
        if let Some(start) = s.started {
            if start.elapsed() < Duration::from_secs(10) {
                s.summary.sample(marks);
                self.status.set_text(&format!(
                    "Comparing · {} s left",
                    10 - start.elapsed().as_secs()
                ));
                return;
            }
            s.started = None;
        }
        self.compare.set_sensitive(s.alignment.fit.is_some());
        let message = if s.summary.frames > 0 {
            s.summary.report()
        } else if frame.display_reset && marks.chip == [None, None] {
            "EyeChip display area is reset.".into()
        } else if frame.chip.is_none() {
            "Waiting for EyeChip data…".into()
        } else if frame
            .chip
            .is_some_and(|e| e.raw.iter().any(Option::is_none))
        {
            "EyeChip cannot see both eyes.".into()
        } else if marks.image.is_none() {
            "IR face unavailable.".into()
        } else if let Some(gap) = marks.difference() {
            format!("Approximate gap · {gap:.1} px")
        } else {
            "Face forward to align the markers.".into()
        };
        if self.status.text() != message {
            self.status.set_text(&message);
        }
    }
}

#[test]
fn freezes_alignment_and_drops_invalid_eyes() {
    let mut a = Alignment::default();
    let mut frame = Preview {
        image: head_camera::Image {
            width: 280,
            height: 280,
            stride: 280,
            pixels: vec![0; 280 * 280],
        },
        eyelids: Some([[-20., 10.], [20., 10.]]),
        display_reset: false,
        chip: Some(head_camera::Eyes {
            raw: [Some([-30., 0., 600.]), Some([30., 0., 600.])],
            ..Default::default()
        }),
    };
    for _ in 0..11 {
        assert_eq!(a.project(&frame).chip, [None, None]);
    }
    let mut summary = Summary::default();
    let m = a.project(&frame);
    assert_eq!(m.difference(), Some(0.));
    summary.sample(m);
    frame.eyelids = Some([[-16., 10.], [24., 10.]]);
    for _ in 0..20 {
        assert_eq!(a.project(&frame).difference(), Some(4.));
    }
    summary.sample(a.project(&frame));
    frame.chip.as_mut().unwrap().raw[0] = None;
    let m = a.project(&frame);
    assert_eq!(m.chip, [Some([-20., 10.]), None]);
    assert!(m.difference().is_none());
    summary.sample(m);
    assert_eq!(
        summary.report().lines().next().unwrap(),
        "3 frames · IR 3 · EyeChip 2 · Both 2 · 2.0 px mean gap"
    );
    frame.chip = None;
    assert_eq!(a.project(&frame).chip, [None, None]);
}

#[test]
#[ignore = "requires explicit camera consent and exclusive access to a Tobii 5"]
fn compare_live_eyes() {
    let mut model = head_camera::Tracker::new().unwrap();
    let mut camera = head_camera::Camera::open().unwrap();
    let mut alignment = Alignment::default();
    let mut summary = Summary::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) {
        let (mut image, chip) = camera.next_frame().unwrap();
        image.enhance();
        let eyelids = model.pose(&image).unwrap().map(|p| p.eyes);
        let marks = alignment.project(&Preview {
            image,
            chip,
            eyelids,
            display_reset: camera.display_reset,
        });
        if start.elapsed() >= Duration::from_secs(2) {
            summary.sample(marks);
        }
    }
    println!(
        "Reset display area: {}. {}",
        camera.display_reset,
        summary.report()
    );
    assert!(summary.paired > 0);
}

#[test]
fn short_gaps_need_valid_endpoints_and_a_time_limit() {
    let mut s = Summary::default();
    let t = Instant::now();
    for (ms, valid) in [
        (0, false),
        (30, true),
        (60, false),
        (90, false),
        (120, true),
        (150, false),
        (300, true),
        (330, false),
    ] {
        let m = Marks {
            chip: [Some([0.; 2]), valid.then_some([1.; 2])],
            image: Some([[0.; 2]; 2]),
            ..Default::default()
        };
        s.sample_at(m, t + Duration::from_millis(ms));
    }
    assert_eq!(
        (s.short_missing, s.gaps, s.longest_run, s.one_eye, s.ir_only),
        (2, 4, 2, 5, 5)
    );
}
