use super::*;
use std::time::{Duration, Instant};

fn settle() {
    let ctx = glib::MainContext::default();
    let end = Instant::now() + Duration::from_millis(210);
    while Instant::now() < end {
        while ctx.iteration(false) {}
        std::thread::sleep(Duration::from_millis(4));
    }
}

fn children(w: &gtk::Widget) -> Vec<gtk::Widget> {
    let mut list = vec![w.clone()];
    let mut child = w.first_child();
    while let Some(c) = child {
        list.extend(children(&c));
        child = c.next_sibling();
    }
    list
}
fn find<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>) -> T {
    children(root.as_ref())
        .into_iter()
        .find_map(|w| w.downcast::<T>().ok())
        .expect("missing widget")
}
fn press(root: &impl IsA<gtk::Widget>, label: &str) {
    let w = children(root.as_ref())
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk::Label>()
                .ok()
                .filter(|l| l.text() == label)
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    w.ancestor(gtk::Button::static_type())
        .and_downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked();
    settle();
}
fn window(title: &str) -> gtk::Window {
    gtk::Window::list_toplevels()
        .into_iter()
        .find_map(|w| {
            w.downcast::<gtk::Window>()
                .ok()
                .filter(|w| w.is_visible() && w.title().as_deref() == Some(title))
        })
        .unwrap_or_else(|| panic!("missing {title}"))
}
fn check_width(win: &gtk::Window) {
    for w in children(win.as_ref()) {
        if !w.is_mapped() {
            continue;
        }
        if let Some(label) = w.downcast_ref::<gtk::Label>()
            && label.has_css_class("profile-name")
        {
            let layout = label.layout();
            let (width, height) = layout.pixel_size();
            assert!(!layout.is_ellipsized());
            assert!(
                width <= label.width() + 1 && height <= label.height() + 1,
                "Profile {width}x{height} clipped in {}x{}",
                label.width(),
                label.height()
            );
        }
        if w.is::<gtk::Label>() || w.is::<gtk::Scale>() || w.is::<gtk::Button>() {
            let b = w.compute_bounds(win).unwrap();
            assert!(
                b.x() >= -1. && b.x() + b.width() <= win.width() as f32 + 1.,
                "{:?} bounds {b:?} window {}",
                w.type_(),
                win.width()
            );
        }
    }
    if let Some(scroll) = win.child().and_downcast::<gtk::ScrolledWindow>() {
        let adj = scroll.hadjustment();
        assert!(
            adj.upper() <= adj.page_size() + 1.,
            "Horizontal overflow {} > {}",
            adj.upper(),
            adj.page_size()
        );
        let v = scroll.vadjustment();
        settle();
        v.set_value(v.upper() - v.page_size());
        settle();
        let bottom = children(win.as_ref())
            .into_iter()
            .find_map(|w| {
                w.downcast::<gtk::Label>()
                    .ok()
                    .filter(|l| l.text() == "Calibrate")
            })
            .unwrap();
        let b = bottom.compute_bounds(win).unwrap();
        assert!(
            b.y() >= 0. && b.y() + b.height() <= win.height() as f32,
            "calibration unreachable: {b:?}"
        );
        v.set_value(0.);
    }
}

