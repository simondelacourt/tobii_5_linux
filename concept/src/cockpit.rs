//! Fullscreen local preview. Reads the worker snapshot, never opens a sender.
use crate::{engine::Shared, game_output::Mode};
use gtk::{gdk, glib, prelude::*};
use std::{cell::Cell, rc::Rc};
mod world;
use world::View;

// Keep Cairo's work bounded independently of compositor scaling. GTK
// scales this texture while the overlay stays at the desktop resolution.
fn scene_size(width: i32, height: i32, scale: i32) -> (i32, i32) {
    let factor = (scale as f64)
        .min(1600. / width as f64)
        .min(900. / height as f64);
    let dimension = |n: i32| (n as f64 * factor).round().max(1.) as i32;
    (dimension(width), dimension(height))
}

fn render(width: i32, height: i32, view: View) -> gdk::MemoryTexture {
    use gtk::cairo::{Context, Format, ImageSurface};
    let surface = ImageSurface::create(Format::ARgb32, width, height).unwrap();
    world::draw(&Context::new(&surface).unwrap(), width, height, view);
    let stride = surface.stride() as usize;
    let format = if cfg!(target_endian = "little") {
        gdk::MemoryFormat::B8g8r8a8Premultiplied
    } else {
        gdk::MemoryFormat::A8r8g8b8Premultiplied
    };
    let bytes = glib::Bytes::from_owned(surface.take_data().unwrap());
    gdk::MemoryTexture::new(width, height, format, &bytes, stride)
}

// A first-person camera turns opposite the outgoing scene rotation.
// Native Tobii also uses the opposite pitch convention from TrackIR.
fn view_angles(mode: Mode, yaw: f64, pitch: f64) -> (f64, f64) {
    (
        -yaw,
        if mode == Mode::NativeTobii {
            pitch
        } else {
            -pitch
        },
    )
}

