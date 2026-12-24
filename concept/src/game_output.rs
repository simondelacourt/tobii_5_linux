use gtk::{gdk, glib, prelude::*};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    TrackIr,
    NativeTobii,
    FlightGear,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::TrackIr => "TrackIR",
            Self::NativeTobii => "Native Tobii",
            Self::FlightGear => "FlightGear",
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            Self::TrackIr => "trackir",
            Self::NativeTobii => "native-tobii",
            Self::FlightGear => "flightgear",
        }
    }

    fn path() -> PathBuf {
        glib::user_config_dir().join("head-tracking-concept/game-output")
    }

    pub fn load() -> Self {
        match fs::read_to_string(Self::path()).as_deref() {
            Ok("native-tobii\n") => Self::NativeTobii,
            Ok("flightgear\n") => Self::FlightGear,
            _ => Self::TrackIr,
        }
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(
            path,
            match self {
                Self::TrackIr => "trackir\n",
                Self::NativeTobii => "native-tobii\n",
                Self::FlightGear => "flightgear\n",
            },
        )
    }
}

const HELPER: &str = "headway-provider.exe";

fn bundled_helper() -> PathBuf {
    if Path::new("/.flatpak-info").exists() {
        Path::new("/app/lib/headway").join(HELPER)
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../bridge/target/x86_64-pc-windows-msvc/release")
            .join(HELPER)
    }
}

