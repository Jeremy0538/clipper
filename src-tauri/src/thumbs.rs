//! Still pictures for the library cards. A card used to be a live <video>
//! each: switching filters threw them away and loaded them again, and many
//! video players starting at once could crash the page (WebView2). A picture
//! is made once per clip version with ffmpeg and kept in `<data>/thumbs`.

use crate::tools::{command, Tools};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// At most two ffmpeg runs at a time: a library full of new clips mustn't
/// start dozens at once.
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
const LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Cache name for this version of the file: path, size and modified time, so
/// an edited or replaced clip gets a new picture.
pub fn key(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let m = std::fs::metadata(path).ok()?;
    let modified = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let k = format!("{}|{}|{}", path.to_string_lossy(), m.len(), modified);
    Some(Sha256::digest(k.as_bytes()).iter().take(10).map(|b| format!("{b:02x}")).collect())
}

/// A finished picture from the cache and its length, if that is known.
fn cached(dir: &Path, key: &str) -> Option<(String, Option<f64>)> {
    let jpg = dir.join(format!("{key}.jpg"));
    let dur = std::fs::read_to_string(dir.join(format!("{key}.dur"))).ok().and_then(|t| t.trim().parse().ok());
    jpg.exists().then(|| (jpg.to_string_lossy().into_owned(), dur))
}

/// The picture (path of a JPEG) and the length in seconds of a clip.
pub async fn thumb(tools: &Tools, dir: &Path, path: &Path) -> Result<(String, f64)> {
    let Some(key) = key(path) else { bail!("the clip is gone") };
    if let Some((jpg, Some(d))) = cached(dir, &key) {
        return Ok((jpg, d));
    }
    let _slot = SLOTS.acquire().await?;
    match cached(dir, &key) {
        Some((jpg, Some(d))) => return Ok((jpg, d)), // made while waiting
        // A picture whose length wasn't known (failed probe): only ask ffprobe again.
        Some((jpg, None)) => {
            let d = duration(tools, path).await;
            if let Some(d) = d {
                let _ = std::fs::write(dir.join(format!("{key}.dur")), format!("{d}"));
            }
            return Ok((jpg, d.unwrap_or(0.0)));
        }
        None => {}
    }
    std::fs::create_dir_all(dir)?;
    let dur = duration(tools, path).await;
    let jpg = dir.join(format!("{key}.jpg"));
    // Its own temporary name per run: two requests for one clip mustn't write the same file.
    static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!("{key}.{run}.tmp.jpg"));
    // One second in (past a black first frame), the start for very short clips.
    let at = if dur.unwrap_or(0.0) > 2.0 { 1.0 } else { 0.0 };
    // HDR clips are tone-mapped, or the picture comes out grey.
    let vf = format!("{}scale=480:-2", crate::editor::to_sdr(crate::editor::is_hdr(tools, path).await));
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-ss", &format!("{at}"), "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-frames:v", "1", "-vf", &vf, "-q:v", "5", "-f", "image2"])
        .arg(&tmp);
    // A damaged or stalled file mustn't hold a slot for good: give up after 20 s
    // (the command is kill_on_drop, so ffmpeg stops with it).
    let Ok(out) = tokio::time::timeout(LIMIT, c.stdin(Stdio::null()).output()).await else {
        let _ = std::fs::remove_file(&tmp);
        bail!("ffmpeg took too long");
    };
    let out = out?;
    if !out.status.success() || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        bail!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("no picture"));
    }
    if let Err(e) = std::fs::rename(&tmp, &jpg) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    // Only a real length is kept: after a failed probe the next request tries again.
    if let Some(d) = dur {
        // The picture is in place: a failed write only means the length is probed again later.
        let _ = std::fs::write(dir.join(format!("{key}.dur")), format!("{d}"));
    }
    Ok((jpg.to_string_lossy().into_owned(), dur.unwrap_or(0.0)))
}

async fn duration(tools: &Tools, path: &Path) -> Option<f64> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
        .arg(path)
        .stdin(Stdio::null());
    let out = tokio::time::timeout(LIMIT, c.output()).await.ok()?.ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Keeps the cache small: the newest `keep` pictures stay (old clip versions
/// and deleted clips drop out over time).
pub fn prune(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let (tmps, files): (Vec<_>, Vec<_>) = rd.flatten().partition(|e| e.file_name().to_string_lossy().ends_with(".tmp.jpg"));
    // Left by a run that was cut off: at start nothing is being made yet.
    for e in tmps {
        let _ = std::fs::remove_file(e.path());
    }
    let mut jpgs: Vec<(std::time::SystemTime, PathBuf)> = files
        .into_iter()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jpg"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if jpgs.len() <= keep {
        return;
    }
    jpgs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in jpgs.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p.with_extension("dur"));
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_keeps_the_newest() {
        let d = std::env::temp_dir().join(format!("clipper-thumbs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..5 {
            std::fs::write(d.join(format!("{i}.jpg")), b"x").unwrap();
            std::fs::write(d.join(format!("{i}.dur")), b"1").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::write(d.join("9.7.tmp.jpg"), b"x").unwrap();
        prune(&d, 2);
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["3.dur", "3.jpg", "4.dur", "4.jpg"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn key_changes_with_the_file() {
        let f = std::env::temp_dir().join(format!("clipper-thumbkey-{}.mp4", std::process::id()));
        std::fs::write(&f, b"one").unwrap();
        let a = key(&f).unwrap();
        std::fs::write(&f, b"longer").unwrap();
        assert_ne!(a, key(&f).unwrap());
        let _ = std::fs::remove_file(&f);
        assert!(key(&f).is_none());
    }
}
