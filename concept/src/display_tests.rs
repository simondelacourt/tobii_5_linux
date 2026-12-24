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
    if win.title().as_deref() == Some("Headway") {
        let scroll = children(win.as_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::ScrolledWindow>().ok())
            .find(|s| s.vexpands())
            .unwrap();
        let adj = scroll.hadjustment();
        assert!(
            adj.upper() <= adj.page_size() + 1.,
            "Horizontal overflow {} > {}",
            adj.upper(),
            adj.page_size()
        );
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
    let motion = Shared::default();
    build_window(&app, motion.clone());
    settle();
    let win = window("Headway");
    assert!(gtk::IconTheme::for_display(&gtk::prelude::WidgetExt::display(&win)).has_icon(APP_ID));
    let pages = find::<gtk::StackSwitcher>(&win).stack().unwrap();
    let visit = |name: &str| {
        pages.set_visible_child_name(name);
        settle();
        check_width(&win);
    };
    assert_eq!(pages.visible_child_name().as_deref(), Some("tracking"));
    visit("settings");
    // Inject only a picker entry. Never request portal access in the layout test.
    let camera = find::<gtk::ComboBoxText>(&win);
    assert_eq!(camera.active_id().as_deref(), Some("off"));
    let key = "test-node\tOBSBOT Meet 2";
    camera.append(Some(key), "OBSBOT Meet 2");
    assert!(camera.set_active_id(Some(key)));
    settle();
    check_width(&win);
    let (reopened, _) = support::panel();
    let saved = find::<gtk::ComboBoxText>(&reopened);
    assert_eq!(saved.active_id().as_deref(), Some(key));
    assert!(camera.set_active_id(Some("off")));
    let options = win.clone();
    let dual = children(options.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|b| b.label().is_some_and(|s| s.starts_with("Dual crop")))
        .unwrap();
    let integrated = |win: &gtk::Window| {
        children(win.as_ref())
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .find(|l| l.text().starts_with("Integrated GPU"))
            .map(|l| {
                l.ancestor(gtk::CheckButton::static_type())
                    .and_downcast::<gtk::CheckButton>()
                    .unwrap()
            })
    };
    let check_gpu = std::env::var_os("HEADWAY_TEST_INTEGRATED").is_some();
    if check_gpu {
        for _ in 0..15 {
            if integrated(&options).is_some() {
                break;
            }
            settle();
        }
        integrated(&options)
            .expect("integrated GPU")
            .set_active(true);
    }
    dual.set_active(true);

    settle();
    assert_eq!(
        processing::Settings::load().strategy,
        processing::Strategy::Dual
    );
    visit("movement");
    visit("settings");
    if check_gpu {
        for _ in 0..15 {
            if integrated(&options).is_some() {
                break;
            }
            settle();
        }
        assert!(integrated(&options).unwrap().is_active());
    }
    let buttons: Vec<_> = children(options.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .collect();
    buttons
        .iter()
        .find(|b| b.label().as_deref() == Some("CPU"))
        .unwrap()
        .set_active(true);
    assert!(
        buttons
            .iter()
            .any(|b| b.is_active() && b.label().is_some_and(|s| s.starts_with("Dual crop")))
    );
    buttons
        .iter()
        .find(|b| b.label().as_deref() == Some("Face mesh"))
        .unwrap()
        .set_active(true);

    settle();
    visit("tracking");
    press(&win, "Set up game…");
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
    visit("movement");
    let advanced = find::<gtk::Expander>(&pages.child_by_name("movement").unwrap());
    assert!(!advanced.is_expanded());
    advanced.set_expanded(true);
    settle();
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
    assert_eq!((scales[4].value(), scales[2].value()), (50., 45.));
    // Check legacy exact packet values with both response controls disabled.
    scales[2].set_value(0.);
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
    assert_eq!((scales[4].value(), scales[2].value()), (0., 0.));
    if let Ok(port) = std::env::var("HEAD_MOTION_INPUT_PORT") {
        visit("tracking");
        check_live_output(&win, port.parse().unwrap());
    }
    if std::env::var_os("CHECK_RESIZE").is_some() {
        for width in [720, 480, 360, 600, 860] {
            win.set_default_size(width, 510);
            settle();
            println!("Resize {width} -> {}x{}", win.width(), win.height());
            assert!(win.width() <= width + 2);
            for page in ["settings", "movement", "tracking"] {
                visit(page);
            }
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
    motion.lock().unwrap().live = Some(Live::Infrared(Box::new(Capture::simulated(None))));
    settle();
    let toggle = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::CheckButton>().ok())
        .find(|t| t.label().as_deref() == Some("Use saved calibration"))
        .unwrap();
    visit("settings");
    assert!(toggle.is_visible() && !toggle.is_active());
    visit("tracking");
    check_width(&win);
    // A missing face must not disable the request or make the button flicker.
    let recenter = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("Recenter"))
        .unwrap();
    assert!(recenter.is_sensitive());
    press(&win, "Recenter");
    assert!(motion.lock().unwrap().recenter_status().pending());
    assert_eq!(recenter.label().as_deref(), Some("Cancel"));
    press(&win, "Cancel");
    assert!(!motion.lock().unwrap().recenter_status().pending());
    assert_eq!(recenter.label().as_deref(), Some("Recenter"));
    let ir = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ToggleButton>().ok())
        .find(|b| b.label().as_deref() == Some("Show IR"))
        .unwrap();
    ir.set_active(true);
    for _ in 0..12 {
        if let Some(Live::Infrared(c)) = &mut motion.lock().unwrap().live {
            c.preview = Some(crate::capture::Preview {
                image: head_camera::Image {
                    width: 280,
                    height: 280,
                    stride: 280,
                    pixels: vec![120; 280 * 280],
                },
                chip: Some(head_camera::Eyes {
                    raw: [Some([-30., 0., 600.]), Some([30., 0., 600.])],
                    ..Default::default()
                }),
                eyelids: Some([[-20., 10.], [20., 10.]]),
                display_reset: false,
            });
        }
        settle();
    }
    check_width(&win);
    let compare = children(win.as_ref())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|w| w.label().as_deref() == Some("Compare 10 s"))
        .unwrap();
    assert!(compare.is_sensitive());
    press(&win, "Compare 10 s");
    assert!(!compare.is_sensitive());
    press(&win, "Realign");
    ir.set_active(false);
    settle();
    visit("settings");
    for enabled in [true, false, true] {
        toggle.set_active(enabled);
        settle();
        assert_eq!(Calibration::enabled(), enabled.then_some(saved));
        assert_eq!(Calibration::load(), Some(saved));
        let m = motion.lock().unwrap();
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
    let motion = Shared::default();
    let set =
        |p| motion.lock().unwrap().live = Some(Live::Infrared(Box::new(Capture::simulated(p))));
    set(None);
    assert!(Calibration::load().is_none());
    let marks = [0.30, 0.56];
    if let Some(Live::Infrared(camera)) = &mut motion.lock().unwrap().live {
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
        if let Some(Live::Infrared(camera)) = &mut motion.lock().unwrap().live {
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
    press(win, "Cockpit");
    let cab = window("Cockpit");
    assert!(cab.is_modal());
    if gtk::prelude::WidgetExt::display(&cab)
        .type_()
        .name()
        .contains("Wayland")
    {
        assert!(cab.is_fullscreen());
    }
    check_width(&cab);
    press(&cab, "Start preview");
    press(&cab, "View ×1");
    send(20., -10.);
    settle();
    let has = |needle: &str| {
        children(cab.as_ref()).iter().any(|w| {
            w.downcast_ref::<gtk::Label>()
                .is_some_and(|l| l.text().contains(needle))
        })
    };
    assert!(has("View ×2"));
    assert!(has("Yaw +22.6") && has("Pitch -6.4"));
    let picture = find::<gtk::Picture>(&cab);
    let texture = picture.paintable().unwrap();
    let size = (texture.intrinsic_width(), texture.intrinsic_height());
    assert!(size.0 > 0 && size.0 <= 1600 && size.1 > 0 && size.1 <= 900);
    println!("Cockpit texture {size:?}");
    assert_eq!(latest(), None);
    press(&cab, "Exit · Esc");
    assert!(!cab.is_visible());
    assert_eq!(latest(), None);
    press(win, "Stop preview");
    assert!(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
    press(win, "Start tracking");
    latest();
    // No GTK main-loop iterations here. The worker must still deliver new input.
    send(12., -5.);
    std::thread::sleep(Duration::from_millis(110));
    let during_stall = latest().expect("game output stopped while GTK was blocked");
    assert!(during_stall.0 < 0. && during_stall.1 > 0.);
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
    assert!(status("Launch your game. For first use"));
    send(20., -10.);
    settle();
    assert!(status("Game connected"));
    assert!(!status("Launch your game. For first use"));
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
    let spatial = toggle("Cockpit lean");
    assert!(!toggle("Head roll").is_active());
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
    assert!(!status("Launch your game. For first use"));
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
    press(win, "Stop tracking");
    assert!(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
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
        let flight = toggle("FlightGear");
        flight.set_active(true);
        settle();
        assert!(game_output::Mode::load() == Mode::FlightGear);
        assert_eq!(selector.label().as_deref(), Some("FlightGear"));
        selector.popup();
        settle();
        toggle("TrackIR").set_active(true);
        settle();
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
        // Restarting the input clears the external feed's recenter offset.
        press(win, "Start tracking");
        send(20., -10.);
        settle();
        let checked = latest_native();
        assert!(
            (checked.yaw - yaw).abs() < 0.001,
            "native yaw {}, expected {yaw}",
            checked.yaw
        );
        assert!((checked.pitch + pitch).abs() < 0.001);
        pitch_toggle.set_active(false);
        send(20., -10.);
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
        send(20., -10.);
        settle();
        assert!(latest_native().yaw < -20.);
        assert_eq!(latest(), None);
        assert!(native.is_active() && !trackir.is_active());
        assert!(!selector.is_sensitive());
        press(win, "Stop tracking");
        assert!(selector.is_sensitive());
        assert!(status("Tracker off"));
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
        assert!(log.contains("mode_changed source=radio from=trackir to=flightgear"));
        assert!(log.contains("mode_changed source=radio from=flightgear to=trackir"));
        assert_eq!(log.matches("mode_changed ").count(), 4);
        assert!(log.contains("pause_changed paused=true mode=native-tobii output_active=true"));
        assert!(log.contains("pause_changed paused=false mode=native-tobii output_active=true"));
        assert!(log.contains("output_stopped mode=native-tobii reason=stop-button"));
        assert!(log.contains("tobii_discovery event=ClientAccepted"));
        assert!(log.contains("tobii_discovery event=ClientClosedOnStop"));
    }
    assert!(status("Tracker off"));
    assert!(children(win.as_ref()).iter().any(|w| {
        w.downcast_ref::<gtk::Button>()
            .is_some_and(|b| b.label().as_deref() == Some("Start tracking") && b.is_sensitive())
    }));
}
