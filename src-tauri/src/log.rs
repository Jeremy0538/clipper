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
    let before = std::fs::read(&path).unwrap_or_default();
    let _ = FILE.set(path);
    // A panic in a background task is otherwise only seen as something that stops working.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        line(&format!("ERROR panic in {}: {}", std::thread::current().name().unwrap_or("a thread"), info.to_string().replace('\n', " ")));
        hook(info);
    }));
    if !ended(&String::from_utf8_lossy(&before)) {
        line("WARN: the Clipper before this one didn't quit normally (a crash, closed by force, signed out or the PC went off)");
    }
    line(&format!("---- Clipper {} started (pid {}) ----", env!("CARGO_PKG_VERSION"), std::process::id()));
}

/// The last line of a normal end (see `ended`).
pub fn quit() {
    line("---- Clipper quit ----");
}

/// Did the last Clipper in this log end normally? Versions before 0.10.0-test.24 wrote no
/// "quit" (and no pid): nothing to say about those.
fn ended(log: &str) -> bool {
    let Some(at) = log.rfind(" started (pid ") else { return true };
    let last = &log[at..];
    last.contains("---- Clipper quit ----") || (last.contains("is shutting down or signing out") && !last.contains("the shutdown was cancelled"))
}

/// The fields that differ, as "name: value, …": what someone changed, without everything they didn't.
pub fn changed<T: serde::Serialize>(old: &T, new: &T) -> String {
    let (Ok(old), Ok(mut new)) = (serde_json::to_value(old), serde_json::to_value(new)) else { return String::new() };
    let Some(new) = new.as_object_mut() else { return String::new() };
    new.retain(|k, v| old[k.as_str()] != *v);
    new.values_mut().for_each(without_titles);
    new.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(", ")
}

/// An app someone added keeps the title its window had then: a chat, a browser tab.
fn without_titles(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(o) => { o.remove("window"); o.values_mut().for_each(without_titles) }
        serde_json::Value::Array(a) => a.iter_mut().for_each(without_titles),
        _ => {}
    }
}

/// Clipper's own log folder.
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
    fn a_crash_is_seen_at_the_next_start() {
        let start = "x ---- Clipper 1.0.0 started (pid 5) ----\nx buffer started\n";
        let quit = format!("{start}x ---- Clipper quit ----\nx OBS websocket disconnected\n");
        assert!(super::ended("") && super::ended("x ---- Clipper 0.9.0 started ----\nx buffer started\n"));
        assert!(super::ended(&quit) && !super::ended(start) && !super::ended(&format!("{quit}{start}")));
        let off = format!("{start}x Windows is shutting down or signing out\n");
        assert!(super::ended(&off) && !super::ended(&format!("{off}x the shutdown was cancelled\n")));
    }

    #[test]
    fn only_what_changed() {
        let old = crate::settings::AudioSettings::default();
        let new = crate::settings::AudioSettings { mic_volume: 0.5, ..old.clone() };
        assert_eq!((super::changed(&old, &old), super::changed(&old, &new)), (String::new(), "mic_volume: 0.5".into()));
        let app = crate::games::AppRef { name: "My App".into(), exe: "My App.exe".into(), window: "Chat with \"Bob\":Class:My App.exe".into() };
        let u = crate::settings::UserSettings { custom_games: vec![app.clone()], audio: crate::settings::AudioSettings { apps: vec![app], ..old }, ..Default::default() };
        let said = super::changed(&crate::settings::UserSettings::default(), &u);
        assert!(said.matches("My App.exe").count() == 2 && !said.contains("Bob"), "{said}");
    }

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