pub fn install_helper() -> io::Result<PathBuf> {
    let dir = glib::user_data_dir().join("headway");
    let helper = dir.join(HELPER);
    let bytes = fs::read(bundled_helper()).map_err(|e| {
        io::Error::other(format!(
            "The bundled Native Tobii helper is unavailable. {e}"
        ))
    })?;
    if fs::read(&helper).is_ok_and(|installed| installed == bytes) {
        return Ok(helper);
    }
    fs::create_dir_all(&dir)?;
    // Replace the directory entry atomically so a running Proton session can
    // finish using its existing copy.
    let temporary = dir.join(glib::uuid_string_random().as_str());
    let result = fs::write(&temporary, bytes).and_then(|_| fs::rename(&temporary, &helper));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result.map(|_| helper)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn steam_option(helper: &Path) -> io::Result<String> {
    let path = helper
        .to_str()
        .filter(|path| !path.contains(['\n', '\r', '%']))
        .ok_or_else(|| {
            io::Error::other("The helper path is incompatible with Steam launch options.")
        })?;
    // Steam evaluates the assignment through a shell. Proton then shlex-splits
    // the variable itself, so the path needs to survive both parsers.
    Ok(format!(
        "PROTON_REMOTE_DEBUG_CMD={} %command%",
        shell_quote(&shell_quote(path))
    ))
}

pub fn screen_size(win: &gtk::ApplicationWindow) -> io::Result<[u32; 2]> {
    let monitor = win
        .surface()
        .and_then(|surface| surface.display().monitor_at_surface(&surface))
        .ok_or_else(|| io::Error::other("Move Headway onto the display used by the game."))?;
    let geometry = monitor.geometry();
    // GDK's rectangles are logical coordinates. Proton's tracking window
    // reports display dimensions in pixels.
    let scale = monitor.scale_factor();
    Ok([
        (geometry.width() * scale) as u32,
        (geometry.height() * scale) as u32,
    ])
}

pub fn native_setup(parent: &gtk::ApplicationWindow) {
    let dialog = gtk::Window::builder()
        .title("Set up Native Tobii")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(430)
        .build();
    dialog.set_titlebar(Some(&gtk::HeaderBar::new()));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("body");
    for message in [
        "1. Copy the launch option below.",
        "2. In Steam, open Properties → General → Launch Options for your game and paste the option. Keep existing options and add the assignment before %command%.",
        "3. Move Headway to the game display. Select Start tracking, then launch the game.",
    ] {
        let label = crate::text(message, "muted");
        label.set_wrap(true);
        label.set_max_width_chars(47);
        body.append(&label);
    }
    let copy = gtk::Button::with_label("Copy Steam launch option");
    copy.add_css_class("accent");
    body.append(&copy);
    let status = crate::text("", "muted");
    status.set_wrap(true);
    status.set_max_width_chars(47);
    body.append(&status);
    copy.connect_clicked(move |button| {
        match install_helper().and_then(|helper| steam_option(&helper)) {
            Ok(option) => {
                let display: gdk::Display = button.display();
                display.clipboard().set_text(&option);
                status.set_text("Copied. Paste the option into Steam.");
            }
            Err(error) => status.set_text(&error.to_string()),
        }
    });
    dialog.set_child(Some(&body));
    dialog.present();
}

fn export_flightgear(base: &Path) -> io::Result<()> {
    let dir = base.join("Headway");
    // Never overwrite an existing add-on.
    fs::create_dir(&dir)?;
    fs::create_dir_all(dir.join("FGData/Protocol"))?;
    for (name, data) in [
        (
            "addon-metadata.xml",
            include_str!("../../flightgear/Headway/addon-metadata.xml"),
        ),
        (
            "addon-main.nas",
            include_str!("../../flightgear/Headway/addon-main.nas"),
        ),
        (
            "FGData/Protocol/headway.xml",
            include_str!("../../flightgear/Headway/FGData/Protocol/headway.xml"),
        ),
    ] {
        fs::write(dir.join(name), data)?;
    }
    Ok(())
}

pub fn flight_setup(parent: &gtk::ApplicationWindow) {
    let win = gtk::Window::builder()
        .title("FlightGear setup")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(455)
        .build();
    win.set_titlebar(Some(&gtk::HeaderBar::new()));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("body");
    for message in [
        "1. Export the Headway folder somewhere FlightGear can read. In the FlightGear launcher, add that folder under Add-ons.",
        "2. Paste this line into Settings → Additional Settings and start a flight.",
    ] {
        let l = crate::text(message, "muted");
        l.set_wrap(true);
        l.set_max_width_chars(50);
        body.append(&l);
    }
    let option = crate::text(
        "--generic=socket,in,120,127.0.0.1,5548,udp,headway",
        "heading",
    );
    option.set_selectable(true);
    option.set_wrap(true);
    option.set_wrap_mode(gtk::pango::WrapMode::Char);
    body.append(&option);
    let info = crate::text(
        "3. In Headway, enable Cockpit lean in Movement, start tracking and recenter in the pilot seat.",
        "muted",
    );
    info.set_wrap(true);
    info.set_max_width_chars(50);
    body.append(&info);
    let export = gtk::Button::with_label("Export add-on…");
    body.append(&export);
    let result = crate::text("", "muted");
    result.set_wrap(true);
    result.set_max_width_chars(50);
    body.append(&result);
    let parent = win.downgrade();
    export.connect_clicked(move |_| {
        let Some(parent) = parent.upgrade() else {
            return;
        };
        let dialog = gtk::FileChooserNative::new(
            Some("Choose a parent folder for Headway"),
            Some(&parent),
            gtk::FileChooserAction::SelectFolder,
            Some("Export"),
            Some("Cancel"),
        );
        let result = result.clone();
        dialog.connect_response(move |d, response| {
            if response == gtk::ResponseType::Accept {
                let exported = d
                    .file()
                    .and_then(|f| f.path())
                    .ok_or_else(|| io::Error::other("Choose a local folder"))
                    .and_then(|path| export_flightgear(&path));
                match exported {
                    Ok(()) => {
                        result.set_text("Exported Headway. Select this new folder in FlightGear.")
                    }
                    Err(e) => result.set_text(&format!("Export failed. {e}")),
                }
            }
            d.destroy();
        });
        dialog.show();
    });
    win.set_child(Some(&body));
    win.present();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_option_preserves_spaces_and_quote() {
        assert_eq!(shell_quote("it's here"), r#"'it'"'"'s here'"#);
        assert_eq!(
            steam_option(Path::new("/tmp/my helper.exe")).unwrap(),
            r#"PROTON_REMOTE_DEBUG_CMD=''"'"'/tmp/my helper.exe'"'"'' %command%"#
        );
        assert!(steam_option(Path::new("/tmp/%command%")).is_err());
    }
}