#[test]
#[ignore = "runs in an isolated graphical session with a temporary XDG_CONFIG_HOME"]
fn layout_and_profiles() {
    let config = std::env::var("XDG_CONFIG_HOME").unwrap();
    assert!(std::path::Path::new(&config).starts_with(std::env::temp_dir()));
    assert!(!Profiles::path().exists());
    gtk::init().unwrap();
    gtk::gio::resources_register_include!("headway.gresource").unwrap();
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(None::<&gtk::gio::Cancellable>).unwrap();
    let motion = Rc::new(RefCell::new(Motion::default()));
    build_window(&app, motion.clone());
    settle();
    let win = window("Headway");
    assert!(gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&win)).has_icon(APP_ID));
    press(&win, "Games");
    let games = window("Game setup");
    let selector: gtk::DropDown = find(&games);
    for (i, id) in [
        "Euro Truck Simulator 2",
        "American Truck Simulator",
        "Paste a Steam store link",
    ]
    .into_iter()
    .enumerate()
    {
        selector.set_selected(i as u32);
        settle();
        assert!(children(games.as_ref()).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text().contains(id))
        }));
        check_width(&games);
    }
    let entry: gtk::Entry = find(&games);
    entry.set_text("https://store.steampowered.com/app/270880/American_Truck_Simulator/");
    settle();
    assert!(children(games.as_ref()).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text().contains("American Truck Simulator"))
    }));
    check_width(&games);
    games.close();
    settle();
    let surface = win.surface().unwrap();
    let mon = surface
        .display()
        .monitor_at_surface(&surface)
        .unwrap()
        .geometry();
    println!(
        "Logical {}x{}, window {}x{}",
        mon.width(),
        mon.height(),
        win.width(),
        win.height()
    );
    assert!(win.width() <= mon.width() && win.height() <= mon.height());
    check_width(&win);
    press(&win, "Save as…");
    let dialog = window("Save profile as");
    let entry: gtk::Entry = find(&dialog);
    entry.set_text("Microsoft Flight Simulator 2024 – Cockpit view");
    press(&dialog, "Save");
    let slider: gtk::Scale = find(&win);
    slider.set_value(76.);
    let scales: Vec<_> = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Scale>().ok())
        .collect();
    assert_eq!(scales.len(), 5);
    assert_eq!((scales[3].value(), scales[4].value()), (50., 45.));
    // Check legacy exact packet values with both response controls disabled.
    scales[3].set_value(0.);
    scales[4].set_value(0.);
    settle();
    settle();
    let saved = Profiles::load(&Profiles::path()).unwrap();
    assert_eq!(saved.items[saved.selected].values[0], 76.);
    let menu: gtk::DropDown = find(&win);
    check_width(&win);
    menu.set_selected(1);
    assert_eq!(slider.value(), 40.);
    menu.set_selected(3);
    assert_eq!(slider.value(), 76.);
    assert_eq!((scales[3].value(), scales[4].value()), (0., 0.));
    if let Ok(port) = std::env::var("HEAD_MOTION_INPUT_PORT") {
        check_live_output(&win, port.parse().unwrap());
    }
    if std::env::var_os("CHECK_RESIZE").is_some() {
        for width in [720, 480, 360, 600, 860] {
            win.set_default_size(width, 510);
            settle();
            println!("Resize {width} -> {}x{}", win.width(), win.height());
            assert!(win.width() <= width + 2);
            check_width(&win);
        }
    }
    check_placement(win.downcast_ref().unwrap());
    use crate::{capture::Capture, live::Live, placement::Calibration};
    let saved = Calibration::load().unwrap();
    assert_eq!(Calibration::enabled(), Some(saved));
    // Simulate upgrading an existing calibration that predates the opt-in flag.
    let path = Profiles::path().with_file_name("placement-mesh.ini");
    let file = std::fs::read_to_string(&path).unwrap();
    std::fs::write(path, file.replace("use-saved=true", "")).unwrap();
    assert_eq!(Calibration::enabled(), None);
    motion.borrow_mut().live = Some(Live::Infrared(Box::new(Capture::simulated(None))));
    settle();
    let toggle = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|t| t.label().as_deref() == Some("Use saved calibration"))
        .unwrap();
    assert!(toggle.is_visible() && !toggle.is_active());
    check_width(&win);
    for enabled in [true, false, true] {
        toggle.set_active(enabled);
        settle();
        assert_eq!(Calibration::enabled(), enabled.then_some(saved));
        assert_eq!(Calibration::load(), Some(saved));
        let m = motion.borrow();
        let Some(Live::Infrared(camera)) = &m.live else {
            panic!()
        };
        assert_eq!(camera.using_saved, enabled);
        assert_eq!(camera.centering(), !enabled);
    }
    win.close();
}

