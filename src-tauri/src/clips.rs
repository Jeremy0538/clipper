//! The clips folder: moving fresh replays in with a readable name, listing.

use anyhow::Result;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Serialize, Clone)]
pub struct ClipInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// Seconds since epoch.
    pub modified: u64,
    /// Game folder the clip lives in ("" = directly in the clips folder).
    pub folder: String,
    /// "video" or "image" (screenshot).
    pub kind: String,
    /// Starred: kept by the storage limit.
    pub favorite: bool,
    /// When the footage was recorded (seconds since epoch). Equals `modified`
    /// for an original clip; for an edit or combine it is the original's
    /// time, kept in <data>/recorded.json, and `modified` is when it was edited.
    pub recorded: u64,
    /// Made in Clipper's editor (or by combining): `modified` is the edit date.
    pub edited: bool,
    /// Length in seconds (0 = unknown, or a picture). Read from the MP4 header
    /// (`mp4_duration`), so the library can sort by length without ffmpeg.
    pub duration: f64,
    /// Your camera was on with it (`camera.rs`).
    pub camera: bool,
    /// The name of the video it is in (`project.rs`): then it isn't deleted.
    pub video: String,
}

/// Characters Windows forbids in file names.
pub fn sanitize(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| !"™®©".contains(*c))
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    // "", "." and ".." are no names: as a folder they point outside the clips folder.
    if trimmed.chars().all(|c| c == '.') { "Clip".into() } else { trimmed }
}

/// Folders for what is captured from the desktop instead of a game.
pub const DESKTOP: &str = "Desktop";
/// Every recording (Record / F9), of a game or the desktop: recordings aren't
/// clips, so they have one place of their own (owner, 2026-12-14).
pub const RECORDINGS: &str = "Recordings";
pub const SCREENSHOTS: &str = "Screenshots";
/// Old desktop folders: (folder, file-name prefix) → (folder, prefix). Before
/// 0.5.16 "Screen" / "Screen recording", until 0.5.19 "Desktop recording".
const OLD_DESKTOP: [((&str, &str), (&str, &str)); 3] = [
    (("Screen", "Screen"), (DESKTOP, DESKTOP)),
    (("Screen recording", "Screen recording"), (RECORDINGS, "Desktop recording")),
    (("Desktop recording", "Desktop recording"), (RECORDINGS, "Desktop recording")),
];

/// Moves clips out of the old "Screen" folders into "Desktop" ones, file names
/// included ("Screen 2026-…" → "Desktop 2026-…"), and removes the emptied old
/// folder. Only in Clipper's own clips folders. Returns (fav_key of the old
/// path, new path) per file, for the stars and recording times.
pub fn rename_old_desktop_folders(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut moves = vec![];
    if !is_ours(dir) {
        return moves;
    }
    let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    for ((old, old_prefix), (new, new_prefix)) in OLD_DESKTOP {
        let from = dir.join(old);
        if !from.is_dir() || symlink(&from) {
            continue;
        }
        let to = dir.join(new);
        if fs::create_dir_all(&to).is_err() {
            continue;
        }
        for e in fs::read_dir(&from).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if !p.is_file() || symlink(&p) || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = p.extension().map(|s| s.to_string_lossy().into_owned());
            let stem = match stem.strip_prefix(&format!("{old_prefix} ")) {
                Some(rest) => format!("{new_prefix} {rest}"),
                None => stem,
            };
            let dst = free_name(&to, &stem, ext.as_deref());
            // The key before the move: canonicalize needs the file to be there.
            let key = fav_key(&p.to_string_lossy());
            if fs::rename(&p, &dst).is_ok() {
                moves.push((key, dst));
            }
        }
        // Gone once only Windows' desktop.ini is left.
        let rest: Vec<_> = fs::read_dir(&from).into_iter().flatten().flatten().collect();
        if rest.iter().all(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("desktop.ini")) {
            for e in rest {
                let _ = fs::remove_file(e.path());
            }
            let _ = fs::remove_dir(&from);
        }
    }
    moves
}

fn symlink(p: &Path) -> bool {
    fs::symlink_metadata(p).map_or(true, |m| m.file_type().is_symlink())
}

/// Move a replay from OBS's incoming folder into the game's own folder:
/// "<clips>/<Game>/<Game> YYYY-MM-DD HH-MM-SS.mp4".
pub fn adopt(src: &Path, clips_dir: &Path, game: Option<&str>) -> Result<PathBuf> {
    adopt_into(src, clips_dir, game.unwrap_or("Clip"), game.unwrap_or("Clip"))
}

/// A recording's file name says it is one: "<what> recording <date>".
pub fn recording_name(what: &str) -> String {
    format!("{what} recording")
}

/// Recordings saved by 0.5.20 are named "<what> <date>": they get "recording"
/// in their name too. Returns (fav_key of the old path, new path) per file.
pub fn name_recordings(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut moves = vec![];
    let rec = dir.join(RECORDINGS);
    if !is_ours(dir) || !rec.is_dir() {
        return moves;
    }
    let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    for e in fs::read_dir(&rec).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_file() || symlink(&p) {
            continue;
        }
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // Only Clipper's own names: "<what> YYYY-MM-DD HH-MM-SS".
        let Some(cut) = stem.char_indices().rev().nth(18).map(|(i, _)| i).filter(|&i| i > 1) else { continue };
        let (what, stamp) = (stem[..cut].trim_end(), &stem[cut..]);
        let dated = stamp.chars().enumerate().all(|(i, c)| match i {
            4 | 7 | 13 | 16 => c == '-',
            10 => c == ' ',
            _ => c.is_ascii_digit(),
        });
        if !dated || what.is_empty() || what.ends_with(" recording") || what.contains(" (") {
            continue;
        }
        let ext = p.extension().map(|s| s.to_string_lossy().into_owned());
        let dst = free_name(&rec, &format!("{} {stamp}", recording_name(what)), ext.as_deref());
        // The key before the move: canonicalize needs the file to be there.
        let key = fav_key(&p.to_string_lossy());
        if fs::rename(&p, &dst).is_ok() {
            moves.push((key, dst));
        }
    }
    moves
}

