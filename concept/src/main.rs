mod capture;
mod infrared;
mod live;
mod motion;
mod placement;
use head_motion::sender::Sender;
use motion::Motion;
use std::time::{Duration, Instant};
mod profiles;
use profiles::{PRESETS, Profile, Profiles};
use std::cell::RefCell;
mod scene;
use gtk::{
    Orientation::{Horizontal, Vertical},
    gdk, glib,
    prelude::*,
};
use std::{cell::Cell, rc::Rc};

fn text(value: &str, style: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(value));
    l.add_css_class(style);
    l.set_xalign(0.);
    l
}
fn row() -> gtk::Box {
    gtk::Box::new(Horizontal, 12)
}
fn panel() -> gtk::Box {
    let b = gtk::Box::new(Vertical, 10);
    b.add_css_class("panel");
    b
}
fn button(name: &str, icon: &str) -> gtk::Button {
    let b = gtk::Button::new();
    let r = row();
    r.set_spacing(7);
    r.set_halign(gtk::Align::Center);
    r.append(&gtk::Image::from_icon_name(icon));
    r.append(&text(name, "buttontext"));
    b.set_child(Some(&r));
    b
}
fn reset(pose: &Cell<(f64, f64)>, canvas: &gtk::DrawingArea) {
    pose.set((0., 0.));
    canvas.queue_draw();
}
fn target(w: f64, h: f64, dx: f64, dy: f64) -> (f64, f64, f64) {
    let r = 26.0f64.min(w.min(h) * 0.15);
    (w * (0.5 + 0.32 * dx), h * (0.5 + 0.34 * dy), r)
}
fn wizard(parent: &gtk::ApplicationWindow, status: gtk::Label, motion: Rc<RefCell<Motion>>) {
    if matches!(motion.borrow().live, Some(live::Live::Infrared(_))) {
        placement::wizard(parent, motion, status);
        return;
    }
    let Some(app) = parent.application() else {
        return;
    };
    let monitor = parent
        .surface()
        .and_then(|surface| surface.display().monitor_at_surface(&surface));
    let win = gtk::ApplicationWindow::builder()
        .application(&app)
        .decorated(false)
        .default_width(960)
        .default_height(640)
        .title("Calibrate head movement")
        .build();
    let area = gtk::DrawingArea::new();
    let content = gtk::Box::new(Vertical, 0);
    content.add_css_class("wizard");
    win.set_child(Some(&content));
    let caption = gtk::Box::new(Vertical, 3);
    let count = text("Calibration demo · 1 / 5", "on");
    let prompt = text("Face forward", "heading");
    for l in [&count, &prompt] {
        l.set_xalign(0.5);
        caption.append(l);
    }
    content.append(&caption);
    area.set_vexpand(true);
    content.append(&area);
    let footer = gtk::Box::new(Vertical, 6);
    let hint = text("Face the dot. Space to advance, Esc to cancel.", "muted");
    hint.set_xalign(0.5);
    hint.set_wrap(true);
    footer.append(&hint);
    let controls = row();
    controls.set_halign(gtk::Align::Center);
    let cancel = gtk::Button::with_label("Cancel");
    let next = gtk::Button::with_label("Next");
    controls.append(&cancel);
    controls.append(&next);
    footer.append(&controls);
    content.append(&footer);
    let sizes = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
    sizes.add_widget(&caption);
    sizes.add_widget(&footer);
    let stage = Rc::new(Cell::new(0usize));
    let steps = [
        ("Face forward", 0., 0.),
        ("Turn left", -1., 0.),
        ("Turn right", 1., 0.),
        ("Look up", 0., -1.),
        ("Look down", 0., 1.),
    ];
    let index = stage.clone();
    area.set_draw_func(move |_, c, w, h| {
        let (_, dx, dy) = steps[index.get()];
        let (x, y, r) = target(w as f64, h as f64, dx, dy);
        c.set_source_rgb(1., 1., 1.);
        c.arc(x, y, r * 0.38, 0., std::f64::consts::TAU);
        c.fill().unwrap();
        c.set_line_width(3.);
        c.set_source_rgb(0.47, 0.91, 0.82);
        c.arc(x, y, r, 0., std::f64::consts::TAU);
        c.stroke().unwrap();
    });
    let weak = win.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            win.close();
        }
    });
    let weak = win.downgrade();
    next.connect_clicked(move |button| {
        if stage.get() == steps.len() - 1 {
            status.set_text("Demo complete · No data saved");
            if let Some(win) = weak.upgrade() {
                win.close();
            }
        } else {
            stage.set(stage.get() + 1);
            count.set_text(&format!("Calibration demo · {} / 5", stage.get() + 1));
            prompt.set_text(steps[stage.get()].0);
            if stage.get() == steps.len() - 1 {
                button.set_label("Finish");
            }
            area.queue_draw();
        }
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
fn profile_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let label = text("", "profile-name");
        label.set_max_width_chars(38);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        item.downcast_ref::<gtk::ListItem>()
            .unwrap()
            .set_child(Some(&label));
    });
    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let name = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .unwrap()
            .string();
        let label = item.child().and_downcast::<gtk::Label>().unwrap();
        label.set_text(&name);
        label.set_tooltip_text(Some(&name));
    });
    factory
}

