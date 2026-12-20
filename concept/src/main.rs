mod capture;
mod debug_log;
mod game_output;
mod games;
mod infrared;
mod live;
mod motion;
mod placement;
use game_output::Mode;
use motion::Motion;
use std::time::Duration;
mod profiles;
use profiles::{PRESETS, Profile, Profiles};
use std::cell::RefCell;
mod scene;
mod spatial;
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
fn target(w: f64, h: f64, dx: f64, dy: f64) -> (f64, f64, f64) {
    let r = 26.0f64.min(w.min(h) * 0.15);
    (w * (0.5 + 0.32 * dx), h * (0.5 + 0.34 * dy), r)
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
        let invert = p.items[old].invert;
        p.items.push(Profile {
            name: name.clone(),
            invert,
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
    build_window(app, Rc::new(RefCell::new(Motion::default())));
}

fn build_window(app: &gtk::Application, motion: Rc<RefCell<Motion>>) {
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
    let badge = text("Idle", "badge");
    bar.pack_start(&badge);
    bar.pack_end(&games::button(&win));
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
    let subtitle = text("Select Use tracker to start head tracking.", "muted");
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
    let state = text("Tracker off", "on");
    state.set_wrap(true);
    motion.borrow_mut().mode = Mode::load();
    debug_log::record(format_args!(
        "session_started version={} saved_mode={}",
        env!("CARGO_PKG_VERSION"),
        motion.borrow().mode.log_name()
    ));
    win.connect_is_active_notify(|win| {
        debug_log::record(format_args!("window_focus active={}", win.is_active()));
    });
    let modes = gtk::Box::new(Vertical, 6);
    modes.add_css_class("actions");
    let output_heading = row();
    let output_label = text("Game output", "strong");
    output_label.set_hexpand(true);
    output_heading.append(&output_label);
    let copy_log = gtk::Button::with_label("Copy debug log");
    copy_log.set_tooltip_text(Some(&debug_log::path().to_string_lossy()));
    copy_log.connect_clicked(|button| match debug_log::read() {
        Ok(log) => {
            button.display().clipboard().set_text(&log);
            button.set_label("Debug log copied");
        }
        Err(error) => {
            button.set_label("Could not read log");
            button.set_tooltip_text(Some(&error.to_string()));
        }
    });
    output_heading.append(&copy_log);
    modes.append(&output_heading);
    let trackir = gtk::CheckButton::with_label("TrackIR");
    let native = gtk::CheckButton::with_label("Native Tobii (experimental)");
    native.set_group(Some(&trackir));
    match motion.borrow().mode {
        Mode::TrackIr => trackir.set_active(true),
        Mode::NativeTobii => native.set_active(true),
    }
    // Keep radio navigation out of the main window's focus chain. A
    // mode change requires opening the selector while output is stopped.
    let selector = gtk::MenuButton::new();
    selector.set_halign(gtk::Align::Start);
    selector.set_label(motion.borrow().mode.label());
    let choices = gtk::Box::new(Vertical, 8);
    choices.add_css_class("output-choices");
    choices.append(&trackir);
    choices.append(&native);
    let menu = gtk::Popover::new();
    menu.set_child(Some(&choices));
    selector.set_popover(Some(&menu));
    modes.append(&selector);
    let mode_hint = text("", "muted");
    mode_hint.set_wrap(true);
    modes.append(&mode_hint);
    let native_setup = gtk::Button::with_label("Set up Native Tobii…");
    native_setup.set_halign(gtk::Align::Start);
    native_setup.set_visible(native.is_active());
    modes.append(&native_setup);
    let weak = win.downgrade();
    native_setup.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            game_output::native_setup(&win);
        }
    });
    let pause = gtk::ToggleButton::with_label("Pause");
    for (button, mode) in [(&trackir, Mode::TrackIr), (&native, Mode::NativeTobii)] {
        let motion = motion.clone();
        let setup = native_setup.clone();
        let menu = menu.downgrade();
        let selector = selector.downgrade();
        let pause = pause.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let (Some(menu), Some(selector)) = (menu.upgrade(), selector.upgrade()) else {
                return;
            };
            if !menu.is_visible()
                || pause.is_active()
                || motion.borrow().sender.is_some()
                || motion.borrow().mode == mode
            {
                return;
            }
            motion.borrow_mut().select_mode(mode);
            selector.set_label(mode.label());
            setup.set_visible(mode == Mode::NativeTobii);
            menu.popdown();
        });
    }
    let output = gtk::Button::with_label("Start output");
    output.set_sensitive(false);
    output.add_css_class("accent");
    output.set_tooltip_text(Some(
        "Select Games to set up a receiver. Start output before launching the game.",
    ));
    state.set_hexpand(true);
    let center = button("Recenter", "find-location-symbolic");
    pause.set_width_request(95);
    actions.append(&state);

    actions.append(&ir_toggle);
    actions.append(&center);
    actions.append(&pause);
    actions.append(&output);
    preview.append(&actions);
    body.append(&preview);
    body.append(&modes);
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
        "Start or stop tracking. Camera images stay in memory.",
    ));
    device.append(&tracker_input);
    let hint = text("Calibration is optional.", "muted");
    hint.set_wrap(true);
    hint.set_max_width_chars(28);
    device.append(&hint);
    let calibrate = button("Calibrate", "view-fullscreen-symbolic");
    let saved = gtk::CheckButton::with_label("Use saved calibration");
    saved.set_tooltip_text(Some("Restore your saved center and movement ranges. Turn off to center automatically with symmetric movement."));
    saved.set_visible(false);
    device.append(&saved);
    let tracker_motion = motion.clone();
    let saved_hint = hint.clone();
    let on_saved = saved.connect_toggled(move |button| {
        let mut m = tracker_motion.borrow_mut();
        let Some(live::Live::Infrared(camera)) = &mut m.live else {
            return;
        };
        match placement::Calibration::select_saved(button.is_active()) {
            Ok(choice) => {
                camera.select(choice);
                m.reset_response();
                saved_hint.set_text(if choice.is_some() {
                    "Saved calibration active."
                } else {
                    "Automatic centering · Symmetric turns"
                });
            }
            Err(_) => {
                saved_hint.set_text("Could not change calibration. Check your settings directory.")
            }
        }
    });
    device.append(&calibrate);
    let m = motion.clone();
    let weak = win.downgrade();
    let m_for_wizard = m.clone();
    let cal_status = hint.clone();
    calibrate.set_sensitive(false);
    let cal_button = calibrate.clone();
    calibrate.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            let mut m = m.borrow_mut();
            m.stop("calibration");
            drop(m);
            placement::wizard(&win, m_for_wizard.clone(), hint.clone())
        }
    });
    let pending = Rc::new(Cell::new(None::<glib::SourceId>));
    let syncing = Rc::new(Cell::new(false));
    let mut slider_rows = Vec::new();
    let mut sliders = Vec::new();
    for (i, label) in [
        "Left / right",
        "Up / down",
        "Center dead zone",
        "Response curve",
        "Smoothing",
    ]
    .iter()
    .enumerate()
    {
        let r = row();
        slider_rows.push(r.clone());
        let name = text(label, "setting");
        name.set_width_request(130);
        r.append(&name);
        let (min, max) = profiles::LIMITS[i];
        let range = gtk::Scale::with_range(Horizontal, min, max, 1.);
        match i {
            0 => r.set_tooltip_text(Some("Reduce this if turns go too far. Native Tobii leaves more of the turning range to the game.")),
            1 => r.set_tooltip_text(Some("Adjust how far the view moves when you nod.")),
            3 => r.set_tooltip_text(Some("Higher values soften small movements while keeping the same reach at a full turn.")),
            4 => r.set_tooltip_text(Some("Increase this if turns happen too quickly. It reduces shake and limits camera turn speed. Set to 0% for immediate output.")),
            _ => {}
        }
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
    let direction = row();
    let mut switches = Vec::new();
    for (i, label) in ["Invert yaw", "Invert pitch"].into_iter().enumerate() {
        let toggle = gtk::CheckButton::with_label(label);
        toggle.set_tooltip_text(Some(if i == 0 {
            "Reverse left and right in game output only."
        } else {
            "Reverse up and down in game output only."
        }));
        let items = profiles.clone();
        toggle.set_active(items.borrow().items[items.borrow().selected].invert[i]);
        let sync = syncing.clone();
        let message = status.clone();
        toggle.connect_toggled(move |t| {
            if sync.get() {
                return;
            }
            let mut list = items.borrow_mut();
            let index = list.selected;
            list.items[index].invert[i] = t.is_active();
            if writable && index >= PRESETS {
                persist(&list, &message);
            } else if writable {
                message.set_text("Use Save as… to keep edits");
            }
        });
        direction.append(&toggle);
        switches.push(toggle);
    }
    settings.append(&direction);
    let spatial = gtk::CheckButton::with_label("Head position and roll");
    spatial.set_tooltip_text(Some("Experimental. Track leaning and head tilt. Use Recenter while facing forward. Requires the updated game receiver."));
    spatial.set_active(profiles.borrow().spatial);
    let spatial_profiles = profiles.clone();
    let message = status.clone();
    spatial.connect_toggled(move |button| {
        let mut prefs = spatial_profiles.borrow_mut();
        prefs.spatial = button.is_active();
        debug_log::record(format_args!("spatial_tracking enabled={}", prefs.spatial));
        if writable {
            persist(&prefs, &message);
        }
    });
    settings.append(&spatial);
    let spatial_status = text("", "muted");
    spatial_status.set_wrap(true);
    spatial_status.set_visible(false);
    settings.append(&spatial_status);
    lower.append(&settings);
    lower.append(&device);
    body.append(&lower);
    let (items, save_status, save_timer) = (profiles.clone(), status.clone(), pending.clone());
    profile.connect_selected_notify(move |g| {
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
        for (toggle, inverted) in switches.iter().zip(items.borrow().items[i].invert) {
            toggle.set_active(inverted);
        }
        syncing.set(false);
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
        m.stop("window-closed");
        debug_log::record(format_args!("session_closed"));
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
    area.set_draw_func(move |_, c, w, h| {
        let m = m.borrow();
        scene::draw(c, w, h, m.last, m.extra)
    });
    let m = motion.clone();
    center.clone().connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        m.reset_response();
        if let Some(live) = &mut m.live {
            live.recenter();
        }
    });
    let m = motion.clone();
    let pause_input = pause.clone();
    tracker_input.connect_clicked(move |_| {
        pause_input.set_active(false);
        let mut m = m.borrow_mut();
        m.stop("tracker-toggle");
        m.error = None;
        if m.live.take().is_none() {
            match live::Live::open() {
                Ok(source) => {
                    debug_log::record(format_args!("tracker_started"));
                    m.live = Some(source);
                }
                Err(error) => {
                    debug_log::record(format_args!("tracker_start_failed error={error}"));
                    m.error = Some(error.to_string());
                }
            }
        } else {
            debug_log::record(format_args!("tracker_stopped"));
        }
    });
    let m = motion.clone();
    let parent = win.downgrade();
    output.connect_clicked(move |_| {
        let mut m = m.borrow_mut();
        m.error = None;
        if m.sender.is_some() {
            m.stop("stop-button");
        } else {
            let mode = m.mode;
            let result = match mode {
                Mode::TrackIr => m.start_output(None),
                Mode::NativeTobii => (|| {
                    let win = parent
                        .upgrade()
                        .ok_or_else(|| std::io::Error::other("Window closed."))?;
                    let size = game_output::screen_size(&win)?;
                    game_output::install_helper()?;
                    m.start_output(Some(size))
                })(),
            };
            match result {
                Ok(()) if mode == Mode::TrackIr => {
                    drop(m);
                    if let Some(win) = parent.upgrade() {
                        games::review_updates(&win);
                    }
                }
                Ok(()) => {}
                Err(error) => {
                    debug_log::record(format_args!(
                        "output_start_failed mode={} error={error}",
                        mode.log_name()
                    ));
                    m.error = Some(error.to_string());
                }
            }
        }
    });
    let m = motion.clone();
    pause.connect_toggled(move |b| {
        let m = m.borrow();
        debug_log::record(format_args!(
            "pause_changed paused={} mode={} output_active={}",
            b.is_active(),
            m.mode.log_name(),
            m.sender.is_some()
        ));
        b.set_label(if b.is_active() { "Resume" } else { "Pause" });
    });

    // Keep sending stationary poses even while GTK skips drawing or is minimized.
    timer.set(Some(glib::timeout_add_local(
        Duration::from_millis(16),
        move || {
            let mut m = motion.borrow_mut();
            let previous = (m.last, m.extra);
            let values = profiles.borrow();
            let profile = &values.items[values.selected];
            let paused = pause.is_active();
            let label = match m.tick(profile.values, profile.invert, paused, values.spatial) {
                Ok(label) => label,
                Err(e) => {
                    debug_log::record(format_args!("tracking_or_output_error error={e}"));
                    m.stop("tracking-or-output-error");
                    m.live = None;
                    m.last = head_motion::Pose::default();
                    m.extra = None;
                    m.error = Some(e.to_string());
                    "Tracker off".into()
                }
            };
            if (m.last, m.extra) != previous {
                area.queue_draw();
            }
            let live = m.live.is_some();
            let sending = m.sender.is_some();

            let locked = sending || paused;
            if locked && menu.is_visible() {
                menu.popdown();
            }
            selector.set_sensitive(!locked);
            // The chosen mode is authoritative, even after focus changes.
            let active = match m.mode {
                Mode::TrackIr => &trackir,
                Mode::NativeTobii => &native,
            };
            if !menu.is_visible() && !active.is_active() {
                active.set_active(true);
            }
            let help = if sending {
                "Stop output to change mode."
            } else if paused {
                "Resume to change mode."
            } else {
                ""
            };
            if mode_hint.text() != help {
                mode_hint.set_text(help);
            }
            mode_hint.set_visible(locked);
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
            set_button(
                &tracker_input,
                if live { "Stop tracker" } else { "Use tracker" },
            );
            center.set_sensitive(match &m.live {
                Some(live::Live::Infrared(c)) => c.stable_center().is_some(),
                _ => live,
            });
            pause.set_sensitive(live);

            let camera = matches!(m.live, Some(live::Live::Infrared(_)));
            spatial_status.set_visible(values.spatial);
            if values.spatial {
                let message = match m.extra {
                    Some((roll, [x, y, z])) => {
                        format!("Roll {roll:.0}° · X {x:.0}  Y {y:.0}  Z {z:.0} mm (est.)")
                    }
                    None if !camera => {
                        "Use the Tobii camera to track leaning and tilt.".to_string()
                    }
                    None if paused => "Head position paused.".to_string(),
                    None => "Face forward to center head position.".to_string(),
                };
                if spatial_status.text() != message {
                    spatial_status.set_text(&message);
                }
            }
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
                "Idle"
            };
            if badge.text() != source_label {
                badge.set_text(source_label);
                cal_button.set_sensitive(camera);
                saved.set_visible(camera && placement::Calibration::load().is_some());
                cal_status.set_text(match &m.live {
                    Some(live::Live::Infrared(c)) if c.using_saved => "Saved calibration active.",
                    Some(live::Live::Infrared(_)) => "Automatic centering · Symmetric turns",
                    _ => "Calibration is optional.",
                });
            }
            let centering = matches!(&m.live, Some(live::Live::Infrared(c)) if c.centering());
            if let Some(live::Live::Infrared(c)) = &m.live {
                if c.using_saved {
                    saved.set_visible(true);
                }
                if saved.is_active() != c.using_saved {
                    saved.block_signal(&on_saved);
                    saved.set_active(c.using_saved);
                    saved.unblock_signal(&on_saved);
                }
            }
            saved.set_sensitive(!sending);
            output.set_sensitive(sending || (live && !paused && !centering));
            let guidance = if centering {
                "Face forward and hold still. For an off-center tracker, select Recenter."
            } else if sending && !paused && !m.game_connected {
                if m.was_connected {
                    "Game not responding. Return to the game to resume tracking."
                } else {
                    match m.mode {
                        Mode::TrackIr => "Open Games for setup, or launch your configured game.",
                        Mode::NativeTobii => "Launch your game with the Native Tobii Steam option.",
                    }
                }
            } else if camera {
                "Select Recenter if your seating position changes."
            } else if live {
                "Face forward, then select Recenter."
            } else {
                "Select Use tracker to start head tracking."
            };
            if subtitle.text() != guidance {
                subtitle.set_text(guidance);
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