/// Like adopt, into "<clips>/<folder>/" with "<name> <date>" as file name
/// (recordings: folder "Recordings", name the game or "Desktop").
pub fn adopt_into(src: &Path, clips_dir: &Path, folder: &str, name: &str) -> Result<PathBuf> {
    let name = sanitize(name);
    let clips_dir = &clips_dir.join(sanitize(folder));
    let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(clips_dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let base = format!("{name} {stamp}");
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let dst = free_name(clips_dir, &base, Some(ext));
    // Across drives (a buffer started before the clips folder moved) this is
    // copy + delete, without leaving half or double files.
    move_file(src, &dst)?;
    Ok(dst)
}

/// "<dir>/<base>.<ext>", or "<base> (2).<ext>", (3)… when that is taken.
pub fn free_name(dir: &Path, base: &str, ext: Option<&str>) -> PathBuf {
    let name = |suffix: String| match ext {
        Some(e) => dir.join(format!("{base}{suffix}.{e}")),
        None => dir.join(format!("{base}{suffix}")),
    };
    let mut dst = name(String::new());
    let mut n = 2;
    while dst.exists() {
        dst = name(format!(" ({n})"));
        n += 1;
    }
    dst
}

/// OBS's folder for fresh replays when the clips folder is a chosen one (same
/// drive). Folders starting with "." are not listed as games.
pub const INCOMING: &str = ".incoming";

/// Marks a folder as Clipper's own clips folder. Moving clips out of a folder
/// and the storage limit only touch folders that have it, so a folder full of
/// other files (a whole drive, the user's Videos) is never cleaned or emptied.
pub const MARKER: &str = ".clipper-clips";

pub fn is_ours(dir: &Path) -> bool {
    dir.join(MARKER).is_file()
}

pub fn mark(dir: &Path) -> std::io::Result<()> {
    let f = dir.join(MARKER);
    if f.is_file() {
        return Ok(());
    }
    fs::write(&f, "This folder is used by Clipper for clips. Don't delete this file.\r\n")?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = f.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let _ = windows::Win32::Storage::FileSystem::SetFileAttributesW(
                windows::core::PCWSTR(wide.as_ptr()),
                windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN,
            );
        }
    }
    Ok(())
}

fn is_media(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["mp4", "mkv", "mov", "png", "jpg"].contains(&e.to_ascii_lowercase().as_str())
    })
}

/// Only what Clipper puts in a clips folder: clips and screenshots, directly
/// or one folder deep, plus its own "." folders. Used to mark a folder that
/// was chosen before markers existed (0.4.2/0.4.3).
pub fn looks_like_clips(dir: &Path) -> bool {
    let ok_file = |p: &Path| is_media(p) || p.file_name().is_some_and(|n| n == "desktop.ini");
    fs::read_dir(dir).is_ok_and(|r| {
        r.flatten().all(|e| {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                return true;
            }
            if p.is_dir() {
                fs::read_dir(&p).is_ok_and(|r| r.flatten().all(|f| f.path().is_file() && ok_file(&f.path())))
            } else {
                ok_file(&p)
            }
        })
    })
}

/// Nothing in it yet (Windows' own desktop.ini doesn't count).
pub fn is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).map(|mut r| r.all(|e| e.is_ok_and(|e| e.file_name() == "desktop.ini"))).unwrap_or(true)
}

/// The folder clips really go into when the user picks `picked`: the folder
/// itself when it is empty or already Clipper's, else a "Clipper" folder in it
/// (picking D:\ gives D:\Clipper, not the whole drive).
pub fn target_for(picked: &Path) -> PathBuf {
    if !picked.exists() || is_ours(picked) || is_empty(picked) {
        picked.to_path_buf()
    } else {
        picked.join("Clipper")
    }
}

/// Move one file; across drives that is copy + delete. The copy goes to a
/// ".part" name first (hidden from the library, cleaned up at start), so a
/// quit in the middle never leaves a broken clip under a real name.
fn move_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let part = part_name(dst);
    // Linux's copy gets today's date; the library sorts by it and the storage limit deletes by it.
    let date = || fs::File::options().append(true).open(&part)?.set_modified(fs::metadata(src)?.modified()?);
    if let Err(e) = fs::copy(src, &part).map(|_| { let _ = date(); }).and_then(|_| fs::rename(&part, dst)) {
        let _ = fs::remove_file(&part); // no half copy (disk full, file in use)
        return Err(e);
    }
    fs::remove_file(src).inspect_err(|_| {
        let _ = fs::remove_file(dst); // keep one copy, the original
    })
}

/// "x.mp4" → "x.part.mp4" (what the library hides while a file is written).
fn part_name(p: &Path) -> PathBuf {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    match p.extension() {
        Some(e) => p.with_file_name(format!("{stem}.part.{}", e.to_string_lossy())),
        None => p.with_file_name(format!("{stem}.part")),
    }
}

/// Leftover ".part" files (a save, join or move cut off by a quit or crash)
/// in Clipper's own folders: hidden in the library and never counted, so
/// they would take space forever. Only files older than an hour, so nothing
/// that is being written right now. Returns how many were removed.
pub fn remove_stale_parts(dirs: &[PathBuf]) -> usize {
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let mut n = 0;
    let mut visit = |dir: &Path| {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < hour_ago);
            // Only names Clipper writes ("x.part.mp4", "x.1.part.png"): a clip the user
            // named "Finals.part.2" is shown in the library and must stay.
            if p.is_file() && stem.ends_with(".part") && old && fs::remove_file(&p).is_ok() {
                crate::clog!("removed leftover {}", p.display());
                n += 1;
            }
        }
    };
    for d in dirs.iter().filter(|d| is_ours(d)) {
        visit(d);
        visit(&d.join(".incoming"));   // a join of buffer + recording cut off
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if p.is_dir() && !hidden {
                    visit(&p);
                }
            }
        }
    }
    n
}