fn check_placement(parent: &gtk::ApplicationWindow) {
    use crate::{capture::Capture, live::Live, placement::Calibration};
    let motion = Rc::new(RefCell::new(Motion::default()));
    let set = |p| motion.borrow_mut().live = Some(Live::Infrared(Box::new(Capture::simulated(p))));
    set(None);
    assert!(Calibration::load().is_none());
    let marks = [0.30, 0.56];
    if let Some(Live::Infrared(camera)) = &mut motion.borrow_mut().live {
        camera.calibration.marks = marks;
    }
    placement::wizard(parent, motion.clone(), gtk::Label::new(None));
    settle();
    let first = window("Calibrate Tobii");
    assert!(Calibration::load_marks().is_none());
    press(&first, "Continue");
    press(&first, "Cancel");
    assert_eq!(Calibration::load_marks(), Some(marks));
    assert!(Calibration::load().is_none());
    // A fresh camera starts with default marks. Reopen using disk state.
    set(None);
    placement::wizard(parent, motion.clone(), gtk::Label::new(None));
    settle();
    let win = window("Calibrate Tobii");
    if gtk::prelude::WidgetExt::display(&win)
        .type_()
        .name()
        .contains("Wayland")
    {
        assert!(win.is_fullscreen());
    }
    assert!(children(win.as_ref()).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text().contains("7% of screen width left"))
    }));
    let area = find::<gtk::DrawingArea>(&win);
    assert_eq!((area.width(), area.height()), (win.width(), win.height()));
    press(&win, "Continue");
    std::thread::sleep(Duration::from_millis(500));
    press(&win, "Capture");
    assert!(children(win.as_ref()).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text().contains("Keep your face"))
    }));
    let capture = |point| {
        std::thread::sleep(Duration::from_millis(500));
        set(Some(point));
        press(&win, "Capture");
    };
    let has_title = |s: &str| {
        children(win.as_ref()).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text() == s)
        })
    };
    capture([0., 0.]);
    capture([-0.25, 0.]);
    press(&win, "Back");
    assert!(has_title("Retake · Turn left"));
    capture([-0.3, 0.]);
    assert!(has_title("3 / 5 · Turn right"));
    capture([0.2, 0.]);
    set(None);
    settle();
    assert!(has_title(
        "Face lost. Lower your chin slightly until tracking returns."
    ));
    capture([0., 0.045]);
    assert!(has_title("5 / 5 · Look down"));
    capture([0., -0.04]);
    assert!(has_title("All five points captured"));
    assert!(has_title("Save calibration"));
    assert!(Calibration::load().is_none());
    find::<gtk::DropDown>(&win).set_selected(4);
    press(&win, "Retake");
    assert!(has_title("Retake · Look down"));
    capture([0., -0.11]);
    assert!(has_title("All five points captured"));
    assert!(Calibration::load().is_none());
    press(&win, "Save calibration");
    let saved = Calibration::load().unwrap();
    assert_eq!(saved.marks, marks);
    assert!((saved.map([-0.3, 0.])[0] + 1.).abs() < 1e-10);
    assert!((saved.map([0., -0.11])[1] + 1.).abs() < 1e-10);
    let [yaw, pitch] = Calibration::load().unwrap().map([0.2, 0.]);
    assert!((yaw - 1.).abs() < 1e-10 && pitch.abs() < 1e-10);
    assert!(!win.is_visible());
    placement::wizard(parent, motion.clone(), gtk::Label::new(None));
    settle();
    let again = window("Calibrate Tobii");
    press(&again, "Continue");
    press(&again, "Cancel");
    assert_eq!(Calibration::load(), Some(saved));
    placement::wizard(parent, motion.clone(), gtk::Label::new(None));
    settle();
    let partial = window("Calibrate Tobii");
    press(&partial, "Continue");
    let center = [0.03, 0.02];
    for point in [
        center,
        [-0.2, 0.075],
        [0.3, 0.075],
        [0.03, 0.065],
        [0.03, -0.02],
    ] {
        std::thread::sleep(Duration::from_millis(500));
        set(Some(point));
        if let Some(Live::Infrared(camera)) = &mut motion.borrow_mut().live {
            camera.calibration = saved;
        }
        press(&partial, "Capture");
    }
    press(&partial, "Save calibration");
    assert!(!partial.is_visible());
    let updated = Calibration::load().unwrap();
    assert!((updated.center[0] - center[0]).abs() < 1e-10);
    assert!((updated.center[1] - center[1]).abs() < 1e-10);
    assert!(updated.map([-0.2, 0.075])[1].abs() < 1e-10);
    assert!(updated.map([-0.2, 0.075])[0] < -0.9);
    assert!(updated.map([0.3, 0.075])[0] > 0.9);
    assert!(updated.map([0.03, 0.065])[1] > 0.4);
    assert!(updated.map([0.03, -0.02])[1] < -0.4);
}

