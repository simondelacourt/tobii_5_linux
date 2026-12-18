use gtk::glib;
use std::{
    fmt, fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::Mutex,
};

const MAX_LOG_BYTES: u64 = 256 * 1024;
static LOCK: Mutex<()> = Mutex::new(());

pub fn path() -> PathBuf {
    glib::user_data_dir().join("headway/debug.log")
}

pub fn record(event: fmt::Arguments<'_>) {
    let path = path();
    let time = glib::DateTime::now_local()
        .and_then(|time| time.format_iso8601())
        .map_or_else(|_| "time unavailable".into(), |text| text.to_string());
    let line = format!("{time} pid={} {event}\n", std::process::id());
    let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let result = (|| -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        if fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
            fs::rename(&path, path.with_extension("log.1"))?;
        }
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)?
            .write_all(line.as_bytes())
    })();
    if let Err(error) = result {
        eprintln!("Headway debug log unavailable ({:?}): {line}", error.kind());
    }
}

pub fn read() -> io::Result<String> {
    let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let path = path();
    let previous = match fs::read_to_string(path.with_extension("log.1")) {
        Ok(previous) => previous,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    fs::read_to_string(path).map(|current| previous + &current)
}