/// Move everything in the clips folder (files and game folders, not ".…"
/// folders) into `to`, keeping stars. Existing names get " (2)". Returns
/// (moved, failed).
pub fn move_all(from: &Path, to: &Path, favs: &Favorites, rec: &Recorded) -> (usize, usize) {
    let (mut moved, mut failed) = (0, 0);
    let mut renamed: Vec<(String, PathBuf)> = vec![];
    if !is_ours(from) {
        crate::clog!("not moving clips out of {}: not a Clipper folder", from.display());
        return (0, 0);
    }
    let mut one = |src: &Path, dir: &Path| {
        let _ = fs::create_dir_all(dir);
        let Some(stem) = src.file_stem() else { return };
        let ext = src.extension().map(|e| e.to_string_lossy().into_owned());
        let key = fav_key(&src.to_string_lossy());
        // Name pick + move under the same lock as adopt_into: a clip saved into
        // the same folder meanwhile can't take (and on Windows lose) the name.
        let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        let dst = free_name(dir, &stem.to_string_lossy(), ext.as_deref());
        let r = move_file(src, &dst);
        drop(_lock);
        match r {
            Ok(()) => {
                renamed.push((key, dst));
                moved += 1;
            }
            Err(e) => {
                crate::clog!("ERROR could not move {}: {e}", src.display());
                failed += 1;
            }
        }
    };
    // Links and junctions are skipped: moving through one would empty a folder
    // outside the clips folder.
    let is_link = |e: &fs::DirEntry| e.file_type().map_or(true, |t| t.is_symlink());
    for e in fs::read_dir(from).into_iter().flatten().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if is_link(&e) {
            continue;
        }
        if p.is_dir() {
            if name.starts_with('.') {
                continue;
            }
            for f in fs::read_dir(&p).into_iter().flatten().flatten() {
                let skip = f.file_name() == MARKER || f.file_name() == "desktop.ini" || is_link(&f);
                if f.path().is_file() && !skip {
                    one(&f.path(), &to.join(&name));
                }
            }
            let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
            remove_if_empty(&p);
        } else if p.is_file() && name != "desktop.ini" && name != MARKER {
            one(&p, to);
        }
    }
    favs.moved_many(&renamed); // one read and one write, not one per clip
    rec.moved_many(&renamed);
    (moved, failed)
}

fn videos_in(dir: &Path, folder: &str) -> Vec<ClipInfo> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            // "<name>.part.<ext>" is a file that is still being written.
            if p.file_stem()?.to_string_lossy().ends_with(".part") {
                return None;
            }
            let kind = match ext.as_str() {
                "mp4" | "mkv" | "mov" => "video",
                "png" | "jpg" => "image",
                _ => return None,
            };
            let md = e.metadata().ok()?;
            let modified = md.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            let duration = if kind == "video" { cached_duration(&p, md.len(), modified) } else { 0.0 };
            Some(ClipInfo {
                name: p.file_stem()?.to_string_lossy().into_owned(),
                path: p.to_string_lossy().into_owned(),
                size: md.len(),
                modified,
                folder: folder.to_string(),
                kind: kind.to_string(),
                favorite: false,
                camera: false,
                video: String::new(),
                recorded: 0,
                edited: false,
                duration,
            })
        })
        .collect()
}

/// Durations read before, by path, size and modification time: the library is
/// listed often (every saved clip, rename, star), the files rarely change.
static DURATIONS: std::sync::Mutex<Option<std::collections::HashMap<(PathBuf, u64, u64), f64>>> = std::sync::Mutex::new(None);

fn cached_duration(p: &Path, size: u64, modified: u64) -> f64 {
    let key = (p.to_path_buf(), size, modified);
    if let Some(d) = DURATIONS.lock().unwrap().as_ref().and_then(|m| m.get(&key)) {
        return *d;
    }
    let d = mp4_duration(p).unwrap_or(0.0);
    // Not cached when unreadable: a file OBS is still finishing gets its length later.
    if d > 0.0 {
        DURATIONS.lock().unwrap().get_or_insert_with(Default::default).insert(key, d);
    }
    d
}

/// The length of an MP4/MOV file from its `moov/mvhd` box, without reading
/// the video: a few seeks over the top-level boxes (OBS writes `moov` at the
/// end, after the large `mdat`; ffmpeg's faststart puts it first).
pub fn mp4_duration(p: &Path) -> Option<f64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    // Walks the boxes from `start` to `end`; returns (offset of the payload, payload size) of `want`.
    fn find(f: &mut fs::File, start: u64, end: u64, want: &[u8; 4]) -> Option<(u64, u64)> {
        let mut at = start;
        while at + 8 <= end {
            f.seek(SeekFrom::Start(at)).ok()?;
            let mut h = [0u8; 8];
            f.read_exact(&mut h).ok()?;
            let mut size = u32::from_be_bytes(h[..4].try_into().ok()?) as u64;
            let mut head = 8;
            if size == 1 {
                let mut big = [0u8; 8];
                f.read_exact(&mut big).ok()?;
                size = u64::from_be_bytes(big);
                head = 16;
            } else if size == 0 {
                size = end - at; // to the end of the file
            }
            if size < head || size > end - at {
                return None;
            }
            if &h[4..8] == want {
                return Some((at + head, size - head));
            }
            at += size;
        }
        None
    }
    let (moov, moov_len) = find(&mut f, 0, len, b"moov")?;
    let (mvhd, _) = find(&mut f, moov, moov + moov_len, b"mvhd")?;
    f.seek(SeekFrom::Start(mvhd)).ok()?;
    let mut b = [0u8; 32];
    f.read_exact(&mut b).ok()?;
    // version 0: 4 flags, 4 created, 4 modified, 4 timescale, 4 duration; version 1: 8-byte times and duration.
    let (scale, dur) = if b[0] == 1 {
        (u32::from_be_bytes(b[20..24].try_into().ok()?) as f64, u64::from_be_bytes(b[24..32].try_into().ok()?) as f64)
    } else {
        (u32::from_be_bytes(b[12..16].try_into().ok()?) as f64, u32::from_be_bytes(b[16..20].try_into().ok()?) as f64)
    };
    (scale > 0.0 && dur > 0.0).then(|| dur / scale)
}