// An explicit external port keeps this test independent of USB hardware.
fn check_live_output(win: &gtk::Window, port: u16) {
    use head_motion::wire::{PORT, Sample};
    use std::net::{Ipv4Addr, UdpSocket};
    let rx = UdpSocket::bind((Ipv4Addr::LOCALHOST, PORT)).unwrap();
    rx.set_nonblocking(true).unwrap();
    let tx = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let send = |yaw: f64, pitch: f64| {
        let mut data = [0; 48];
        data[24..32].copy_from_slice(&yaw.to_le_bytes());
        data[32..40].copy_from_slice(&pitch.to_le_bytes());
        tx.send_to(&data, (Ipv4Addr::LOCALHOST, port)).unwrap();
    };
    let acknowledge = std::cell::Cell::new(false);
    let latest = || {
        let mut buf = [0; 21];
        let mut last = None;
        while let Ok((n, peer)) = rx.recv_from(&mut buf) {
            if acknowledge.get() {
                rx.send_to(head_motion::wire::ACK, peer).unwrap();
            }
            let t = u64::from_le_bytes(buf[4..12].try_into().unwrap());
            let s = Sample::decode(&buf[..n], t).unwrap();
            last = Some((s.yaw, s.pitch));
        }
        last
    };
    press(win, "Use tracker");
    send(20., -10.);
    settle();
    assert_eq!(latest(), None);
    press(win, "Start output");
    latest();
    acknowledge.set(true);
    send(20., -10.);
    settle();
    let (yaw, pitch) = latest().unwrap();
    let status = |label: &str| {
        children(win.as_ref()).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text().contains(label))
        })
    };
    assert!(status("Waiting for game"));
    assert!(status("Open Games"));
    send(20., -10.);
    settle();
    assert!(status("Game connected"));
    assert!(!status("Open Games"));
    // The active saved profile is 76%, 50%, 6%.
    assert!((yaw + 22.648).abs() < 0.001 && (pitch - 6.4).abs() < 0.001);
    send(20., -10.);
    let toggle = |label: &str| {
        children(win.as_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
            .find(|t| t.label().as_deref() == Some(label))
            .unwrap()
    };
    let spatial = toggle("Head position and roll");
    assert!(!spatial.is_active());
    spatial.set_active(true);
    send(20., -10.);
    settle();
    assert!(status("Use the Tobii camera"));
    assert_eq!(latest(), Some((yaw, pitch)));
    spatial.set_active(false);
    let pitch_toggle = toggle("Invert pitch");
    let yaw_toggle = toggle("Invert yaw");
    assert!(pitch_toggle.is_active() && yaw_toggle.is_active());
    yaw_toggle.set_active(false);
    send(20., -10.);
    settle();
    assert_eq!(latest(), Some((-yaw, pitch)));
    pitch_toggle.set_active(false);
    send(20., -10.);
    settle();
    let reversed = latest().unwrap();
    assert_eq!(reversed, (-yaw, -pitch));
    pitch_toggle.set_active(true);
    yaw_toggle.set_active(true);
    acknowledge.set(false);
    for _ in 0..5 {
        send(20., -10.);
        settle();
        latest();
    }
    assert!(status("No game response"));
    assert!(!status("Open Games"));
    acknowledge.set(true);
    send(20., -10.);
    settle();
    latest();
    send(20., -10.);
    settle();
    assert!(status("Game connected"));
    press(win, "Recenter");
    send(20., -10.);
    settle();
    assert_eq!(latest(), Some((0., 0.)));
    send(40., -10.);
    settle();
    assert!(latest().unwrap().0 < -20.);
    settle();
    assert_eq!(latest(), Some((0., 0.)));
    press(win, "Pause");
    assert!(status("Paused · TrackIR"));
    send(40., -10.);
    settle();
    assert_eq!(latest(), None);
    press(win, "Resume");
    send(40., -10.);
    settle();
    assert!(latest().unwrap().0 < -20.);
    press(win, "Stop output");
    assert_eq!(latest(), Some((0., 0.)));
    send(40., -10.);
    settle();
    assert_eq!(latest(), None);
    if std::env::var_os("CHECK_NATIVE_OUTPUT").is_some() {
        use std::{
            io::{Read, Write},
            net::TcpStream,
        };
        let selector: gtk::MenuButton = find(win);
        assert!(selector.is_sensitive());
        selector.popup();
        settle();
        let native = toggle("Native Tobii (experimental)");
        let trackir = toggle("TrackIR");
        assert!(trackir.is_active());
        native.set_active(true);
        assert!(native.is_active() && !trackir.is_active());
        assert!(game_output::Mode::load() == Mode::NativeTobii);
        let native_rx =
            UdpSocket::bind((Ipv4Addr::LOCALHOST, head_motion::wire::NATIVE_PORT)).unwrap();
        native_rx.set_nonblocking(true).unwrap();
        let latest_native = || {
            let mut last = None;
            let mut data = [0; head_motion::wire::SIZE];
            while let Ok((n, _)) = native_rx.recv_from(&mut data) {
                let stamp = u64::from_le_bytes(data[4..12].try_into().unwrap());
                last = Sample::decode(&data[..n], stamp);
            }
            last.unwrap()
        };
        send(40., -20.);
        press(win, "Start output");
        send(40., -20.);
        settle();
        let checked = latest_native();
        assert!((checked.yaw - yaw).abs() < 0.001);
        assert!((checked.pitch + pitch).abs() < 0.001);
        pitch_toggle.set_active(false);
        send(40., -20.);
        settle();
        let unchecked = latest_native();
        assert_eq!(unchecked.yaw, checked.yaw);
        assert_eq!(unchecked.pitch, -checked.pitch);
        pitch_toggle.set_active(true);
        assert_eq!(latest(), None);
        let mut discovery = TcpStream::connect((Ipv4Addr::LOCALHOST, 4455)).unwrap();
        discovery
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        for word in [0x51u32, 1, 1, 0x03e8, 0, 0] {
            discovery.write_all(&word.to_be_bytes()).unwrap();
        }
        let mut header = [0; 24];
        discovery.read_exact(&mut header).unwrap();
        assert_eq!(&header[..4], &0x52u32.to_be_bytes());
        assert!(!selector.is_sensitive());
        press(win, "Pause");
        assert!(status("Paused · Native Tobii"));
        assert!(!selector.is_sensitive());
        // Even a stray toggle while paused cannot change the active or saved mode.
        trackir.set_active(true);
        settle();
        assert!(native.is_active() && !trackir.is_active());
        assert!(game_output::Mode::load() == Mode::NativeTobii);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, 4455)).is_ok());
        press(win, "Resume");
        send(40., -20.);
        settle();
        assert!(latest_native().yaw < -20.);
        assert_eq!(latest(), None);
        assert!(native.is_active() && !trackir.is_active());
        assert!(!selector.is_sensitive());
        press(win, "Stop output");
        assert!(selector.is_sensitive());
        press(win, "Pause");
        assert!(!selector.is_sensitive());
        assert!(status("Paused · Native Tobii"));
        // Simulate focus leaving and returning with no active sender.
        let other = gtk::Window::builder().transient_for(win).build();
        other.present();
        settle();
        other.close();
        win.present();
        trackir.set_active(true);
        settle();
        assert!(native.is_active() && !trackir.is_active());
        assert!(game_output::Mode::load() == Mode::NativeTobii);
        assert_eq!(selector.label().as_deref(), Some("Native Tobii"));
        press(win, "Resume");
        assert!(selector.is_sensitive());
        trackir.set_active(true);
        settle();
        assert!(native.is_active() && !trackir.is_active());
        selector.popup();
        settle();
        trackir.set_active(true);
        settle();
        assert!(trackir.is_active() && !native.is_active());
        assert!(game_output::Mode::load() == Mode::TrackIr);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, 4455)).is_err());
        latest();
        send(40., -10.);
        settle();
        assert_eq!(latest(), None);
    }
    let log = debug_log::read().unwrap();
    assert!(log.contains("session_started"));
    assert!(log.contains("output_started mode=trackir"));
    assert!(log.contains("game_ack mode=trackir state=received"));
    assert!(log.contains("game_ack mode=trackir state=expired"));
    assert!(log.contains("output_stopped mode=trackir reason=stop-button"));
    if std::env::var_os("CHECK_NATIVE_OUTPUT").is_some() {
        assert!(log.contains("mode_changed source=radio from=trackir to=native-tobii"));
        assert!(log.contains(
            "mode_changed source=radio from=native-tobii to=trackir output_active=false"
        ));
        assert_eq!(log.matches("mode_changed ").count(), 2);
        assert!(log.contains("pause_changed paused=true mode=native-tobii output_active=true"));
        assert!(log.contains("pause_changed paused=false mode=native-tobii output_active=true"));
        assert!(log.contains("output_stopped mode=native-tobii reason=stop-button"));
        assert!(log.contains("tobii_discovery event=ClientAccepted"));
        assert!(log.contains("tobii_discovery event=ClientClosedOnStop"));
    }
    press(win, "Stop tracker");
    assert!(children(win.as_ref()).iter().any(|w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|b| b.label().as_deref() == Some("Start output") && !b.is_sensitive())
    }));
}