fn save_as(
    parent: &gtk::ApplicationWindow,
    profiles: Rc<RefCell<Profiles>>,
    names: gtk::StringList,
    profile: gtk::DropDown,
) {
    let dialog = gtk::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Save profile as")
        .default_width(345)
        .resizable(false)
        .build();
    let content = gtk::Box::new(Vertical, 12);
    content.add_css_class("body");
    content.append(&text("Profile name", "strong"));
    let entry = gtk::Entry::builder()
        .placeholder_text("e.g. Flight simulator")
        .activates_default(true)
        .build();
    let error = text("", "error");
    error.set_visible(false);
    error.set_wrap(true);
    error.set_max_width_chars(28);
    let buttons = row();
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let save = gtk::Button::with_label("Save");
    save.add_css_class("accent");
    buttons.append(&cancel);
    buttons.append(&save);
    content.append(&entry);
    content.append(&error);
    content.append(&buttons);
    dialog.set_child(Some(&content));
    dialog.set_default_widget(Some(&save));
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(d) = weak.upgrade() {
            d.close()
        }
    });
    let weak = dialog.downgrade();
    save.connect_clicked(move |_| {
        let name = entry.text().trim().to_owned();
        let mut p = profiles.borrow_mut();
        if let Err(msg) = p.validate(&name) {
            error.set_text(msg);
            error.set_visible(true);
            return;
        }
        let old = p.selected;
        let values = p.items[old].values;
        p.items.push(Profile {
            name: name.clone(),
            values,
        });
        let index = p.items.len() - 1;
        p.selected = index;
        if let Err(e) = p.save(&Profiles::path()) {
            p.items.pop();
            p.selected = old;
            eprintln!("Saving profile failed: {e}");
            error.set_text("Couldn’t save. Check your configuration folder.");
            error.set_visible(true);
            return;
        }
        drop(p);
        names.append(&name);
        profile.set_selected(index as u32);
        if let Some(d) = weak.upgrade() {
            d.close();
        }
    });
    dialog.present();
}

fn persist(profiles: &Profiles, status: &gtk::Label) {
    if let Err(e) = profiles.save(&Profiles::path()) {
        eprintln!("Saving profiles failed: {e}");
        status.set_text("Save failed");
    } else if profiles.selected >= PRESETS {
        status.set_text("Saved");
    } else {
        status.set_text("Preset");
    }
}
const APP_ID: &str = "io.github.simondelacourt.Headway";