/// All clips: directly in the clips folder and one level of game folders.
pub fn list(clips_dir: &Path) -> Vec<ClipInfo> {
    let mut out = videos_in(clips_dir, "");
    for e in fs::read_dir(clips_dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            let folder = e.file_name().to_string_lossy().into_owned();
            if !folder.starts_with('.') {
                out.extend(videos_in(&p, &folder));
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// One-time tidy-up: clips saved before game folders existed move into the
/// folder of their game ("<Game> 2026-11-01 14-17-58.mp4" → "<Game>/").
pub fn sort_into_folders(clips_dir: &Path) {
    for c in videos_in(clips_dir, "").into_iter().filter(|c| c.kind == "video") {
        let game = crate::editor::base_name(&c.name);
        let dir = clips_dir.join(sanitize(&game));
        let src = PathBuf::from(&c.path);
        let Some(fname) = src.file_name() else { continue };
        let dst = dir.join(fname);
        if dst.exists() || fs::create_dir_all(&dir).is_err() {
            continue;
        }
        if fs::rename(&src, &dst).is_ok() {
            crate::clog!("moved {} into {}", c.name, dir.display());
        }
    }
}

/// Windows `canonicalize` returns "\\\\?\\C:\\..." paths, while the clip list uses
/// "C:\\...". Everything that stores or compares clip paths uses the plain form.
fn plain(p: &str) -> String {
    match p.strip_prefix(r"\\?\") {
        // \\?\UNC\server\share → \\server\share: Explorer and other programs
        // don't understand the long form of a network path.
        Some(rest) if rest.get(..4).is_some_and(|u| u.eq_ignore_ascii_case("UNC\\")) => format!(r"\\{}", &rest[4..]),
        Some(rest) => rest.to_string(),
        None => p.to_string(),
    }
}

/// One spelling per file for comparing clip paths: the real location (through
/// junctions/links), plain form, and on Windows case-insensitive. Starred clips
/// are stored and looked up by this key, so a clips folder behind a junction or
/// a differently cased path still finds them. A file that is gone (just moved) keeps
/// the key it had, through its folder; the plain path when that is gone too.
pub fn fav_key(p: &str) -> String {
    let gone = || { let p = Path::new(p); Some(fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?)) };
    let k = fs::canonicalize(p).ok().or_else(gone).map(|c| plain(&c.to_string_lossy())).unwrap_or_else(|| plain(p));
    if cfg!(windows) { k.to_lowercase() } else { k }
}

/// A clip path from the UI, only if it really is a file inside the clips folder.
pub fn checked(clips_dir: &Path, path: &str) -> Result<PathBuf, String> {
    let dir = fs::canonicalize(clips_dir).map_err(|e| e.to_string())?;
    let p = fs::canonicalize(path).map_err(|_| crate::i18n::t("That clip no longer exists"))?;
    let inside = p.parent() == Some(dir.as_path()) || p.parent().and_then(|d| d.parent()) == Some(dir.as_path());
    if !inside || !p.is_file() {
        return Err(crate::i18n::t("Not a clip in the clips folder"));
    }
    Ok(PathBuf::from(plain(&p.to_string_lossy())))
}

/// Like `checked`, for a clip in any of Clipper's folders.
pub fn checked_in(dirs: &[PathBuf], path: &str) -> Result<PathBuf, String> {
    let mut err = crate::i18n::t("Not a clip in the clips folder");
    for d in dirs {
        match checked(d, path) {
            Ok(p) => return Ok(p),
            Err(e) => err = e,
        }
    }
    Err(err)
}

/// The clips of several folders together.
pub fn list_all(dirs: &[PathBuf]) -> Vec<ClipInfo> {
    dirs.iter().flat_map(|d| list(d)).collect()
}

pub fn trash(p: &Path) -> Result<(), String> {
    trash::delete(p).map_err(|e| e.to_string())
}

/// Held while a game folder is created and filled, and while an empty one is
/// removed: a new clip never lands in a folder that is being deleted.
static FOLDERS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Comparable spelling of a folder: real location, plain form, case-insensitive on Windows.
fn dir_key(d: &Path) -> Option<String> {
    let k = plain(&fs::canonicalize(d).ok()?.to_string_lossy());
    Some(if cfg!(windows) { k.to_lowercase() } else { k })
}

/// The clips folders as `dir_key`s, worked out once for many removals.
pub fn root_keys(dirs: &[PathBuf]) -> Vec<String> {
    dirs.iter().filter_map(|d| dir_key(d)).collect()
}

/// Remove `dir` when nothing is left in it (a lone desktop.ini counts as nothing).
fn remove_if_empty(dir: &Path) -> bool {
    let left: Vec<_> = match fs::read_dir(dir) {
        Ok(r) => r.flatten().map(|e| e.file_name()).collect(),
        Err(e) => {
            crate::clog!("could not look into {}: {e}", dir.display());
            return false;
        }
    };
    if left.len() == 1 && left[0] == "desktop.ini" {
        // Explorer marks a folder with a desktop.ini read-only, which can block removing it.
        if let Ok(m) = fs::metadata(dir) {
            let mut perm = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(dir, perm);
        }
        let _ = fs::remove_file(dir.join("desktop.ini"));
    } else if !left.is_empty() {
        return false;
    }
    match fs::remove_dir(dir) {
        Ok(()) => {
            crate::clog!("removed empty folder: {}", dir.display());
            true
        }
        Err(e) => {
            crate::clog!("could not remove empty folder {}: {e}", dir.display());
            false
        }
    }
}

/// After a clip is gone: remove its game folder when that is now empty, so
/// Explorer doesn't keep showing empty "Chrome"/"Obsidian" folders. Only a
/// folder directly inside one of `roots` (Clipper's own clips folders, see
/// `root_keys`), never a root itself.
pub fn remove_empty_folder(clip: &Path, roots: &[String]) {
    let Some(parent) = clip.parent() else { return };
    let _lock = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    let (Some(folder), Some(up)) = (dir_key(parent), parent.parent().and_then(dir_key)) else { return };
    if roots.contains(&folder) || !roots.contains(&up) {
        return;
    }
    remove_if_empty(parent);
}

/// The address other programs open: "#" and "%" in a name mean something else there.
#[cfg(not(windows))]
fn file_uri(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().iter().fold("file://".to_string(), |mut s, &b| {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char) } else { s += &format!("%{b:02X}") }
        s
    })
}

