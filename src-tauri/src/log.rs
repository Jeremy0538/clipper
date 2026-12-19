//! Plain-text debug log in the data folder's `logs` folder (clipper.log, rotated at 2 MB).

use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

static FILE: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());
const MAX_BYTES: u64 = 2_000_000;

pub fn init(path: PathBuf) {
    let _ = FILE.set(path);
    line(&format!("---- Clipper {} started ----", env!("CARGO_PKG_VERSION")));
}

/// Clipper's own log folder: clipper.log and the problem reports (`reports`).
pub fn dir(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("logs")
}

/// Creates the log folder and moves a clipper.log from before 0.6.12 (in the data
/// folder itself) into it. Returns the log file's path.
pub fn prepare(data_dir: &std::path::Path) -> PathBuf {
    let dir = dir(data_dir);
    let _ = std::fs::create_dir_all(&dir);
    for name in ["clipper.log", "clipper.old.log"] {
        let (old, new) = (data_dir.join(name), dir.join(name));
        if old.is_file() && !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
    dir.join("clipper.log")
}

pub fn path() -> Option<&'static PathBuf> {
    FILE.get()
}

pub fn line(msg: &str) {
    let Some(file) = FILE.get() else { return };
    let _g = LOCK.lock();
    if std::fs::metadata(file).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(file, file.with_extension("old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{} {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"));
    }
    #[cfg(debug_assertions)]
    eprintln!("{msg}");
}

/// `clog!("x {}", y)` → one log line.
#[macro_export]
macro_rules! clog {
    ($($t:tt)*) => { $crate::log::line(&format!($($t)*)) };
}

/// What each repeating check logged last (`once`).
static REPEATS: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);

/// Logs `msg` only when it differs from what `key` logged last: a check that
/// fails every few seconds (OBS restarting) writes its error once, not hundreds
/// of times. `clear(key)` after a success, so the next failure is logged again.
pub fn once(key: &str, msg: &str) {
    let mut g = REPEATS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(Default::default);
    if map.get(key).map(String::as_str) == Some(msg) {
        return;
    }
    map.insert(key.to_string(), msg.to_string());
    drop(g);
    line(msg);
}

/// Forget what `key` logged (it works again).
pub fn clear(key: &str) {
    if let Some(map) = REPEATS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        map.remove(key);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prepare_moves_the_old_log() {
        let d = crate::testutil::TempDir::new("log-prepare");
        std::fs::write(d.join("clipper.log"), "old").unwrap();
        let p = super::prepare(&d);
        assert_eq!(p, d.join("logs").join("clipper.log"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old");
        assert!(!d.join("clipper.log").exists());
        // A second start leaves the moved log alone.
        std::fs::write(d.join("clipper.log"), "newer leftover").unwrap();
        super::prepare(&d);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old");
    }
}