fn build(app: &gtk::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_data(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Headway")
        .icon_name(APP_ID)
        .default_width(866)
        .default_height(704)
        .build();
    let bar = gtk::HeaderBar::new();
    let title = gtk::Box::new(Horizontal, 8);
    let logo = gtk::Image::from_icon_name(APP_ID);
    logo.set_pixel_size(28);
    title.append(&logo);
    title.append(&text("Headway", "strong"));
    bar.set_title_widget(Some(&title));
    let badge = text("Simulation", "badge");
    bar.pack_start(&badge);
    win.set_titlebar(Some(&bar));
    let body = gtk::Box::new(Vertical, 10);
    body.add_css_class("body");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .hscrollbar_policy(gtk::PolicyType::External)
        .build();
    win.set_child(Some(&scroll));
    let top = row();
    let title = gtk::Box::new(Vertical, 4);
    title.set_hexpand(true);
    title.append(&text("Head movement", "title"));
    let subtitle = text("Drag the head or run a motion test.", "muted");
    subtitle.set_wrap(true);
    title.append(&subtitle);
    top.append(&title);
    let loaded = Profiles::load(&Profiles::path());
    let writable = loaded.is_ok();
    let profiles = Rc::new(RefCell::new(loaded.unwrap_or_else(|e| {
        eprintln!("Could not load profiles: {e}");
        Profiles::default()
    })));
    let names = gtk::StringList::new(&[]);
    for item in &profiles.borrow().items {
        names.append(&item.name);
    }
    let profile = gtk::DropDown::new(Some(names.clone()), None::<gtk::Expression>);
    profile.set_factory(Some(&profile_factory()));
    profile.set_selected(profiles.borrow().selected as u32);
    profile.set_tooltip_text(Some("Movement profile"));
    let save = gtk::Button::with_label("Save as…");
    save.set_sensitive(writable);
    let group = row();
    group.set_valign(gtk::Align::Center);
    group.set_spacing(8);
    group.append(&profile);
    group.append(&save);
    let status = text(
        if !writable {
            "Profiles could not be loaded. Saving disabled."
        } else if profiles.borrow().selected >= PRESETS {
            "Saved"
        } else {
            "Preset"
        },
        "muted",
    );
    let (parent, items, dropdown) = (win.downgrade(), profiles.clone(), profile.clone());
    save.connect_clicked(move |_| {
        if let Some(parent) = parent.upgrade() {
            save_as(&parent, items.clone(), names.clone(), dropdown.clone());
        }
    });
    top.append(&group);
    body.append(&top);
    let preview = gtk::Box::new(Vertical, 0);
    preview.add_css_class("preview");
    preview.set_overflow(gtk::Overflow::Hidden);
    let area = gtk::DrawingArea::builder()
        .content_height(236)
        .hexpand(true)
        .build();
    area.set_cursor_from_name(Some("grab"));
    let view = gtk::Stack::new();
    let ir = gtk::Picture::new();
    ir.set_can_shrink(true);
    view.set_vhomogeneous(false);
    view.set_hhomogeneous(false);
    ir.set_size_request(-1, 236);
    view.add_named(&area, Some("head"));
    view.add_named(&ir, Some("ir"));
    preview.append(&view);
    let ir_toggle = gtk::ToggleButton::with_label("Show IR");
    ir_toggle.set_visible(false);
    let actions = row();
    actions.add_css_class("actions");
    let state = text("Preview", "on");
    state.set_wrap(true);
    let motion = Rc::new(RefCell::new(Motion::default()));
    let output = gtk::Button::with_label("Start output");
    output.add_css_class("accent");
    output.set_tooltip_text(Some(
        "Send the preview to the local Rust bridge. A receiver must be running to use it.",
    ));
    let test = gtk::Button::with_label("Test motion");
    test.set_tooltip_text(Some(
        "Play the 18-second yaw and pitch test, bypassing sensitivity settings.",
    ));
    state.set_hexpand(true);
    let center = button("Recenter", "find-location-symbolic");
    let pause = gtk::ToggleButton::with_label("Pause");
    pause.set_width_request(95);
    actions.append(&state);
    actions.append(&test);
    actions.append(&ir_toggle);
    actions.append(&center);
    actions.append(&pause);
    actions.append(&output);
    preview.append(&actions);
    body.append(&preview);
    let lower = row();
    lower.set_spacing(14);
    let settings = panel();
    settings.set_hexpand(true);
    let heading = row();
    let label = text("Sensitivity", "heading");
    label.set_hexpand(true);
    heading.append(&label);
    status.set_wrap(true);
    status.set_xalign(1.);
    heading.append(&status);
    settings.append(&heading);
    let device = panel();
    device.set_width_request(225);
    device.append(&text("Tobii Eye Tracker 5", "heading"));
    let tracker = gtk::DrawingArea::builder().content_height(48).build();
    tracker.set_draw_func(|_, c, w, _| {
        let w = w as f64;
        c.set_line_cap(gtk::cairo::LineCap::Round);
        for (height, shade) in [(23., 0.36), (21., 0.05)] {
            c.set_line_width(height);
            c.set_source_rgb(shade, shade + 0.01, shade + 0.025);
            c.move_to(15., 24.);
            c.line_to(w - 15., 24.);
            c.stroke().unwrap();
        }
        for x in [24., w * 0.5, w - 24.] {
            c.set_source_rgb(0.15, 0.18, 0.23);
            c.arc(x, 24., 7., 0., std::f64::consts::TAU);
            c.fill().unwrap();
            c.set_source_rgb(0.02, 0.03, 0.04);
            c.arc(x, 24., 5., 0., std::f64::consts::TAU);
            c.fill().unwrap();
            c.set_source_rgb(0.89, 0.34, 0.31);
            c.arc(x - 1., 23., 1.7, 0., std::f64::consts::TAU);
            c.fill().unwrap();
        }
    });
    device.append(&tracker);
    let tracker_input = gtk::Button::with_label("Use tracker");
    tracker_input.set_tooltip_text(Some(
        "Start the Tobii infrared camera. Images stay in memory.",
    ));
    device.append(&tracker_input);
    let hint = text("Try the five-point demo.", "muted");
    hint.set_wrap(true);
    hint.set_max_width_chars(28);
    device.append(&hint);
    let calibrate = button("Try calibration", "view-fullscreen-symbolic");
    calibrate.add_css_class("accent");
    device.append(&calibrate);
    let m = motion.clone();
    let weak = win.downgrade();
    let m_for_wizard = m.clone();
    let cal_status = hint.clone();
    let cal_button = calibrate.clone();
    calibrate.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            let mut m = m.borrow_mut();
            m.stop();
            m.test = None;
            drop(m);
            wizard(&win, hint.clone(), m_for_wizard.clone())
        }
    });
    let pose = Rc::new(Cell::new((0_f64, 0_f64)));
    let pending = Rc::new(Cell::new(None::<glib::SourceId>));
    let syncing = Rc::new(Cell::new(false));
    let mut slider_rows = Vec::new();
    let mut sliders = Vec::new();
    for (i, label) in ["Left / right", "Up / down", "Center dead zone"]
        .iter()
        .enumerate()
    {
        let r = row();
        slider_rows.push(r.clone());
        let name = text(label, "setting");
        name.set_width_request(130);
        r.append(&name);
        let range = gtk::Scale::with_range(
            Horizontal,
            if i == 2 { 0. } else { 10. },
            if i == 2 { 30. } else { 100. },
            1.,
        );
        range.set_hexpand(true);
        range.set_round_digits(0);
        range.set_width_request(110);
        range.set_value(profiles.borrow().items[profiles.borrow().selected].values[i]);
        let value = text(&format!("{:.0}%", range.value()), "number");
        value.set_width_request(53);
        value.set_xalign(1.);
        let track = row();
        track.append(&range);
        track.append(&value);
        r.append(&track);
        settings.append(&r);
        let (a, profiles, status, syncing, pending) = (
            area.clone(),
            profiles.clone(),
            status.clone(),
            syncing.clone(),
            pending.clone(),
        );
        range.connect_value_changed(move |scale| {
            let v = scale.value();
            value.set_text(&format!("{v:.0}%"));
            if syncing.get() {
                return;
            }
            let mut items = profiles.borrow_mut();
            let index = items.selected;
            items.items[index].values[i] = v;
            if writable && index >= PRESETS {
                status.set_text("Saving…");
                if let Some(id) = pending.take() {
                    id.remove();
                }
                let (items, status, pending_save) =
                    (profiles.clone(), status.clone(), pending.clone());
                pending.set(Some(glib::timeout_add_local_once(
                    std::time::Duration::from_millis(250),
                    move || {
                        pending_save.take();
                        persist(&items.borrow(), &status);
                    },
                )));
            } else if writable {
                status.set_text("Use Save as… to keep edits");
            }
            a.queue_draw();
        });
        sliders.push(range);
    }
    lower.append(&settings);
    lower.append(&device);
    body.append(&lower);
    let (a, p, items, save_status, save_timer) = (
        area.clone(),
        pose.clone(),
        profiles.clone(),
        status.clone(),
        pending.clone(),
    );
    let m = motion.clone();
    profile.connect_selected_notify(move |g| {
        m.borrow_mut().test = None;
        let i = g.selected() as usize;
        let values = {
            let mut items = items.borrow_mut();
            if i >= items.items.len() {
                return;
            }
            items.selected = i;
            if writable {
                if let Some(id) = save_timer.take() {
                    id.remove();
                }
                persist(&items, &save_status);
            }
            items.items[i].values
        };
        syncing.set(true);
        for (scale, val) in sliders.iter().zip(values) {
            scale.set_value(val);
        }
        syncing.set(false);
        reset(&p, &a);
    });
    let items = profiles.clone();
    let timer = Rc::new(Cell::new(None::<glib::SourceId>));
    let source = timer.clone();
    let m = motion.clone();
    win.connect_close_request(move |_| {
        if let Some(id) = source.take() {
            id.remove();
        }
        let mut m = m.borrow_mut();
        m.stop();
        m.live = None;
        drop(m);
        if let Some(id) = pending.take() {
            id.remove();
            persist(&items.borrow(), &status);
        }
        glib::Propagation::Proceed
    });
    // The viewport reports logical pixels, independent of display density.
    let responsive_badge = badge.clone();
    let reflow = Rc::new(move |width: f64| {
        let orientation = |cutoff| if width < cutoff { Vertical } else { Horizontal };
        lower.set_orientation(orientation(760.));
        top.set_orientation(orientation(680.));
        // Reserve room for names even when the current preset is short.
        profile.set_width_request(if width < 490. { -1 } else { 280 });
        profile.set_hexpand(width < 680.);
        actions.set_orientation(orientation(680.));
        responsive_badge.set_visible(width >= 520.);
        for line in &slider_rows {
            line.set_orientation(orientation(435.));
        }
    });
    scroll.hadjustment().connect_page_size_notify(move |adj| {
        // Defer changes until GTK finishes allocating the viewport. Otherwise
        // its scroll range may still describe the previous row layout.
        let width = adj.page_size();
        let reflow = reflow.clone();
        glib::idle_add_local_once(move || reflow(width));
    });
    let m = motion.clone();
    area.set_draw_func(move |_, c, w, h| scene::draw(c, w, h, m.borrow().last));
    let (a, p, m) = (area.clone(), pose.clone(), motion.clone());
    center.connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        m.test = None;
        if let Some(live) = &mut m.live {
            live.recenter();
        }
        reset(&p, &a);
    });
    let (m, p) = (motion.clone(), pose.clone());
    tracker_input.connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        m.test = None;
        m.stop();
        p.set((0., 0.));
        m.error = None;
        if m.live.take().is_none() {
            match live::Live::open() {
                Ok(source) => m.live = Some(source),
                Err(e) => m.error = Some(e.to_string()),
            }
        }
    });
    let m = motion.clone();
    output.connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        m.error = None;
        if m.sender.is_some() {
            m.stop();
        } else {
            match Sender::open() {
                Ok(sender) => m.sender = Some(sender),
                Err(e) => m.error = Some(e.to_string()),
            }
        }
    });
    let (m, p) = (motion.clone(), pose.clone());
    test.connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        if m.live.is_some() {
            return;
        }
        p.set((0., 0.));
        if m.test.take().is_none() {
            m.test = Some(Instant::now());
        }
    });
    let drag = gtk::GestureDrag::new();
    let start = Rc::new(Cell::new((0., 0.)));
    let (s, p) = (start.clone(), pose.clone());
    drag.connect_drag_begin(move |_, _, _| s.set(p.get()));
    let weak = area.downgrade();
    let toggle = pause.clone();
    let m = motion.clone();
    let drag_pose = pose.clone();
    drag.connect_drag_update(move |_, dx, dy| {
        if toggle.is_active() || m.borrow().live.is_some() || m.borrow().test.is_some() {
            return;
        }
        let a = weak.upgrade().unwrap();
        let (x, y) = start.get();
        drag_pose.set((
            (x + dx * 2. / a.width() as f64).clamp(-1., 1.),
            (y + dy * 2. / a.height() as f64).clamp(-1., 1.),
        ));
        a.queue_draw();
    });
    area.add_controller(drag);
    let m = motion.clone();
    pause.connect_toggled(move |b| {
        m.borrow_mut().test = None;
        b.set_label(if b.is_active() { "Resume" } else { "Pause" });
    });

    // Keep sending stationary poses even while GTK skips drawing or is minimized.
    timer.set(Some(glib::timeout_add_local(
        Duration::from_millis(16),
        move || {
            let mut m = motion.borrow_mut();
            let previous = m.last;
            let values = profiles.borrow();
            let profile = values.items[values.selected].values;
            let paused = pause.is_active();
            let label = match m.tick(pose.get(), profile, paused) {
                Ok(label) => label,
                Err(e) => {
                    m.stop();
                    m.live = None;
                    m.last = head_motion::Pose::default();
                    m.error = Some(e.to_string());
                    "Preview".into()
                }
            };
            if m.last != previous {
                area.queue_draw();
            }
            let live = m.live.is_some();
            let sending = m.sender.is_some();
            let testing = m.test.is_some();
            let message = m.error.as_deref().unwrap_or(&label);
            if state.text() != message {
                state.set_text(message);
                state.set_css_classes(&[if m.error.is_some() {
                    "error"
                } else if paused {
                    "muted"
                } else {
                    "on"
                }]);
            }
            let set_button = |b: &gtk::Button, txt: &str| {
                if b.label().as_deref() != Some(txt) {
                    b.set_label(txt);
                }
            };
            set_button(
                &output,
                if sending {
                    "Stop output"
                } else {
                    "Start output"
                },
            );
            set_button(&test, if testing { "End test" } else { "Test motion" });
            set_button(
                &tracker_input,
                if live { "Use preview" } else { "Use tracker" },
            );
            test.set_visible(!live);
            test.set_sensitive(!paused);
            output.set_sensitive(!paused || sending);
            let camera = matches!(m.live, Some(live::Live::Infrared(_)));
            ir_toggle.set_visible(camera);
            if !camera {
                ir_toggle.set_active(false);
            }
            let show = camera && ir_toggle.is_active();
            if show {
                if let Some(live::Live::Infrared(c)) = &mut m.live
                    && let Some(image) = c.image.take()
                {
                    ir.set_paintable(Some(&infrared::texture(&image)));
                }
            } else if ir.paintable().is_some() {
                ir.set_paintable(None::<&gdk::Paintable>);
            }
            let page = if show { "ir" } else { "head" };
            if view.visible_child_name().as_deref() != Some(page) {
                view.set_visible_child_name(page);
                ir_toggle.set_label(if show { "Show head" } else { "Show IR" });
            }
            let source_label = if camera {
                "Infrared"
            } else if live {
                "UDP input"
            } else {
                "Simulation"
            };
            if badge.text() != source_label {
                badge.set_text(source_label);
                cal_button
                    .child()
                    .and_downcast::<gtk::Box>()
                    .unwrap()
                    .last_child()
                    .and_downcast::<gtk::Label>()
                    .unwrap()
                    .set_text(if camera {
                        "Calibrate"
                    } else {
                        "Try calibration"
                    });
                cal_status.set_text(if camera {
                    if placement::Calibration::load().is_some() {
                        "3D calibration loaded."
                    } else {
                        "3D tracking · Calibrate to set your range."
                    }
                } else {
                    "Try the five-point demo."
                });
                subtitle.set_text(if live {
                    "Face forward, then select Recenter."
                } else {
                    "Drag the head or run a motion test."
                });
            }
            let draggable = !paused && !testing && !live;
            if area.is_sensitive() != draggable {
                area.set_sensitive(draggable);
                area.set_cursor_from_name(Some(if draggable { "grab" } else { "default" }));
            }
            glib::ControlFlow::Continue
        },
    )));
    win.present();
}
fn main() -> glib::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-runtime")) {
        return match head_camera::Tracker::new() {
            Ok(_) => glib::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Cannot load tracking models: {e}");
                glib::ExitCode::FAILURE
            }
        };
    }
    glib::set_application_name("Headway");
    gtk::gio::resources_register_include!("headway.gresource").expect("embedded Headway icon");
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build);
    app.run()
}

#[cfg(test)]
mod display_tests;