/// The files that were copied in Explorer or another file manager; none when the clipboard holds something else.
pub fn copied_files() -> Vec<PathBuf> {
    #[cfg(windows)]
    let out = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Clipboard -Format FileDropList | ForEach-Object { $_.FullName }"])
            .creation_flags(crate::NO_WINDOW).output()
    };
    #[cfg(not(windows))]
    let out = std::process::Command::new("wl-paste").args(["--no-newline", "--type", "text/uri-list"]).output();
    let Ok(out) = out.map_err(|e| crate::clog!("ERROR paste: {e}")) else { return vec![] };
    String::from_utf8_lossy(&out.stdout).trim_start_matches('\u{feff}').lines().map(str::trim).filter_map(copied_path).collect()
}

#[cfg(windows)]
fn copied_path(line: &str) -> Option<PathBuf> { (!line.is_empty()).then(|| PathBuf::from(line)) }
#[cfg(not(windows))]
fn copied_path(line: &str) -> Option<PathBuf> { crate::media::decode(line.strip_prefix("file://")?) }

/// Put the file itself on the clipboard (paste into Discord / Explorer).
pub fn copy_file(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use crate::NO_WINDOW;
        // The path goes in as an environment variable: PowerShell also ends a '…'
        // string at typographic quotes (’), which clip and folder names can hold.
        let ok = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", "Set-Clipboard -LiteralPath $env:CLIPPER_FILE"])
            .env("CLIPPER_FILE", p)
            .creation_flags(NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok { Ok(()) } else { Err(crate::i18n::t("Copy failed")) }
    }
    #[cfg(not(windows))]
    {
        let uri = file_uri(p);
        let ok = std::process::Command::new("wl-copy")
            .args(["--type", "text/uri-list", &uri])
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if ok { Ok(()) } else { Err(crate::i18n::t("Copy failed")) }
    }
}

pub fn reveal(p: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        // explorer parses its own command line: /select,"C:\path with spaces.mp4"
        // must not be wrapped in quotes as a whole (that opens Documents).
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(p.parent().unwrap_or(p))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Rename a clip in place (same folder, same extension). Returns the new path.
pub fn rename(p: &Path, new_name: &str) -> Result<PathBuf, String> {
    // Trailing dots/spaces are dropped by Windows; a ".part" ending would make
    // the library treat the clip as a file still being written (and hide it).
    let mut name = sanitize(new_name);
    loop {
        let t = name.trim_end_matches(['.', ' ']).to_string();
        let t = if t.to_lowercase().ends_with(".part") { t[..t.len() - 5].to_string() } else { t };
        if t == name { break; }
        name = t;
    }
    if name.is_empty() {
        return Err(crate::i18n::t("Type a name for the clip"));
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let dst = p.with_file_name(format!("{name}.{ext}"));
    if dst == p {
        return Ok(dst);
    }
    // Only the case changes: fine where that is the same file (Windows), but on a
    // case-sensitive drive "Goal.mp4" can be another clip that rename would replace.
    let same_file = |a: &Path, b: &Path| matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y);
    if dst.exists() && !same_file(p, &dst) {
        return Err(crate::i18n::t("A clip with that name already exists"));
    }
    fs::rename(p, &dst).map_err(|e| e.to_string())?;
    Ok(dst)
}

/// Starred clips, stored as paths in <data>/favorites.json.
pub struct Favorites(PathBuf);

/// Serializes favorites.json read-modify-writes (stars and renames run on
/// different blocking threads; two at once would lose one change).
static FAV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Favorites {
    pub fn new(data_dir: &Path) -> Self {
        Self(data_dir.join("favorites.json"))
    }
    /// To show; what changes or deletes something uses `read`.
    pub fn load(&self) -> Vec<String> {
        crate::inbox::read_kept::<Vec<String>>(&self.0).unwrap_or_default().iter().map(|p| fav_key(p)).collect()
    }
    /// Err: which clips have a star isn't known now. Needs FAV_LOCK.
    fn read(&self) -> std::io::Result<Vec<String>> {
        use std::io::ErrorKind::{InvalidData, NotFound, UnexpectedEof};
        let v: Vec<String> = match crate::inbox::read_kept(&self.0) {
            // Damaged, and so is its copy: a new list. The clips from before it stay (`lost`).
            Err(e) if matches!(e.kind(), InvalidData | NotFound | UnexpectedEof) => { fs::rename(&self.0, self.0.with_extension("lost.json"))?; vec![] }
            r => r?,
        };
        // Keys (see fav_key); older files hold paths in other spellings.
        Ok(v.iter().map(|p| fav_key(p)).collect())
    }
    /// Until when the stars were lost for good (seconds since 1970): a clip from before may have had one.
    fn lost(&self) -> u64 {
        fs::metadata(self.0.with_extension("lost.json")).and_then(|m| m.modified()).ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
    }
    fn save(&self, v: &[String]) -> Result<(), String> {
        crate::inbox::save_kept(&self.0, &v).map_err(|e| e.to_string())
    }
    pub fn set(&self, path: &str, on: bool) -> Result<(), String> {
        let _g = FAV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let key = fav_key(path);
        let mut v = self.read().map_err(|e| e.to_string())?;
        v.retain(|p| *p != key);
        if on {
            v.push(key);
        }
        self.save(&v)
    }
    /// After a rename: `from_key` is fav_key of the old path, taken before the rename.
    pub fn moved(&self, from_key: &str, to: &str) {
        let _g = FAV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut v) = self.read() else { return };
        if let Some(p) = v.iter_mut().find(|p| *p == from_key) {
            *p = fav_key(to);
            let _ = self.save(&v);
        }
    }
    /// After moving many files: (fav_key of the old path, new path).
    pub fn moved_many(&self, moves: &[(String, PathBuf)]) {
        let _g = FAV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut v) = self.read() else { return };
        let mut changed = false;
        for (from_key, to) in moves {
            if let Some(p) = v.iter_mut().find(|p| *p == from_key) {
                *p = fav_key(&to.to_string_lossy());
                changed = true;
            }
        }
        if changed {
            let _ = self.save(&v);
        }
    }
    /// Is this clip (path as listed) starred? `favs` comes from load().
    pub fn has(favs: &[String], path: &str) -> bool {
        favs.contains(&fav_key(path))
    }
}