fn open(parent: &gtk::ApplicationWindow, motion: Shared, wake: std::thread::Thread) {
    let win = gtk::Window::builder()
        .title("Cockpit")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(960)
        .default_height(540)
        .build();
    let layer = gtk::Overlay::new();
    let area = gtk::Picture::new();
    area.set_can_shrink(true);
    area.set_keep_aspect_ratio(false);
    layer.set_child(Some(&area));
    win.set_child(Some(&layer));
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    bar.add_css_class("cab-bar");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::Start);
    bar.set_margin_top(16);
    layer.add_overlay(&bar);
    let status = gtk::Label::new(None);
    status.set_max_width_chars(32);
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let action = gtk::Button::with_label("Start preview");
    let gain = gtk::Button::with_label("View ×1");
    gain.set_tooltip_text(Some(
        "Cycle preview amplification. Game output stays unchanged.",
    ));
    let close = gtk::Button::with_label("Exit · Esc");
    bar.append(&status);
    bar.append(&action);
    bar.append(&gain);
    bar.append(&close);
    let w = win.downgrade();
    close.connect_clicked(move |_| {
        if let Some(win) = w.upgrade() {
            win.close();
        }
    });
    let hint = gtk::Label::new(None);
    hint.add_css_class("cab-bar");
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::Center);
    hint.set_visible(false);
    hint.set_can_target(false);
    layer.add_overlay(&hint);
    action.set_tooltip_text(Some("Recenter while looking straight ahead (R)"));
    let key = gtk::EventControllerKey::new();
    let shortcut = action.clone();
    let w = win.downgrade();
    key.connect_key_pressed(move |_, k, _, _| {
        if matches!(k, gdk::Key::r | gdk::Key::R)
            && shortcut.is_sensitive()
            && shortcut.label().as_deref() == Some("Recenter")
        {
            shortcut.emit_clicked();
            return glib::Propagation::Stop;
        }
        if k == gdk::Key::Escape {
            if let Some(win) = w.upgrade() {
                win.close();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(key);
    let m = motion.clone();
    action.connect_clicked(move |_| {
        let mut m = m.lock().unwrap();
        if m.live.is_some() {
            m.toggle_recenter();
        } else {
            m.ensure_input(&wake);
        }
    });
    let m = motion.clone();
    win.connect_close_request(move |_| {
        m.lock().unwrap().cancel_recenter();
        glib::Propagation::Proceed
    });
    let factor = Rc::new(Cell::new(1u8));
    let f = factor.clone();
    gain.connect_clicked(move |b| {
        let n = match f.get() {
            1 => 2,
            2 => 4,
            4 => 6,
            6 => 8,
            _ => 1,
        };
        f.set(n);
        b.set_label(&format!("View ×{n}"));
    });
    let manual = Rc::new(Cell::new(View::default()));
    let drag = gtk::GestureDrag::new();
    let pos = manual.clone();
    drag.connect_drag_update(move |gesture, x, y| {
        if let Some(widget) = gesture.widget() {
            pos.set(View {
                yaw: (x * 170. / widget.width().max(1) as f64).clamp(-100., 100.),
                pitch: (-y * 110. / widget.height().max(1) as f64).clamp(-65., 65.),
                ..Default::default()
            });
        }
    });
    let pos = manual.clone();
    drag.connect_drag_end(move |_, _, _| pos.set(View::default()));
    area.add_controller(drag);
    let displayed = Cell::new(None);
    area.add_tick_callback(move |area, _| {
        let (live, paused, pose, extra, mode, label, recenter) = {
            let m = motion.lock().unwrap();
            (
                m.live.is_some(),
                m.settings.paused,
                m.command(),
                m.extra,
                m.mode,
                m.error.clone().unwrap_or_else(|| m.label.clone()),
                m.recenter_status(),
            )
        };
        let feedback = recenter.feedback();
        if let Some(message) = feedback
            && hint.text() != message
        {
            hint.set_text(message);
        }
        hint.set_visible(feedback.is_some());
        let narrow = area.width() < 690;
        bar.set_orientation(if narrow {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        });
        status.set_visible(!narrow || area.height() >= 440);
        let mut v = manual.get();
        let mut caption = "Drag to look around".to_string();
        if live {
            let gain = f64::from(factor.get());
            let (roll, [x, y, z]) = extra.unwrap_or_default();
            let (yaw, pitch) = view_angles(mode, pose.yaw, pose.pitch);
            v = View {
                yaw: (yaw * gain).clamp(-105., 105.),
                pitch: (pitch * gain).clamp(-65., 65.),
                roll: roll.into(),
                offset: [x as f64 / 1000., y as f64 / 1000., -z as f64 / 1000.],
            };
            caption =
                if paused || !matches!(label.split(" · ").next(), Some("Tracking" | "UDP input")) {
                    label
                } else {
                    format!("Yaw {yaw:+.1}°   Pitch {pitch:+.1}°")
                };
        } else if label != "Tracker off" && !label.is_empty() {
            caption = label;
        }

        if status.text() != caption {
            status.set_text(&caption);
        }
        let name = if recenter.pending() {
            "Cancel"
        } else if live {
            "Recenter"
        } else {
            "Start preview"
        };
        if action.label().as_deref() != Some(name) {
            action.set_label(name);
        }
        action.set_sensitive(!paused);
        gain.set_visible(live);
        let (width, height) = scene_size(area.width(), area.height(), area.scale_factor());
        let next = Some((width, height, v));
        if displayed.replace(next) != next {
            area.set_paintable(Some(&render(width, height, v)));
        }
        glib::ControlFlow::Continue
    });
    win.fullscreen();
    win.present();
}

pub fn button(
    parent: &gtk::ApplicationWindow,
    motion: &Shared,
    wake: &std::thread::Thread,
) -> gtk::Button {
    let b = gtk::Button::with_label("Cockpit");
    b.set_tooltip_text(Some(
        "Test your profile in a fullscreen 3D cockpit. No game required.",
    ));
    let parent = parent.downgrade();
    let (motion, wake) = (motion.clone(), wake.clone());
    b.connect_clicked(move |_| {
        if let Some(w) = parent.upgrade() {
            open(&w, motion.clone(), wake.clone());
        }
    });
    b
}

#[test]
fn first_person_view_uses_both_receiver_conventions() {
    for sign in [-1., 1.] {
        let expected = (sign * 20., sign * 8.);
        assert_eq!(
            view_angles(Mode::TrackIr, -sign * 20., -sign * 8.),
            expected
        );
        assert_eq!(
            view_angles(Mode::NativeTobii, -sign * 20., sign * 8.),
            expected
        );
    }
}

#[test]
fn bounded_texture_preserves_aspect_and_small_displays() {
    assert_eq!(scene_size(2560, 1080, 2), (1600, 675));
    assert_eq!(scene_size(5120, 2160, 1), (1600, 675));
    assert_eq!(scene_size(1080, 1920, 2), (506, 900));
    assert_eq!(scene_size(640, 360, 1), (640, 360));
    assert_eq!(scene_size(640, 360, 2), (1280, 720));
}

#[cfg(test)]
mod pitch_check;

#[cfg(test)]
mod model_check;

#[cfg(test)]
mod position_check;
