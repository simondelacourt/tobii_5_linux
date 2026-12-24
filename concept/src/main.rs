mod capture;
mod cockpit;
mod debug_log;
mod eye_overlay;
mod game_output;
mod games;
mod infrared;
mod live;
mod motion;
mod placement;
mod support;
use game_output::Mode;
mod engine;
use engine::Shared;
use std::time::Duration;
mod processing;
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
    build_window(app, Shared::default());
}

fn build_window(app: &gtk::Application, motion: Shared) {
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
        .default_height(626)
        .build();
    let bar = gtk::HeaderBar::new();
    let title = gtk::Box::new(Horizontal, 8);
    let logo = gtk::Image::from_icon_name(APP_ID);
    logo.set_pixel_size(28);
    title.append(&logo);
    title.append(&text("Headway", "strong"));
    bar.pack_start(&title);
    let brand = title;
    let pages = gtk::Stack::new();
    pages.set_hhomogeneous(false);
    pages.set_vhomogeneous(false);
    let nav = gtk::StackSwitcher::builder().stack(&pages).build();
    nav.add_css_class("navigation");
    // Keep the titlebar's minimum width independent of the tabs. On small
    // displays the same pages are selected below the header instead.
    let header_tabs = gtk::ScrolledWindow::builder()
        .child(&nav)
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .build();
    bar.set_title_widget(Some(&header_tabs));
    win.set_titlebar(Some(&bar));
    let body = gtk::Box::new(Vertical, 16);
    body.add_css_class("body");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .hscrollbar_policy(gtk::PolicyType::External)
        .build();
    let root = gtk::Box::new(Vertical, 0);
    let compact = gtk::StackSwitcher::builder()
        .stack(&pages)
        .visible(false)
        .build();
    compact.add_css_class("navigation");
    root.append(&compact);
    scroll.set_vexpand(true);
    root.append(&scroll);
    win.set_child(Some(&root));
    let top = row();
    let title = gtk::Box::new(Vertical, 4);
    title.set_hexpand(true);
    let state = text("Tracker off", "title");
    state.set_wrap(true);
    title.append(&state);
    let subtitle = text(
        "Face forward and start tracking before launching your game.",
        "muted",
    );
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
    let primary = row();
    primary.set_valign(gtk::Align::Center);
    top.append(&primary);
    body.append(&top);
    let preview = gtk::Box::new(Vertical, 0);
    preview.add_css_class("preview");
    preview.set_overflow(gtk::Overflow::Hidden);
    let area = gtk::DrawingArea::builder()
        .content_height(260)
        .hexpand(true)
        .build();

    let view = gtk::Stack::new();
    let ir = eye_overlay::View::new();
    view.set_vhomogeneous(false);
    view.set_hhomogeneous(false);
    view.add_named(&area, Some("head"));
    view.add_named(&ir.widget, Some("ir"));
    preview.append(&view);
    let ir_toggle = gtk::ToggleButton::with_label("Show IR");
    ir_toggle.set_visible(false);
    let actions = row();
    actions.add_css_class("actions");

    motion.lock().unwrap().mode = Mode::load();
    debug_log::record(format_args!(
        "session_started version={} saved_mode={}",
        env!("CARGO_PKG_VERSION"),
        motion.lock().unwrap().mode.log_name()
    ));
    win.connect_is_active_notify(|win| {
        debug_log::record(format_args!("window_focus active={}", win.is_active()));
    });
    let modes = panel();
    let output_heading = row();
    let output_label = text("Game output", "heading");
    output_label.set_hexpand(true);
    output_heading.append(&output_label);
    let games = games::button(&win);
    let mode_controls = row();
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

    modes.append(&output_heading);
    let trackir = gtk::CheckButton::with_label("TrackIR");
    let native = gtk::CheckButton::with_label("Native Tobii (experimental)");
    native.set_group(Some(&trackir));
    let flight = gtk::CheckButton::with_label("FlightGear");
    flight.set_group(Some(&trackir));
    match motion.lock().unwrap().mode {
        Mode::TrackIr => trackir.set_active(true),
        Mode::NativeTobii => native.set_active(true),
        Mode::FlightGear => flight.set_active(true),
    }
    // Keep radio navigation out of the main window's focus chain. A
    // mode change requires opening the selector while output is stopped.
    let selector = gtk::MenuButton::new();
    selector.set_halign(gtk::Align::Start);
    selector.set_label(motion.lock().unwrap().mode.label());
    let choices = gtk::Box::new(Vertical, 8);
    choices.add_css_class("output-choices");
    choices.append(&trackir);
    choices.append(&native);
    choices.append(&flight);
    let menu = gtk::Popover::new();
    menu.set_child(Some(&choices));
    selector.set_popover(Some(&menu));
    mode_controls.append(&selector);
    let mode_hint = text("", "muted");
    mode_hint.set_wrap(true);
    modes.append(&mode_hint);
    let native_setup = gtk::Button::with_label("Steam setup…");
    native_setup.set_halign(gtk::Align::Start);
    native_setup.set_visible(native.is_active());
    games.set_visible(trackir.is_active());
    let flight_setup = gtk::Button::with_label("FlightGear setup…");
    flight_setup.set_visible(flight.is_active());
    let parent = win.downgrade();
    flight_setup.connect_clicked(move |_| {
        if let Some(win) = parent.upgrade() {
            game_output::flight_setup(&win);
        }
    });
    mode_controls.append(&flight_setup);
    mode_controls.append(&games);
    mode_controls.append(&native_setup);
    output_heading.append(&mode_controls);
    let game_setup = games.clone();
    let weak = win.downgrade();
    native_setup.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            game_output::native_setup(&win);
        }
    });
    let pause = gtk::ToggleButton::with_label("Pause");
    for (button, mode) in [
        (&trackir, Mode::TrackIr),
        (&native, Mode::NativeTobii),
        (&flight, Mode::FlightGear),
    ] {
        let motion = motion.clone();
        let setup = native_setup.clone();
        let fg = flight_setup.clone();
        let games = game_setup.clone();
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
            if !menu.is_visible() || pause.is_active() {
                return;
            }
            {
                let mut m = motion.lock().unwrap();
                if m.sender.is_some() || m.mode == mode {
                    return;
                }
                m.select_mode(mode);
            }
            selector.set_label(mode.label());
            setup.set_visible(mode == Mode::NativeTobii);
            fg.set_visible(mode == Mode::FlightGear);
            games.set_visible(mode == Mode::TrackIr);
            menu.popdown();
        });
    }
    let worker = engine::Worker::spawn(&motion).expect("start motion processing");
    let wake = worker.thread();
    let tracking = gtk::Button::with_label("Start tracking");
    tracking.add_css_class("accent");
    tracking.set_tooltip_text(Some(
        "Start the tracker and send movement to your game. Stop tracking to release the camera.",
    ));
    let stop_preview = gtk::Button::with_label("Stop preview");
    stop_preview.set_visible(false);
    primary.append(&stop_preview);
    primary.append(&pause);
    primary.append(&tracking);
    let center = gtk::Button::with_label("Recenter");
    center.set_width_request(106);
    let tools = row();
    tools.set_spacing(8);
    tools.append(&ir_toggle);
    tools.append(&center);

    group.set_hexpand(true);
    actions.append(&group);
    actions.append(&tools);
    preview.append(&actions);
    body.append(&preview);
    let settings = panel();
    let heading = row();
    let label = text("Sensitivity", "heading");
    label.set_hexpand(true);
    heading.append(&label);
    status.set_wrap(true);
    status.set_xalign(1.);
    heading.append(&status);
    settings.append(&heading);
    let advanced = gtk::Expander::new(Some("Advanced movement"));
    let more = gtk::Box::new(Vertical, 10);
    more.set_margin_top(10);
    advanced.set_child(Some(&more));
    let device = panel();
    device.append(&text("Centering", "heading"));
    let cockpit = cockpit::button(&win, &motion, &wake);
    tools.prepend(&cockpit);
    let fallback = text("Using fallback processing · See diagnostics", "muted");
    fallback.set_visible(false);
    body.append(&fallback);
    let hint = text(
        "Automatic centering is on by default. Calibrate only if you need custom movement ranges.",
        "muted",
    );
    hint.set_wrap(true);
    hint.set_max_width_chars(70);
    device.append(&hint);
    let calibrate = button("Calibrate", "view-fullscreen-symbolic");
    let saved = gtk::CheckButton::with_label("Use saved calibration");
    saved.set_tooltip_text(Some("Restore your saved center and movement ranges. Turn off to center automatically with symmetric movement."));
    saved.set_visible(false);
    device.append(&saved);
    let tracker_motion = motion.clone();
    let saved_hint = hint.clone();
    let on_saved = saved.connect_toggled(move |button| {
        let mut m = tracker_motion.lock().unwrap();
        if m.sender.is_some() {
            return;
        }
        match placement::Calibration::select_saved(button.is_active()) {
            Ok(choice) => {
                if let Some(live::Live::Infrared(camera)) = &mut m.live {
                    camera.select(choice);
                }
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
    calibrate.set_halign(gtk::Align::Start);
    device.append(&calibrate);
    let cal_lock = text("Stop tracking to calibrate.", "muted");
    cal_lock.set_wrap(true);
    device.append(&cal_lock);
    let m = motion.clone();
    let weak = win.downgrade();
    let m_for_wizard = m.clone();
    let cal_status = hint.clone();
    let calibration_wake = wake.clone();
    let cal_button = calibrate.clone();
    calibrate.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            let mut m = m.lock().unwrap();
            m.cancel_recenter();
            if m.sender.is_some() || !m.ensure_input(&calibration_wake) {
                return;
            }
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
        if i == 2 || i == 3 {
            more.append(&r);
        } else {
            settings.append(&r);
        }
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
    more.append(&direction);
    let spatial = gtk::CheckButton::with_label("Cockpit lean");
    spatial.set_tooltip_text(Some(
        "Lean left, right, up or forward. Recenter while sitting comfortably.",
    ));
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
    let rotation = gtk::CheckButton::with_label("Head roll");
    rotation.set_active(profiles.borrow().roll);
    let list = profiles.clone();
    let message = status.clone();
    rotation.connect_toggled(move |b| {
        let mut prefs = list.borrow_mut();
        prefs.roll = b.is_active();
        if writable {
            persist(&prefs, &message);
        }
    });
    let axes = crate::row();
    axes.append(&spatial);
    axes.append(&rotation);
    more.append(&axes);
    let spatial_status = text("", "muted");
    spatial_status.set_wrap(true);
    spatial_status.set_visible(false);
    more.append(&spatial_status);
    settings.append(&advanced);
    let options = gtk::Box::new(Vertical, 14);
    let changed = Rc::new(Cell::new(false));
    let (processing, lock_note) = processing::panel(changed.clone());
    options.append(&lock_note);
    options.append(&processing);
    let (support_panel, support_status) = support::panel();
    options.append(&support_panel);
    options.append(&device);
    let diagnostics = gtk::Expander::new(Some("Diagnostics"));
    diagnostics.set_child(Some(&copy_log));
    copy_log.set_halign(gtk::Align::Start);
    copy_log.set_margin_top(8);
    options.append(&diagnostics);
    pages.add_titled(&modes, Some("tracking"), "Tracking");
    pages.add_titled(&settings, Some("movement"), "Movement");
    pages.add_titled(&options, Some("settings"), "Settings");
    body.append(&pages);
    let adjustment = scroll.vadjustment();
    let drawing = area.clone();
    let save_action = save.clone();
    pages.connect_visible_child_name_notify(move |s| {
        let page = s.visible_child_name();
        preview.set_visible(page.as_deref() != Some("settings"));
        save_action.set_visible(page.as_deref() == Some("movement"));
        drawing.set_content_height(if page.as_deref() == Some("movement") {
            160
        } else {
            260
        });
        adjustment.set_value(0.);
    });
    save.set_visible(false);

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
        let mut m = m.lock().unwrap();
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
    let processing_controls = processing.clone();
    let reflow = Rc::new(move |width: f64| {
        let orientation = |cutoff| if width < cutoff { Vertical } else { Horizontal };
        top.set_orientation(orientation(610.));
        output_heading.set_orientation(orientation(545.));
        mode_controls.set_orientation(orientation(410.));
        processing.set_orientation(orientation(670.));
        header_tabs.set_visible(width >= 565.);
        compact.set_visible(width < 565.);
        brand.set_visible(width >= 300.);
        processing.set_homogeneous(width >= 670.);
        profile.set_width_request(if width < 490. { -1 } else { 275 });
        profile.set_hexpand(width < 830.);
        group.set_orientation(orientation(415.));
        actions.set_orientation(orientation(850.));
        tools.set_orientation(orientation(475.));
        primary.set_orientation(orientation(355.));
        direction.set_orientation(orientation(420.));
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
        let (last, extra) = {
            let m = m.lock().unwrap();
            (m.last, m.extra)
        };
        scene::draw(c, w, h, last, extra)
    });
    let m = motion.clone();
    center.connect_clicked(move |_| m.lock().unwrap().toggle_recenter());
    let m = motion.clone();
    let pause_input = pause.clone();
    stop_preview.connect_clicked(move |_| {
        pause_input.set_active(false);
        let mut m = m.lock().unwrap();
        if m.sender.is_none() {
            m.stop_tracking("preview-closed");
        }
    });
    let pause_input = pause.clone();
    let m = motion.clone();
    let parent = win.downgrade();
    tracking.connect_clicked(move |_| {
        let mut m = m.lock().unwrap();
        m.error = None;
        if m.sender.is_some() {
            m.stop_tracking("stop-button");
            drop(m);
            pause_input.set_active(false);
        } else {
            let from_preview = m.live.is_some();
            if !m.ensure_input(&wake) {
                return;
            }
            let mode = m.mode;
            let result = match mode {
                Mode::TrackIr | Mode::FlightGear => m.start_output(None),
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
                    if !from_preview {
                        m.stop_tracking("output-start-failed");
                    }
                    m.error = Some(error.to_string());
                }
            }
        }
    });
    let m = motion.clone();
    pause.connect_toggled(move |b| {
        let mut m = m.lock().unwrap();
        m.settings.paused = b.is_active();
        if b.is_active() {
            m.cancel_recenter();
        }
        debug_log::record(format_args!(
            "pause_changed paused={} mode={} output_active={}",
            b.is_active(),
            m.mode.log_name(),
            m.sender.is_some()
        ));
        b.set_label(if b.is_active() { "Resume" } else { "Pause" });
    });

    // GTK copies only the most recent result. Release the lock before GTK callbacks or drawing.
    let mut last_session = None;
    let mut last_camera = None;
    let mut previous = None;
    timer.set(Some(glib::timeout_add_local(
        Duration::from_millis(16),
        move || {
            let _keep_alive = &worker;
            let values = profiles.borrow();
            let profile = &values.items[values.selected];
            let paused = pause.is_active();
            let tab = pages.visible_child_name();
            let configuring = tab.as_deref() == Some("settings");
            let show_ir = ir_toggle.is_active() && !configuring;
            let mut m = motion.lock().unwrap();
            m.settings = engine::Settings {
                values: profile.values,
                invert: profile.invert,
                paused,
                spatial: values.spatial,
                roll: values.roll,
            };
            let live = m.live.is_some();
            let sending = m.sender.is_some();
            let (last, extra, mode) = (m.last, m.extra, m.mode);
            let (connected, was_connected) = (m.game_connected, m.was_connected);
            let error = m.error.clone();
            let label = m.label.clone();
            let has_depth=matches!(&m.live,Some(live::Live::Infrared(c)) if c.lean.depth_available());
            let support_message=match &m.live {
                Some(live::Live::Infrared(c))=>c.support.as_ref().map(|s|s.status),
                _=>None,
            };
            let fallback_active = matches!(&m.live, Some(live::Live::Infrared(c))
                if c.fallback.load(std::sync::atomic::Ordering::Relaxed));
            let recenter = m.recenter_status();
            let (using_saved, centering, frame) = match &mut m.live {
                Some(live::Live::Infrared(c)) => (
                    Some(c.using_saved),
                    c.centering(),
                    if show_ir { c.preview.take() } else { None },
                ),
                _ => (None, false, None),
            };
            drop(m);
            if previous != Some((last, extra)) {
                previous = Some((last, extra));
                area.queue_draw();
            }
            if last_session != Some((live, sending)) {
                last_session = Some((live, sending));
                processing_controls.set_sensitive(!live);
                support_panel.set_sensitive(!live);
                lock_note.set_visible(live);
                lock_note.set_text(if sending {
                    "Stop tracking to change processor, strategy or camera."
                } else {
                    "Stop the preview to change processor, strategy or camera."
                });
                if !sending && paused { pause.set_active(false); }
                pause.set_visible(sending);
                center.set_visible(live);
                stop_preview.set_visible(live && !sending);
                if sending {
                    tracking.remove_css_class("accent");
                    tracking.set_label("Stop tracking");
                } else {
                    tracking.add_css_class("accent");
                    tracking.set_label("Start tracking");
                }
            }
            if support_status.text()!=support_message.unwrap_or_default(){
                support_status.set_text(support_message.unwrap_or_default());
                support_status.set_visible(support_message.is_some());
            }
            fallback.set_visible(fallback_active);
            let camera = using_saved.is_some();
            let locked = sending || paused;
            if locked && menu.is_visible() {
                menu.popdown();
            }
            selector.set_sensitive(!locked);
            // The chosen mode is authoritative, even after focus changes.
            let active = match mode {
                Mode::TrackIr => &trackir,
                Mode::NativeTobii => &native,
                Mode::FlightGear=>&flight,
            };
            if !menu.is_visible() && !active.is_active() {
                active.set_active(true);
            }
            let help = if sending {
                "Stop tracking to change how Headway connects."
            } else if paused {
                "Resume tracking to change the connection."
            } else if mode==Mode::FlightGear {
                "Tobii only. Send directly to the FlightGear pilot view using the Headway add-on."
            } else if mode == Mode::TrackIr {
                "For games with TrackIR support. Set up the receiver once per game."
            } else {
                "For games with built-in Tobii support. Add the Steam launch option once."
            };
            if mode_hint.text() != help {
                mode_hint.set_text(help);
            }
            let message = if error.is_some() {
                "Tracking needs attention"
            } else if !live {
                "Tracker off"
            } else if !sending && label == "Tracking" {
                "Preview only"
            } else {
                &label
            };
            if state.text() != message {
                state.set_text(message);
                state.set_css_classes(&["title", if error.is_some() {
                    "error"
                } else if paused {
                    "muted"
                } else {
                    "strong"
                }]);
            }
            center.set_sensitive(live && !paused);
            let name = if recenter.pending() { "Cancel" } else { "Recenter" };
            if center.label().as_deref() != Some(name) {
                center.set_label(name);
            }
            pause.set_sensitive(live);
            spatial_status.set_visible(values.spatial || values.roll);
            if values.spatial || values.roll {
                let message = match extra {
                    Some((roll, [x, y, z])) => {
                        if values.spatial && !has_depth {
                            format!("X {x:.0}  Y {y:.0} mm · Depth off (no eye reference) · Roll {roll:.0}°")
                        }else {format!("Roll {roll:.0}° · X {x:.0}  Y {y:.0}  Z {z:.0} mm (est.)")}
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
            let show = camera && show_ir;
            if show {
                if let Some(frame) = frame {
                    ir.update(&frame);
                }
            } else {
                ir.clear();
            }
            let page = if show { "ir" } else { "head" };
            if view.visible_child_name().as_deref() != Some(page) {
                view.set_visible_child_name(page);
                ir_toggle.set_label(if show { "Show head" } else { "Show IR" });
            }
            // The chosen strategy determines which saved calibration applies.
            // Read the file only on a session change or a settings edit.
            if changed.replace(false) || last_camera != Some((live, camera)) {
                last_camera = Some((live, camera));
                saved.set_visible((!live || camera) && placement::Calibration::load().is_some());
                let enabled = using_saved.unwrap_or_else(|| placement::Calibration::enabled().is_some());
                saved.block_signal(&on_saved);
                saved.set_active(enabled);
                saved.unblock_signal(&on_saved);
                cal_status.set_text(if enabled {
                    "Saved calibration active."
                } else {
                    "Headway centers automatically. Calibrate only if you need custom movement ranges."
                });
            }
            cal_button.set_sensitive(!locked && (!live || camera));
            cal_lock.set_visible(camera && locked);
            if let Some(enabled) = using_saved {
                if enabled {
                    saved.set_visible(true);
                }
                if saved.is_active() != enabled {
                    saved.block_signal(&on_saved);
                    saved.set_active(enabled);
                    saved.unblock_signal(&on_saved);
                }
            }
            saved.set_sensitive(!sending);

            let guidance = if let Some(error) = error.as_deref() {
                error
            } else if let Some(message) = recenter.feedback() {
                message
            } else if configuring {
                "Processor and strategy changes save automatically. Each strategy has its own calibration."
            } else if paused {
                "Resume when you’re ready to track again."
            } else if centering {
                "Face forward and hold still. For an off-center tracker, select Recenter."
            } else if camera && label == "Looking for face" {
                "Face the tracker and keep both eyes in view."
            } else if sending && !connected {
                if was_connected {
                    "Game not responding. Return to the game to resume tracking."
                } else {
                    match mode {
                        Mode::FlightGear => "Local UDP output on port 5548. FlightGear does not confirm receipt.",
                        Mode::TrackIr => "Launch your game. For first use, open Tracking → Set up game.",
                        Mode::NativeTobii => "Launch your game with the Native Tobii Steam option.",
                    }
                }
            } else if sending && connected {
                "Headway is sending your movement to the game."
            } else if tab.as_deref() == Some("movement") {
                "Test changes in Cockpit. Custom profiles save automatically."
            } else if camera {
                "Local preview only. Start tracking to send movement to your game."
            } else if live {
                "Face forward, then select Recenter."
            } else {
                "Face forward and start tracking before launching your game."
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