/// Original recording times of edited clips (edits and combined clips),
/// by fav_key, in <data>/recorded.json. Originals aren't listed:
/// their own file time is the recording time.
pub struct Recorded(PathBuf);

static REC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Recorded {
    pub fn new(data_dir: &Path) -> Self {
        Self(data_dir.join("recorded.json"))
    }
    pub fn load(&self) -> std::collections::HashMap<String, u64> {
        self.read().unwrap_or_default()
    }
    fn read(&self) -> std::io::Result<std::collections::HashMap<String, u64>> {
        let m: std::collections::HashMap<String, u64> = crate::inbox::read_kept(&self.0)?;
        // Keys from before 0.6.4 may hold the long form of a network path.
        Ok(m.into_iter().map(|(k, v)| (plain(&k), v)).collect())
    }
    fn save(&self, m: &std::collections::HashMap<String, u64>) {
        if let Err(e) = crate::inbox::save_kept(&self.0, m) {
            crate::clog!("ERROR could not write {}: {e}", self.0.display());
        }
    }
    /// Recording time of an existing clip: stored for edits, else its file time.
    pub fn of(&self, path: &Path) -> u64 {
        let key = fav_key(&path.to_string_lossy());
        self.load().get(&key).copied().unwrap_or_else(|| {
            fs::metadata(path).and_then(|m| m.modified()).ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
        })
    }
    /// A new file made from footage recorded at `when`.
    pub fn set(&self, path: &Path, when: u64) {
        let _g = REC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut m) = self.read() else { return };
        // Drop entries of files that are gone (deleted clips), but only where
        // the folder can be reached: a clip on an unplugged drive or an offline
        // network folder keeps its entry.
        m.retain(|k, _| { let p = Path::new(k); p.exists() || !p.parent().is_some_and(|d| d.is_dir()) });
        m.insert(fav_key(&path.to_string_lossy()), when);
        self.save(&m);
    }
    /// After moving files: (fav_key of the old path, new path). Their cameras come along, and the videos they are in.
    pub fn moved_many(&self, moves: &[(String, PathBuf)]) {
        if let Some(d) = self.0.parent() {
            crate::camera::Cams::new(d).moved_many(moves);
            crate::project::moved_many(d, moves);
        }
        let _g = REC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut m) = self.read() else { return };
        let mut changed = false;
        for (from_key, to) in moves {
            if let Some(t) = m.remove(from_key) {
                m.insert(fav_key(&to.to_string_lossy()), t);
                changed = true;
            }
        }
        if changed {
            self.save(&m);
        }
    }
    /// Fill `recorded`/`edited` of listed clips.
    pub fn apply(&self, clips: &mut [ClipInfo]) {
        let m = self.load();
        for c in clips {
            match m.get(&fav_key(&c.path)) {
                Some(&t) => { c.recorded = t; c.edited = true; }
                None => c.recorded = c.modified,
            }
        }
    }
}

/// Where the big editor puts finished videos of someone who isn't the group's editor.
pub const VIDEOS: &str = "Videos";

/// Storage limit: delete the oldest clips (never starred ones, nor finished videos) until
/// Clipper's folders together are under `limit_gb`. Returns how many were deleted.
/// `keep`: fav_keys of clips that must stay (the clip open in the editor, the
/// clips just combined): the new file must never cost the user its source.
pub fn enforce_limit(dirs: &[PathBuf], limit_gb: f64, favorites: &Favorites, keep: &[String]) -> usize {
    // Only folders that are Clipper's own: never delete someone's other videos.
    let ours: Vec<PathBuf> = dirs.iter().filter(|d| is_ours(d)).cloned().collect();
    if limit_gb <= 0.0 || ours.is_empty() {
        return 0;
    }
    let limit = (limit_gb * 1e9) as u64;
    let mut all = list_all(&ours);
    // Finished videos stay, so they don't count either: they would push out every clip.
    all.retain(|c| c.folder != VIDEOS);
    let mut total: u64 = all.iter().map(|c| c.size).sum();
    all.sort_by_key(|c| c.modified); // oldest first
    let roots = root_keys(&ours);
    // Never a clip that was just made: when starred clips alone are over the
    // limit, the new clip would otherwise be deleted the moment it is saved.
    let recent = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).saturating_sub(600);
    let mut n = 0;
    for c in all {
        if total <= limit {
            break;
        }
        if c.modified >= recent || keep.contains(&fav_key(&c.path)) {
            continue;
        }
        // The star is checked and the file deleted under the favorites lock, so
        // a clip starred while this runs is never deleted.
        let _g = FAV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        match favorites.read() {
            Ok(favs) if Favorites::has(&favs, &c.path) || c.modified <= favorites.lost() => continue,
            Ok(_) => {}
            Err(e) => {
                crate::log::once("limit stars", &format!("ERROR storage limit: the stars can't be read ({e}); nothing is deleted"));
                break;
            }
        }
        if fs::remove_file(&c.path).is_ok() {
            remove_empty_folder(Path::new(&c.path), &roots);
            total = total.saturating_sub(c.size);
            n += 1;
            crate::clog!("storage limit: deleted {}", c.path);
        }
    }
    n
}

#[cfg(test)]
mod plain_tests {
    #[cfg(unix)]
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_moved_file_keeps_its_key() {
        let d = crate::testutil::TempDir::new("gone-key");
        fs::create_dir(d.join("real")).unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("link")).unwrap();
        let p = d.join("link/a.mp4");
        fs::write(&p, b"x").unwrap();
        let before = fav_key(&p.to_string_lossy());
        fs::remove_file(&p).unwrap();
        assert_eq!(fav_key(&p.to_string_lossy()), before);
    }

    #[test]
    fn strips_verbatim_prefix() {
        assert_eq!(super::plain(r"\\?\C:\Users\a\Videos\Clipper\x.mp4"), r"C:\Users\a\Videos\Clipper\x.mp4");
        assert_eq!(super::plain(r"C:\x.mp4"), r"C:\x.mp4");
        assert_eq!(super::plain(r"\\?\UNC\server\x.mp4"), r"\\server\x.mp4");
        assert_eq!(super::plain(r"\\?\unc\server\x.mp4"), r"\\server\x.mp4");
        assert_eq!(super::plain("/home/a/x.mp4"), "/home/a/x.mp4");
    }

    #[cfg(not(windows))]
    #[test]
    fn copied_names_survive() {
        assert_eq!(super::file_uri(std::path::Path::new("/a b/Clip #1 100% é.mp4")), "file:///a%20b/Clip%20%231%20100%25%20%C3%A9.mp4");
    }

    #[test]
    fn dot_names_stay_inside() {
        assert_eq!(super::sanitize(".."), "Clip");
        assert_eq!(super::sanitize(" . "), "Clip");
        assert_eq!(super::sanitize("..Game"), "..Game");
    }
}

