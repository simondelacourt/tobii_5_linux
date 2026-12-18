//! Opt-in setup for one explicitly selected Steam Proton prefix.
use gtk::prelude::*;
use std::{
    fs::{self, File},
    io::{self, Error, Write},
    path::{Path, PathBuf},
};

const KEY: &str = r"[Software\\NaturalPoint\\NATURALPOINT\\NPClient Location]";
const OUR_PATH: &str = r#""Path"="C:/Headway/""#;
const DLL: &str = "NPClient64.dll";

fn receiver() -> PathBuf {
    if Path::new("/.flatpak-info").exists() {
        PathBuf::from("/app/lib/headway").join(DLL)
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../bridge/target/x86_64-pc-windows-msvc/release")
            .join(DLL)
    }
}

// Limit edits to one value. Preserve other registrations and any changes made
// by Wine between setup and removal. Never restore an entire stale registry.
fn registration(reg: &str) -> io::Result<Option<&str>> {
    if !reg.starts_with("WINE REGISTRY Version 2\n") || !reg.lines().any(|l| l == "#arch=win64") {
        return Err(Error::other("Expected a 64-bit Proton registry."));
    }
    let mut found = false;
    let mut active = false;
    let mut path = None;
    for line in reg.lines() {
        if line.starts_with('[') {
            active = line
                .split_once(']')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case(&KEY[..KEY.len() - 1]));
            if active && found {
                return Err(Error::other("Multiple TrackIR registrations found."));
            }
            found |= active;
        } else if active
            && line
                .split_once('=')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case("\"Path\""))
        {
            if path.is_some() || !line.ends_with('"') || !line.contains("=\"") {
                return Err(Error::other("Unsupported TrackIR registration."));
            }
            path = Some(line);
        }
    }
    Ok(path)
}

fn replace(reg: &str, new: &str) -> io::Result<String> {
    if let Some(line) = registration(reg)? {
        let start = line.as_ptr() as usize - reg.as_ptr() as usize;
        let mut out = reg.to_owned();
        out.replace_range(start..start + line.len(), new);
        return Ok(out);
    }
    let offset = reg.lines().find(|line| {
        line.get(..KEY.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(KEY))
    });
    if let Some(line) = offset {
        let mut out = reg.to_owned();
        let start = line.as_ptr() as usize - reg.as_ptr() as usize;
        let end = reg[start..].find("\n\n").map_or(reg.len(), |i| start + i);
        out.insert_str(end, &format!("\n{new}"));
        return Ok(out);
    }
    Ok(format!("{reg}\n{KEY}\n{new}\n\n"))
}

