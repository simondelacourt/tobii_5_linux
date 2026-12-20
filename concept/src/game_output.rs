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
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::TrackIr => "TrackIR",
            Self::NativeTobii => "Native Tobii",
        }
    }

    pub fn log_name(self) -> &'static str {
        match self {
            Self::TrackIr => "trackir",
            Self::NativeTobii => "native-tobii",
        }
    }

    fn path() -> PathBuf {
        glib::user_config_dir().join("head-tracking-concept/game-output")
    }

    pub fn load() -> Self {
        match fs::read_to_string(Self::path()).as_deref() {
            Ok("native-tobii\n") => Self::NativeTobii,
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
        "For games with built-in Tobii support running through Steam Proton.",
        "Copy the launch option. In Steam, open the game’s Properties → General → Launch Options and paste it. If you already use launch options, put the new assignment before %command%.",
        "Put Headway on the display used by the game. Use tracker, start output, then launch the game.",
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