#[cfg(test)]
mod fav_tests {
    /// A clip can come from someone else's PC: a size that runs over must not go round and round.
    #[test]
    fn a_made_up_mp4_has_no_length() {
        let d = crate::testutil::TempDir::new("mp4-bad");
        let p = d.join("x.mp4");
        for size in [u64::MAX, u64::MAX - 15, u64::MAX - 23, 0, 15] {
            let mut b = vec![0, 0, 0, 8, b'f', b'r', b'e', b'e', 0, 0, 0, 16, b'f', b'r', b'e', b'e', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, b'f', b'r', b'e', b'e'];
            b.extend(size.to_be_bytes());
            std::fs::write(&p, b).unwrap();
            assert_eq!(super::mp4_duration(&p), None, "{size}");
        }
    }

    #[test]
    fn a_damaged_list_never_costs_a_starred_clip() {
        let d = crate::testutil::TempDir::new("fav-damaged");
        super::mark(&d).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let (a, b) = (d.join("a.mp4"), d.join("b.mp4"));
        for f in [&a, &b] {
            std::fs::write(f, b"x").unwrap();
            std::fs::File::options().append(true).open(f).unwrap().set_modified(old).unwrap();
        }
        let (favs, list) = (super::Favorites::new(&d), d.join("favorites.json"));
        let limit = || super::enforce_limit(&[d.to_path_buf()], 0.000_000_000_1, &favs, &[]);
        // Damaged without a copy: which clips have a star isn't known, so those of then stay.
        std::fs::write(&list, "").unwrap();
        assert_eq!(limit(), 0);
        favs.set("/new.mp4", true).unwrap();
        assert_eq!(limit(), 0, "also when there is a new list");
        std::fs::remove_file(d.join("favorites.lost.json")).unwrap();
        // With a copy: its stars count.
        favs.set(&a.to_string_lossy(), true).unwrap();
        favs.set("/elsewhere.mp4", true).unwrap();
        std::fs::write(&list, "[\"/c").unwrap();
        assert_eq!(limit(), 1);
        assert!(a.exists() && !b.exists());
        favs.set("/new.mp4", true).unwrap();
        assert!(super::Favorites::has(&favs.load(), &a.to_string_lossy()));
    }

    #[cfg(unix)]
    #[test]
    fn star_found_through_a_link() {
        let base = std::env::temp_dir().join(format!("clipper-fav-{}", std::process::id()));
        let real = base.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("a.mp4"), b"x").unwrap();
        let link = base.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let favs = super::Favorites::new(&base);
        // Starred through the real path (what checked() returns)...
        favs.set(&real.join("a.mp4").to_string_lossy(), true).unwrap();
        // ...found through the link path (what the clip list shows).
        let loaded = favs.load();
        assert!(super::Favorites::has(&loaded, &link.join("a.mp4").to_string_lossy()));
        // And the storage limit keeps it (in a folder that is Clipper's).
        super::mark(&real).unwrap();
        std::fs::write(real.join("b.mp4"), b"y").unwrap();
        // A clip that was just made is never deleted, even over the limit.
        assert_eq!(super::enforce_limit(&[link.clone()], 0.000_000_000_1, &favs, &[]), 0, "a fresh clip stays");
        assert!(real.join("b.mp4").exists());
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().append(true).open(real.join("b.mp4")).unwrap().set_modified(old).unwrap();
        assert_eq!(super::enforce_limit(&[link.clone()], 0.000_000_000_1, &favs, &[]), 1, "the unstarred one goes");
        assert!(!real.join("b.mp4").exists());
        assert!(real.join("a.mp4").exists());
        assert_eq!(super::target_for(&base), base.join("Clipper"), "a folder with other things in it");
        assert!(super::looks_like_clips(&real));
        std::fs::write(base.join("notes.txt"), b"x").unwrap();
        assert!(!super::looks_like_clips(&base));
        assert_eq!(super::target_for(&base.join("new")), base.join("new"));
        std::fs::remove_dir_all(base).unwrap();
    }
}