fn replace_file(
    file: &Path,
    original: &[u8],
    changed: &[u8],
    lock: &File,
    timestamp: std::time::SystemTime,
) -> io::Result<()> {
    let temp = file.with_extension("headway-tmp");
    let mut out = File::create_new(&temp)?;
    let result = (|| {
        out.set_permissions(fs::metadata(file)?.permissions())?;
        out.write_all(changed)?;
        out.sync_all()?;
        if lock.metadata()?.modified()? != timestamp || fs::read(file)? != original {
            return Err(Error::other(
                "Proton changed settings. Close the game and retry.",
            ));
        }
        fs::rename(&temp, file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Install,
    Update,
    Restore,
}

fn configure(root: &Path, game: Game, action: Action, binary: &Path) -> io::Result<()> {
    let name = game_for(root, game)?;
    if root.join("pfx.lock").is_symlink() {
        return Err(Error::other("Unexpected prefix lock link."));
    }
    let lock = File::open(root.join("pfx.lock"))?;
    let timestamp = lock.metadata()?.modified()?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            return Err(Error::other(
                "Steam is updating the game. Try again after it finishes.",
            ));
        }
        // Document portal FUSE has no flock. Proton truncates pfx.lock on
        // acquisition. Check its timestamp and registry again before rename.
        Err(fs::TryLockError::Error(e))
            if e.kind() == io::ErrorKind::Unsupported
                && root.starts_with(gtk::glib::user_runtime_dir().join("doc")) => {}
        Err(fs::TryLockError::Error(e)) => return Err(e),
    }
    let pfx = root.join("pfx");
    let drive = pfx.join("drive_c");
    let file = pfx.join("user.reg");
    let dir = drive.join("Headway");
    let dll = dir.join(DLL);
    let backup = dir.join("previous-path");
    for p in [&pfx, &drive, &file, &dir, &dll, &backup] {
        if p.is_symlink() {
            return Err(Error::other("Unexpected link in the game prefix."));
        }
    }
    if GAMES.iter().any(|g| g.name == name && g.id.is_some()) {
        let log = drive
            .join("users/steamuser/Documents")
            .join(name)
            .join("game.log.txt");
        let log = fs::read(log).map_err(|_| {
            Error::other("Run this game with Proton and exit normally once before setup.")
        })?;
        if !String::from_utf8_lossy(&log)
            .trim_end()
            .ends_with("[sys] Process manager shutdown.")
        {
            return Err(Error::other(
                "Exit the game normally before changing the receiver.",
            ));
        }
    }
    let reg = fs::read_to_string(&file)?;
    let current = registration(&reg)?;
    if action == Action::Install {
        if current == Some(OUR_PATH) || dir.try_exists()? {
            return Err(Error::other(
                "Headway files already exist. Check the current receiver before installing.",
            ));
        }
        let bytes = fs::read(binary).map_err(|_| {
            Error::other("Receiver missing. Install a Headway build with Proton support.")
        })?;
        let updated = replace(&reg, OUR_PATH)?;
        fs::create_dir(&dir)?;
        let result = (|| {
            File::create_new(&backup)?.write_all(current.unwrap_or("").as_bytes())?;
            File::create_new(&dll)?.write_all(&bytes)?;
            replace_file(&file, reg.as_bytes(), updated.as_bytes(), &lock, timestamp)
        })();
        if result.is_err() {
            let _ = fs::remove_file(dll);
            let _ = fs::remove_file(backup);
            let _ = fs::remove_dir(dir);
        }
        result
    } else {
        if current != Some(OUR_PATH) {
            return Err(Error::other(
                "Another receiver is selected. No changes made.",
            ));
        }
        let old = fs::read_to_string(&backup)?;
        if !old.is_empty()
            && (old.contains(['\n', '\r', '\0'])
                || !old
                    .get(..8)
                    .is_some_and(|s| s.eq_ignore_ascii_case("\"Path\"=\""))
                || !old.ends_with('"'))
        {
            return Err(Error::other("Cannot verify the previous receiver path."));
        }
        if action == Action::Update {
            let previous = fs::read(&dll)?;
            let next = fs::read(binary)?;
            if fs::read_to_string(&file)? != reg {
                return Err(Error::other(
                    "Game settings changed. Reopen Games and try again.",
                ));
            }
            return replace_file(&dll, &previous, &next, &lock, timestamp);
        }
        replace_file(
            &file,
            reg.as_bytes(),
            replace(&reg, &old)?.as_bytes(),
            &lock,
            timestamp,
        )?;
        fs::remove_file(dll)?;
        fs::remove_file(backup)?;
        fs::remove_dir(dir)
    }
}

#[derive(Clone, Copy)]
struct Game {
    name: &'static str,
    id: Option<u32>,
}

const GAMES: [Game; 3] = [
    Game {
        name: "Euro Truck Simulator 2",
        id: Some(227300),
    },
    Game {
        name: "American Truck Simulator",
        id: Some(270880),
    },
    Game {
        name: "Other Steam game",
        id: None,
    },
];

fn steam_game(input: &str) -> Option<Game> {
    let input = input.trim();
    let path = input
        .strip_prefix("https://store.steampowered.com/app/")
        .or_else(|| input.strip_prefix("steam://rungameid/"))
        .or_else(|| input.strip_prefix("steam://run/"));
    let number = match path {
        Some(path) => path.split(['/', '?', '#']).next()?,
        None => input,
    };
    if !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = number.parse::<u32>().ok().filter(|n| *n > 0)?;
    Some(
        GAMES
            .iter()
            .copied()
            .find(|g| g.id == Some(id))
            .unwrap_or(Game {
                name: "Steam game",
                id: Some(id),
            }),
    )
}

impl Game {
    fn label(self) -> String {
        match self.id {
            Some(id) if self.name == "Steam game" => format!("Steam game {id}"),
            _ => self.name.into(),
        }
    }
}

fn game_for(root: &Path, selection: Game) -> io::Result<String> {
    let id = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some(expected) = selection.id
        && id != expected.to_string()
    {
        return Err(Error::other(format!(
            "Choose folder {expected} for {}.",
            selection.name
        )));
    }
    if id.is_empty()
        || !id.bytes().all(|b| b.is_ascii_digit())
        || id.parse::<u32>().unwrap_or_default() == 0
    {
        return Err(Error::other(
            "Select the numbered game folder in steamapps/compatdata.",
        ));
    }
    if let Some(game) = GAMES
        .iter()
        .find(|g| g.id.is_some_and(|n| n.to_string() == id))
    {
        return Ok(game.name.to_string());
    }
    Ok(format!("Steam game {id}"))
}

pub fn button(parent: &gtk::ApplicationWindow) -> gtk::Button {
    let button = gtk::Button::with_label("Games");
    button.add_css_class("games");
    let weak = parent.downgrade();
    button.connect_clicked(move |_| {
        if let Some(parent) = weak.upgrade() {
            setup_dialog(&parent, None);
        }
    });
    button
}

// Only look at directories the desktop has already granted to this app.
// Never choose arbitrarily between two Steam libraries for the same title.
fn granted_game(documents: &Path, id: &str) -> Option<PathBuf> {
    let mut matches = fs::read_dir(documents)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(id))
        .filter(|root| root.join("pfx/user.reg").is_file() && root.join("pfx.lock").is_file());
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

// The portal exposes one directory per document. Only consider numeric
// grants with a Proton prefix. Other documents never need to be opened.
fn known_games(documents: &Path) -> Vec<Game> {
    let mut extra = std::collections::BTreeSet::new();
    let Ok(entries) = fs::read_dir(documents) else {
        return GAMES.to_vec();
    };
    for doc in entries.flatten() {
        let Ok(children) = fs::read_dir(doc.path()) else {
            continue;
        };
        for entry in children.flatten() {
            let name = entry.file_name();
            let Some(id) = name.to_str() else { continue };
            if !id.bytes().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Some(game) = steam_game(id) else { continue };
            if !GAMES.iter().any(|g| g.id == game.id)
                && entry.path().join("pfx/user.reg").is_file()
                && entry.path().join("pfx.lock").is_file()
            {
                extra.insert(game.id.unwrap());
            }
        }
    }
    let mut games = GAMES[..2].to_vec();
    games.extend(extra.into_iter().map(|id| Game {
        name: "Steam game",
        id: Some(id),
    }));
    games.push(GAMES[2]);
    games
}

fn available_games() -> Vec<Game> {
    if Path::new("/.flatpak-info").exists() {
        known_games(&gtk::glib::user_runtime_dir().join("doc"))
    } else {
        GAMES.to_vec()
    }
}

fn needs_update(root: &Path, binary: &Path) -> bool {
    let dir = root.join("pfx/drive_c/Headway");
    dir.join("previous-path").is_file()
        && matches!((fs::read(dir.join(DLL)),fs::read(binary)),(Ok(installed),Ok(bundled)) if installed!=bundled)
}

// Starting output remains independent of the selected game. If an already
// configured receiver is stale, offer the update without silently writing.
pub fn review_updates(parent: &gtk::ApplicationWindow) {
    if !Path::new("/.flatpak-info").exists() {
        return;
    }
    let documents = gtk::glib::user_runtime_dir().join("doc");
    let binary = receiver();
    for game in known_games(&documents) {
        if let Some(id) = game.id
            && let Some(root) = granted_game(&documents, &id.to_string())
            && needs_update(&root, &binary)
            && let Ok(reg) = fs::read_to_string(root.join("pfx/user.reg"))
            && registration(&reg).ok().flatten() == Some(OUR_PATH)
        {
            setup_dialog(parent, Some(id));
            return;
        }
    }
}

#[derive(Clone)]
struct Setup {
    hint: gtk::Label,
    choose: gtk::glib::WeakRef<gtk::Button>,
    confirm: gtk::Button,
    update: gtk::Button,
    selection: std::rc::Rc<std::cell::RefCell<Option<(PathBuf, Game, bool)>>>,
}

impl Setup {
    fn select(&self, game: Game) {
        self.selection.replace(None);
        self.confirm.set_visible(false);
        self.update.set_visible(false);
        if let Some(number) = game.id {
            let id = number.to_string();
            if Path::new("/.flatpak-info").exists()
                && let Some(root) = granted_game(&gtk::glib::user_runtime_dir().join("doc"), &id)
            {
                self.review(root, game);
                return;
            }
            if let Some(button) = self.choose.upgrade() {
                button.set_label("Allow game access…");
            }
            self.hint.set_text(&format!(
                "Close {} first. Approve its Steam folder to review setup.",
                game.label()
            ));
        } else {
            if let Some(button) = self.choose.upgrade() {
                button.set_label("Choose game folder…");
            }
            self.hint.set_text(
                "Paste a Steam store link to find the game, or choose its folder manually.",
            );
        }
    }

    fn review(&self, root: PathBuf, game: Game) {
        self.confirm.set_visible(false);
        self.update.set_visible(false);
        self.selection.replace(None);
        if let Some(button) = self.choose.upgrade() {
            button.set_label("Choose another folder…");
        }
        let inspect = || -> io::Result<_> {
            let name = game_for(&root, game)?;
            let reg = fs::read_to_string(root.join("pfx/user.reg")).map_err(|_| {
                Error::other(
                    "No Proton registry found. Run the game with Proton and exit normally once.",
                )
            })?;
            Ok((name, registration(&reg)? != Some(OUR_PATH)))
        };
        match inspect() {
            Ok((name, install)) => {
                if install {
                    self.hint.set_text(&format!("{name} found. Close the game first. Installing switches this game’s TrackIR receiver to Headway and saves the previous path for undo."));
                    self.confirm.set_label("Install receiver");
                } else {
                    if needs_update(&root, &receiver()) {
                        self.hint.set_text(&format!("A new Headway receiver is available for {name}. Exit the game before updating. Your previous receiver stays backed up."));
                        self.update.set_visible(true);
                    } else {
                        self.hint.set_text(&format!("Headway is selected for {name}. Start output before launching the game. To undo, exit the game and restore the previous TrackIR path."));
                    }
                    self.confirm.set_label("Restore previous receiver");
                }
                self.selection.replace(Some((root, game, install)));
                self.confirm.set_visible(true);
            }
            Err(e) => self.hint.set_text(&e.to_string()),
        }
    }
}

fn setup_dialog(parent: &gtk::ApplicationWindow, preferred: Option<u32>) {
    let dialog = gtk::Window::builder()
        .title("Game setup")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(400)
        .build();
    dialog.set_titlebar(Some(&gtk::HeaderBar::new()));
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    panel.add_css_class("body");
    panel.append(&crate::text("Steam · Proton", "heading"));
    let games = available_games();
    let labels: Vec<_> = games.iter().map(|g| g.label()).collect();
    let menu = gtk::DropDown::from_strings(&labels.iter().map(String::as_str).collect::<Vec<_>>());
    let initial = games
        .iter()
        .position(|g| preferred.is_some() && g.id == preferred)
        .unwrap_or(0);
    menu.set_selected(initial as u32);
    let first = games[initial];
    panel.append(&menu);
    let link = gtk::Entry::builder()
        .placeholder_text("Steam store link or app ID")
        .build();
    panel.append(&link);
    let hint = crate::text("", "muted");
    hint.set_wrap(true);
    hint.set_max_width_chars(38);
    panel.append(&hint);
    let action = gtk::Button::new();
    action.add_css_class("accent");
    let update = gtk::Button::with_label("Update receiver");
    update.add_css_class("accent");
    panel.append(&update);
    panel.append(&action);
    let choose = gtk::Button::new();
    panel.append(&choose);
    panel.append(&crate::text("Experimental · 64-bit TrackIR games", "muted"));
    dialog.set_child(Some(&panel));

    let setup = Setup {
        hint,
        confirm: action.clone(),
        update: update.clone(),
        choose: choose.downgrade(),
        selection: Default::default(),
    };
    let active = std::rc::Rc::new(std::cell::Cell::new(first));
    let select = {
        let active = active.clone();
        let ui = setup.clone();
        move |preset: Game, text: &str| {
            let game = if preset.id.is_none() {
                steam_game(text).unwrap_or(preset)
            } else {
                preset
            };
            active.set(game);
            ui.select(game);
        }
    };
    let choose_preset = select.clone();
    let entry = link.clone();
    menu.connect_selected_notify(move |menu| {
        let Some(&preset) = games.get(menu.selected() as usize) else {
            return;
        };
        entry.set_visible(preset.id.is_none());
        choose_preset(preset, &entry.text());
    });
    link.connect_changed(move |entry| select(GAMES[2], &entry.text()));
    link.set_visible(false);
    setup.select(first);

    let window = dialog.downgrade();
    let ui = setup.clone();
    choose.connect_clicked(move |_| {
        let Some(parent) = window.upgrade() else {
            return;
        };
        let game = active.get();
        let folder = gtk::glib::home_dir()
            .join(".local/share/Steam/steamapps/compatdata")
            .join(game.id.map(|n| n.to_string()).unwrap_or_default());
        let picker = gtk::FileChooserNative::new(
            Some(&format!("Select the Steam folder for {}", game.label())),
            Some(&parent),
            gtk::FileChooserAction::SelectFolder,
            Some("Allow access"),
            Some("Cancel"),
        );
        let _ = picker.set_current_folder(Some(&gtk::gio::File::for_path(folder)));
        let review = ui.clone();
        picker.connect_response(move |picker, response| {
            if response == gtk::ResponseType::Accept
                && let Some(root) = picker.file().and_then(|f| f.path())
            {
                review.review(root, game);
            }
        });
        picker.show();
    });
    for (button, updating) in [(&action, false), (&update, true)] {
        let selected = setup.selection.clone();
        let message = setup.hint.clone();
        let confirm = action.downgrade();
        let updater = update.downgrade();
        button.connect_clicked(move |_| {
            let Some((root,game,install))=selected.take() else{return};
            let op = if install {Action::Install} else if updating {Action::Update} else {Action::Restore};
            match configure(&root, game, op, &receiver()) {
                Ok(()) => {
                    for button in [&confirm,&updater] {
                        if let Some(b) = button.upgrade() { b.set_visible(false); }
                    }
                    message.set_text(match op {
                        Action::Install => "Receiver installed. Start output, launch the game and check for “Game connected”. Reopen Games to undo.",
                        Action::Update => "Receiver updated. With output running, launch the game and check for “Game connected”.",
                        Action::Restore => "Previous receiver restored.",
                    });
                }
                Err(e) => {
                    message.set_text(&format!("Setup failed. {e}"));
                    selected.replace(Some((root,game,install)));
                }
            }
        });
    }
    dialog.present();
}
#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str =
        "WINE REGISTRY Version 2\n\n#arch=win64\n\n[Another]\n\"Path\"=\"untouched\"\n\n";
    fn fixture(parent: &Path, id: &str) -> PathBuf {
        let root = parent.join(id);
        let drive = root.join("pfx/drive_c");
        fs::create_dir_all(&drive).unwrap();
        fs::write(root.join("pfx.lock"), "").unwrap();
        fs::write(root.join("pfx/user.reg"), BASE).unwrap();
        if let Some(game) = GAMES
            .iter()
            .find(|g| g.id.is_some_and(|n| n.to_string() == id))
        {
            let logs = drive.join("users/steamuser/Documents").join(game.name);
            fs::create_dir_all(&logs).unwrap();
            fs::write(
                logs.join("game.log.txt"),
                "00:02 [sys] Process manager shutdown.\r\n",
            )
            .unwrap();
        }
        root
    }
    #[test]
    fn separate_games_and_undo_preserve_later_wine_changes() {
        let dir = std::env::temp_dir().join(format!("headway-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let binary = dir.join(DLL);
        fs::write(&binary, "test receiver").unwrap();
        let roots = ["227300", "270880", "123456"].map(|id| fixture(&dir, id));
        let path = r#""Path"="C:/Existing/modules/""#;
        let ets = roots[0].join("pfx/user.reg");
        let before = format!("{BASE}{KEY} 14\n#time=123\n{path}\n\n");
        fs::write(&ets, &before).unwrap();
        assert!(configure(&roots[0], GAMES[1], Action::Install, &binary).is_err());
        assert_eq!(fs::read_to_string(&ets).unwrap(), before);
        for (root, game) in roots.iter().zip(GAMES) {
            configure(root, game, Action::Install, &binary).unwrap();
            assert!(configure(root, game, Action::Install, &binary).is_err());
            assert_eq!(
                registration(&fs::read_to_string(root.join("pfx/user.reg")).unwrap()).unwrap(),
                Some(OUR_PATH)
            );
        }
        let installed = fs::read(&ets).unwrap();
        fs::write(&binary, "new receiver").unwrap();
        configure(&roots[0], GAMES[0], Action::Update, &binary).unwrap();
        assert_eq!(fs::read(&ets).unwrap(), installed);
        for (root, expected) in roots
            .iter()
            .zip(["new receiver", "test receiver", "test receiver"])
        {
            assert_eq!(
                fs::read_to_string(root.join("pfx/drive_c/Headway").join(DLL)).unwrap(),
                expected
            );
        }
        let changed = fs::read_to_string(&ets)
            .unwrap()
            .replace("untouched", "later");
        fs::write(&ets, changed).unwrap();
        configure(&roots[0], GAMES[0], Action::Restore, &binary).unwrap();
        assert_eq!(
            fs::read_to_string(ets).unwrap(),
            before.replace("untouched", "later")
        );
        for i in [1, 2] {
            let reg = roots[i].join("pfx/user.reg");
            assert_eq!(
                registration(&fs::read_to_string(&reg).unwrap()).unwrap(),
                Some(OUR_PATH)
            );
            configure(&roots[i], GAMES[i], Action::Restore, &binary).unwrap();
            assert_eq!(
                registration(&fs::read_to_string(reg).unwrap()).unwrap(),
                None
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn busy_prefix_or_open_game_is_untouched() {
        let dir = std::env::temp_dir().join(format!("headway-busy-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let root = fixture(&dir, "270880");
        let lock = File::open(root.join("pfx.lock")).unwrap();
        lock.try_lock().unwrap();
        let reg = root.join("pfx/user.reg");
        assert!(configure(&root, GAMES[1], Action::Install, &reg).is_err());
        drop(lock);
        fs::write(
            root.join(
                "pfx/drive_c/users/steamuser/Documents/American Truck Simulator/game.log.txt",
            ),
            "Game running",
        )
        .unwrap();
        assert!(configure(&root, GAMES[2], Action::Install, &reg).is_err());
        assert_eq!(fs::read_to_string(reg).unwrap(), BASE);
        assert!(!root.join("pfx/drive_c/Headway").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    #[ignore = "requires a fresh temporary document portal fixture"]
    fn portal_round_trip() {
        let root = PathBuf::from(std::env::var_os("HEADWAY_TEST_DOCUMENT").unwrap());
        assert_eq!(root.file_name().unwrap(), "999999999");
        assert_eq!(fs::read(root.join("test")).unwrap(), b"fixture");
        assert!(!root.join("pfx").exists());
        fixture(root.parent().unwrap(), "999999999");
        configure(&root, GAMES[2], Action::Install, &root.join("test")).unwrap();
        assert_eq!(
            registration(&fs::read_to_string(root.join("pfx/user.reg")).unwrap()).unwrap(),
            Some(OUR_PATH)
        );
        let newer = root.join("newer");
        fs::write(&newer, b"new receiver").unwrap();
        assert!(needs_update(&root, &newer));
        configure(&root, GAMES[2], Action::Update, &newer).unwrap();
        assert!(!needs_update(&root, &newer));
        configure(&root, GAMES[2], Action::Restore, &root.join("test")).unwrap();
        assert!(!root.join("pfx/drive_c/Headway").exists());
    }
    #[test]
    fn resolves_steam_links_without_opening_them() {
        for value in [
            "https://store.steampowered.com/app/227300/Euro_Truck_Simulator_2/?foo=1",
            "steam://run/227300",
            "steam://rungameid/227300",
            " 227300 ",
        ] {
            assert_eq!(steam_game(value).unwrap().name, GAMES[0].name);
        }
        for invalid in [
            "0",
            "../227300",
            "https://example.com/app/227300",
            "steam://run/../../",
            "",
        ] {
            assert!(steam_game(invalid).is_none());
        }
    }
    #[test]
    fn approved_other_games_and_updates() {
        let dir = std::env::temp_dir().join(format!("headway-grants-{}", std::process::id()));
        let root = fixture(&dir.join("granted"), "123456");
        let binary = dir.join(DLL);
        fs::write(&binary, "first").unwrap();
        let games = known_games(&dir);
        assert_eq!(games.len(), 4);
        assert_eq!(games[2].id, Some(123456));
        assert!(games[3].id.is_none());
        configure(&root, games[2], Action::Install, &binary).unwrap();
        assert!(!needs_update(&root, &binary));
        fs::write(&binary, "second").unwrap();
        assert!(needs_update(&root, &binary));
        configure(&root, games[2], Action::Restore, &binary).unwrap();
        assert!(!needs_update(&root, &binary));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn only_rediscover_unique_grants() {
        let dir = std::env::temp_dir().join(format!("headway-granted-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let first = fixture(&dir.join("first"), "270880");
        assert_eq!(granted_game(&dir, "270880"), Some(first));
        assert_eq!(granted_game(&dir, "227300"), None);
        fixture(&dir.join("second"), "270880");
        assert_eq!(granted_game(&dir, "270880"), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