#[cfg(test)]
mod stale_part_tests {
    #[test]
    fn removes_only_clippers_own_part_files() {
        let base = std::env::temp_dir().join(format!("clipper-parts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Game")).unwrap();
        std::fs::write(base.join(super::MARKER), b"").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        let mk = |name: &str| {
            let p = base.join("Game").join(name);
            std::fs::write(&p, b"x").unwrap();
            std::fs::File::options().append(true).open(&p).unwrap().set_modified(old).unwrap();
            p
        };
        let left = mk("clip.part.mp4");
        let frame = mk("clip.1.part.png");
        let user = mk("Finals.part.2.mp4");
        assert_eq!(super::remove_stale_parts(&[base.clone()]), 2);
        assert!(!left.exists() && !frame.exists());
        assert!(user.exists(), "a clip the user named \"Finals.part.2\" must stay");
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod move_tests {
    #[test]
    fn rename_never_makes_a_part_file() {
        let base = std::env::temp_dir().join(format!("clipper-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let a = base.join("a.mp4");
        std::fs::write(&a, b"x").unwrap();
        let b = super::rename(&a, "funny.part").unwrap();
        assert_eq!(b.file_name().unwrap(), "funny.mp4");
        let c = super::rename(&b, "Part 2.PART. ").unwrap();
        assert_eq!(c.file_name().unwrap(), "Part 2.mp4");
        assert!(super::rename(&c, ".part").is_err());
        assert_eq!(super::part_name(std::path::Path::new("/x/y.mp4")), std::path::PathBuf::from("/x/y.part.mp4"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn moves_clips_and_stars() {
        let base = std::env::temp_dir().join(format!("clipper-move-{}", std::process::id()));
        let (from, to, data) = (base.join("a"), base.join("b"), base.join("data"));
        for d in [from.join("Game"), from.join(".incoming"), to.join("Game"), data.clone()] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(from.join("Game/x.mp4"), "1").unwrap();
        std::fs::write(to.join("Game/x.mp4"), "old").unwrap();
        std::fs::write(from.join("y.png"), "2").unwrap();
        std::fs::write(from.join(".incoming/busy.mp4"), "3").unwrap();
        let favs = super::Favorites::new(&data);
        favs.set(&from.join("Game/x.mp4").to_string_lossy(), true).unwrap();
        assert_eq!(super::move_all(&from, &to, &favs, &super::Recorded::new(&data)), (0, 0), "not marked: not ours");
        super::mark(&from).unwrap();
        assert_eq!(super::move_all(&from, &to, &favs, &super::Recorded::new(&data)), (2, 0));
        assert_eq!(std::fs::read_to_string(to.join("Game/x (2).mp4")).unwrap(), "1");
        assert!(to.join("y.png").exists() && !from.join("Game").exists());
        assert!(from.join(".incoming/busy.mp4").exists());
        assert!(super::Favorites::has(&favs.load(), &to.join("Game/x (2).mp4").to_string_lossy()));
        assert_eq!(super::target_for(&base), base.join("Clipper"), "a folder with other things in it");
        assert_eq!(super::target_for(&base.join("new")), base.join("new"));
        std::fs::remove_dir_all(base).unwrap();
    }
}

#[cfg(test)]
mod empty_folder_tests {
    use super::*;

    #[test]
    fn removes_only_empty_game_folders() {
        let root = std::env::temp_dir().join(format!("clipper-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (game, busy) = (root.join("Chrome"), root.join("Rocket League"));
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&busy).unwrap();
        fs::write(game.join("desktop.ini"), "").unwrap();
        fs::write(busy.join("other.mp4"), "x").unwrap();
        let roots = root_keys(&[root.clone()]);

        remove_empty_folder(&game.join("Chrome 1.mp4"), &roots); // only desktop.ini left
        assert!(!game.exists());
        remove_empty_folder(&busy.join("gone.mp4"), &roots); // still has a clip
        assert!(busy.exists());
        remove_empty_folder(&root.join("loose.mp4"), &roots); // the clips folder itself stays
        assert!(root.exists());
        // A folder that isn't one of the roots is never touched.
        let other = root.join("Rocket League").join("Sub");
        fs::create_dir_all(&other).unwrap();
        remove_empty_folder(&other.join("x.mp4"), &roots);
        assert!(other.exists());
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod desktop_folder_tests {
    use super::*;

    #[test]
    fn old_screen_folders_become_desktop() {
        let root = std::env::temp_dir().join(format!("clipper-desktop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (old, rec) = (root.join("Screen"), root.join("Screen recording"));
        let rec2 = root.join("Desktop recording");
        fs::create_dir_all(&rec2).unwrap();
        fs::write(rec2.join("Desktop recording 3.mp4"), "y").unwrap();
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&rec).unwrap();
        fs::create_dir_all(root.join("Desktop")).unwrap();
        fs::write(root.join("Desktop").join("Desktop 1.mp4"), "new").unwrap();
        fs::write(old.join("Screen 1.mp4"), "old").unwrap();
        fs::write(old.join("desktop.ini"), "").unwrap();
        fs::write(rec.join("Screen recording 2.mp4"), "x").unwrap();
        // Not Clipper's folder: nothing happens.
        assert!(rename_old_desktop_folders(&root).is_empty());
        mark(&root).unwrap();

        let moves = rename_old_desktop_folders(&root);
        assert_eq!(moves.len(), 3);
        assert!(!old.exists() && !rec.exists() && !rec2.exists());
        // A name already in use gets a free one; the new clip stays as it was.
        assert_eq!(fs::read_to_string(root.join("Desktop").join("Desktop 1.mp4")).unwrap(), "new");
        assert!(moves.iter().any(|(_, p)| p.parent() == Some(&root.join("Desktop")) && p != &root.join("Desktop").join("Desktop 1.mp4")));
        assert!(root.join("Recordings").join("Desktop recording 2.mp4").is_file());
        assert!(root.join("Recordings").join("Desktop recording 3.mp4").is_file());
        // A 0.5.20 recording gets "recording" in its name; others stay as they are.
        let r = root.join("Recordings");
        fs::write(r.join("Cyberpunk 2077 2026-12-14 10-00-00.mp4"), "z").unwrap();
        fs::write(r.join("My best run.mp4"), "z").unwrap();
        assert_eq!(name_recordings(&root).len(), 1);
        assert!(r.join("Cyberpunk 2077 recording 2026-12-14 10-00-00.mp4").is_file());
        assert!(r.join("My best run.mp4").is_file());
        assert!(name_recordings(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod duration_tests {
    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn reads_the_length_from_mvhd_behind_the_video() {
        let d = crate::testutil::TempDir::new("mp4dur");
        // version 0: flags, created, modified, timescale 1000, duration 45 500
        let mut mvhd = vec![0u8; 12];
        mvhd.extend_from_slice(&1000u32.to_be_bytes());
        mvhd.extend_from_slice(&45_500u32.to_be_bytes());
        mvhd.extend_from_slice(&[0u8; 80]);
        let mut file = mp4_box(b"ftyp", b"isom\0\0\0\0");
        file.extend(mp4_box(b"mdat", &vec![7u8; 5000]));
        file.extend(mp4_box(b"moov", &[mp4_box(b"udta", b"x"), mp4_box(b"mvhd", &mvhd)].concat()));
        let p = d.join("clip.mp4");
        std::fs::write(&p, &file).unwrap();
        assert_eq!(super::mp4_duration(&p), Some(45.5));
        // Still being written (no moov yet): unknown, not a guess.
        std::fs::write(&p, &file[..3000]).unwrap();
        assert_eq!(super::mp4_duration(&p), None);
    }
}
