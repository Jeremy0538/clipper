//! Clip editor backend: inspect a clip, split out its audio tracks for the
//! preview, and export a trimmed / re-mixed copy.
//!
//! Track layout: a:0 = Mix (what players play), a:1.. = sources (Game, Discord,
//! Mic). Export rebuilds Mix from the sources at the chosen volumes and keeps the
//! sources themselves untouched, so an edited clip can be edited again. Silent
//! sources (Discord without a call) are left out.

use crate::tools::{command, Tools};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::io::{AsyncBufReadExt, BufReader};

const LAYOUT: [&str; 4] = ["Mix", "Game", "Discord", "Mic"];
/// A source this quiet (dB peak) counts as silent.
const SILENT_DB: f64 = -80.0;

#[derive(Serialize, Clone, Debug)]
pub struct Track {
    /// Audio stream number (a:N).
    pub index: usize,
    pub name: String,
    /// Extracted copy for the preview player.
    pub file: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct ClipInfo {
    pub path: String,
    pub name: String,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    /// Frames per second (for frame-by-frame stepping).
    pub fps: f64,
    /// Sources with their own volume (for a single-track clip: that one track).
    pub sources: Vec<Track>,
    /// Small keyframe images for instant scrubbing: (time in s, file).
    pub thumbs: Vec<(f64, String)>,
    /// Container start time (keyframe times are relative to it).
    pub start: f64,
    /// This clip's own temp folder (tracks + scrub images).
    pub cache: String,
    /// Fades the file already has (s, 0 = none), from the tag an export writes:
    /// a kept faded end is never faded a second time.
    pub fade_in: f64,
    pub fade_out: f64,
    /// HDR video (PQ): pictures and SDR copies are tone-mapped, and an
    /// edit keeps it HDR (AV1) when the graphics card can.
    pub hdr: bool,
}

/// HDR → normal (SDR, Rec. 709) colours, for pictures and copies meant to play
/// everywhere (Discord). Without it an HDR clip looks grey and washed out. The
/// input is given (PQ, BT.2020, as OBS records HDR): zscale stops with "no path
/// between colorspaces" when a file's own colour tags are missing.
pub const TONEMAP: &str = "zscale=tin=smpte2084:min=bt2020nc:pin=bt2020:rin=tv:t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p";

/// `TONEMAP,` for an HDR clip, nothing otherwise: put in front of a picture's filter chain.
pub fn to_sdr(hdr: bool) -> String {
    if hdr { format!("{TONEMAP},") } else { String::new() }
}

/// PQ only: what Clipper records (and TONEMAP expects). HLG files stay as they are.
fn hdr_transfer(t: &str) -> bool {
    t == "smpte2084"
}

/// Whether the clip is HDR (for callers without a ClipInfo).
pub async fn is_hdr(tools: &Tools, path: &Path) -> bool {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=color_transfer", "-of", "default=nw=1:nk=1"]).arg(path);
    run(c).await.is_ok_and(|o| hdr_transfer(String::from_utf8_lossy(&o.stdout).trim()))
}

/// The file's own record of its fades, in its "comment" tag, so it travels
/// with the file (moves, renames, copies).
const FADES_TAG: &str = "Clipper fades:";
fn fades_comment(fin: f64, fout: f64) -> String {
    format!("{FADES_TAG} in={fin:.3} out={fout:.3}")
}
/// (fade in, fade out) in seconds from a comment tag; (0, 0) without one.
pub fn parse_fades(comment: &str) -> (f64, f64) {
    let Some(rest) = comment.trim().strip_prefix(FADES_TAG) else { return (0.0, 0.0) };
    let val = |k: &str| rest.split_whitespace().find_map(|w| w.strip_prefix(k)).and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
    (val("in="), val("out="))
}
/// The fades recorded in a file (for combining clips).
async fn file_fades(tools: &Tools, path: &Path) -> (f64, f64) {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-show_entries", "format_tags=comment", "-of", "default=nw=1:nk=1"]).arg(path);
    match run(c).await { Ok(out) => parse_fades(&String::from_utf8_lossy(&out.stdout)), Err(_) => (0.0, 0.0) }
}

/// One small image per keyframe (≈ every second). Only keyframes are decoded,
/// so this takes a few seconds even for a 5-minute 1440p clip.
pub async fn keyframe_thumbs(tools: &Tools, path: &Path, cache: &Path, start: f64, hdr: bool) -> Vec<(f64, String)> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "info", "-hwaccel", "auto", "-skip_frame", "nokey", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-vf", &format!("{}scale=640:-2,showinfo", to_sdr(hdr)), "-fps_mode", "passthrough", "-q:v", "7"])
        .arg(cache.join("k%05d.jpg"));
    let Ok(out) = c.stdin(Stdio::null()).output().await else { return vec![] };
    let log = String::from_utf8_lossy(&out.stderr);
    log.lines()
        .filter(|l| l.contains("Parsed_showinfo") && l.contains(" n:"))
        .filter_map(|l| l.split("pts_time:").nth(1)?.split_whitespace().next()?.parse::<f64>().ok())
        .enumerate()
        .map(|(i, t)| ((t - start).max(0.0), cache.join(format!("k{:05}.jpg", i + 1)).to_string_lossy().into_owned()))
        .filter(|(_, f)| Path::new(f).exists())
        .collect()
}

/// Up to 4 pictures a second (every frame decoded, small), made after the
/// keyframe pass: the filmstrip and the scrub images then follow the video
/// closely instead of jumping a second at a time. At most ~1200 pictures. Each one also big
/// (`s00001.jpg` next to `d00001.jpg`): that one fills the player while you drag along the timeline.
pub async fn dense_thumbs(tools: &Tools, path: &Path, cache: &Path, start: f64, duration: f64, hdr: bool) -> Vec<(f64, String)> {
    // About one per 1.5 pixels of the timeline: dragging shows only these (ui/editor.js).
    let rate = (900.0 / duration.max(1.0)).clamp(0.5, 30.0);
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "info"]);
    // On the processor when it has the cores: twice as fast as a video card's one decoder for a
    // big clip (3440x1440), and that decoder stays free to play the clip. Half the cores, for the rest.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores >= 8 { c.args(["-threads", &(cores / 2).min(12).to_string()]); } else { c.args(["-hwaccel", "auto"]); }
    c.arg("-i")
        .arg(path)
        .args(["-an", "-filter_complex", &format!("[0:v:0]fps={rate:.3},{}split[a][b];[a]scale=480:-2,showinfo[small];[b]scale='min(1600,iw)':-2[big]", to_sdr(hdr))])
        .args(["-map", "[small]", "-q:v", "8"]).arg(cache.join("d%05d.jpg"))
        .args(["-map", "[big]", "-q:v", "5"]).arg(cache.join("s%05d.jpg"));
    let Ok(out) = c.stdin(Stdio::null()).output().await else { return vec![] };
    if !out.status.success() { return vec![]; }
    let log = String::from_utf8_lossy(&out.stderr);
    log.lines()
        .filter(|l| l.contains("Parsed_showinfo") && l.contains(" n:"))
        .filter_map(|l| l.split("pts_time:").nth(1)?.split_whitespace().next()?.parse::<f64>().ok())
        .enumerate()
        .map(|(i, t)| ((t - start).max(0.0), cache.join(format!("d{:05}.jpg", i + 1)).to_string_lossy().into_owned()))
        .filter(|(_, f)| Path::new(f).exists())
        .collect()
}

/// Filmstrips kept in `<data>/editor-strips/<clip version>`: a clip opened again has its timeline at once.
const KEEP_STRIPS: usize = 20;
/// And together at most this many bytes (a clip is about 100 MB).
const KEEP_BYTES: u64 = 1_000_000_000;

/// The kept filmstrip of this version of the clip.
pub fn kept_strip(root: &Path, key: &str) -> Option<Vec<(f64, String)>> {
    let dir = root.join(key);
    let list: Vec<(f64, String)> = serde_json::from_slice(&std::fs::read(dir.join("strip.json")).ok()?).ok()?;
    // From before 0.10.0-test.9: without the big pictures, so made again.
    if !dir.join("s00001.jpg").is_file() { return None }
    // Used now: it goes last when old ones are removed.
    let _ = std::fs::File::options().append(true).open(dir.join("strip.json")).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    Some(list.into_iter().map(|(t, f)| (t, dir.join(f).to_string_lossy().into_owned())).collect())
}

/// Moves a finished filmstrip out of its work folder `made` and removes the oldest ones.
pub fn keep_strip(root: &Path, key: &str, made: &Path, list: &[(f64, String)]) -> Option<Vec<(f64, String)>> {
    let names: Vec<(f64, String)> = list.iter().filter_map(|(t, f)| Some((*t, Path::new(f).file_name()?.to_string_lossy().into_owned()))).collect();
    std::fs::write(made.join("strip.json"), serde_json::to_vec(&names).ok()?).ok()?;
    let _ = std::fs::remove_dir_all(root.join(key));
    std::fs::rename(made, root.join(key)).ok()?;
    let mut all: Vec<_> = std::fs::read_dir(root).ok()?.flatten()
        // Without a list: the work folder of a clip that was closed halfway.
        .map(|e| (std::fs::metadata(e.path().join("strip.json")).and_then(|m| m.modified()).ok(), e.path()))
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    let mut bytes = 0;
    for (i, (when, dir)) in all.iter().enumerate() {
        bytes += std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>();
        if i >= KEEP_STRIPS || when.is_none() || (i > 0 && bytes > KEEP_BYTES) { let _ = std::fs::remove_dir_all(dir); }
    }
    kept_strip(root, key)
}

#[derive(Default, Clone, Deserialize, Debug)]
pub struct ExportRequest {
    pub path: String,
    pub start: f64,
    pub end: f64,
    /// Volume per source, same order as `ClipInfo::sources` (1.0 = unchanged).
    pub volumes: Vec<f64>,
    /// Make the file fit in this many MB (e.g. Discord's upload limit):
    /// one Mix track, bitrate (and if needed resolution) chosen to fit.
    #[serde(default)]
    pub target_mb: Option<f64>,
    /// Parts to keep (absolute times, in order). Empty = `start..end`. More
    /// than one = the parts in between were cut out.
    #[serde(default)]
    pub keep: Vec<(f64, f64)>,
    /// Fade in and out (video and Mix), seconds. 0 = none.
    #[serde(default)]
    pub fade: f64,
    /// The clip's camera in the picture, here. None = not in the picture.
    #[serde(default)]
    pub camera: Option<crate::camera::Place>,
    /// Its file, filled in by the app.
    #[serde(skip)]
    pub cam: Option<crate::camera::Cam>,
}

/// The parts to keep: clamped to `start..end`, sorted, touching parts merged,
/// slivers under 0.1 s dropped.
pub fn keep_ranges(req: &ExportRequest, duration: f64) -> Vec<(f64, f64)> {
    let start = req.start.clamp(0.0, duration);
    let end = req.end.clamp((start + 0.2).min(duration), duration);
    let mut r: Vec<(f64, f64)> = if req.keep.is_empty() { vec![(start, end)] } else { req.keep.clone() };
    r = r.into_iter()
        .map(|(a, b)| (a.max(start), b.min(end)))
        .filter(|(a, b)| a.is_finite() && b.is_finite() && b - a >= 0.1)
        .collect();
    r.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<(f64, f64)> = vec![];
    for (a, b) in r {
        match out.last_mut() {
            Some(last) if a <= last.1 + 0.02 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Players and Discord play only the track marked "default". ffmpeg copies that mark from a
/// source track (Linux: Game, the first one gsr records) and a filtered Mix has none, so
/// 0.9.0's clips were sent without Discord and the microphone. The Mix is always the one.
pub const MIX_FIRST: [&str; 4] = ["-disposition:a", "0", "-disposition:a:0", "default"];

pub async fn run(mut c: tokio::process::Command) -> Result<std::process::Output> {
    let out = c.stdin(Stdio::null()).output().await?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", err.lines().rev().take(3).collect::<Vec<_>>().join(" | "));
    }
    Ok(out)
}

/// ffmpeg arguments that give the copy of `src` its track names: ffmpeg drops OBS's `name` tag, and
/// without names the editor guesses (the microphone became "Discord"). Never fails: no names then.
async fn keep_names(tools: &Tools, src: &Path) -> Vec<String> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index:stream_tags=name,title,handler_name", "-of", "json"]).arg(src);
    let Ok(out) = run(c).await else { return vec![] };
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    v["streams"].as_array().into_iter().flatten().enumerate()
        .filter_map(|(i, s)| Some((i, tag_name(&s["tags"])?)))
        .flat_map(|(i, n)| [format!("-metadata:s:a:{i}"), format!("title={n}"), format!("-metadata:s:a:{i}"), format!("handler_name={n}")])
        .collect()
}

/// Join files with the same streams into one, without re-encoding.
pub async fn join_copy(tools: &Tools, parts: &[PathBuf], out: &Path) -> Result<()> {
    let list = out.with_extension("txt");
    let text: String = parts
        .iter()
        .map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\\', "/").replace('\'', "'\\''")))
        .collect();
    std::fs::write(&list, text).context("could not write the join list")?;
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list)
        .args(["-map", "0", "-c", "copy", "-movflags", "+faststart"])
        .args(match parts.first() { Some(p) => keep_names(tools, p).await, None => vec![] })
        .arg(out);
    let done = run(c).await.map(|_| ());
    let _ = std::fs::remove_file(&list);
    done?;
    anyhow::ensure!(out.metadata().map(|m| m.len() > 0).unwrap_or(false), "the joined file is empty");
    Ok(())
}

/// The last `secs` of a clip as a stream copy (0.9.0: a short clip key while the
/// buffer holds more). All tracks and their names stay; the cut starts on the
/// keyframe before, so the clip is at most about a second longer.
pub async fn tail_copy(tools: &Tools, src: &Path, secs: u32, out: &Path) -> Result<()> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-sseof", &format!("-{secs}"), "-i"])
        .arg(src)
        .args(["-map", "0", "-c", "copy", "-movflags", "+faststart"])
        .args(keep_names(tools, src).await)
        .arg(out);
    run(c).await?;
    anyhow::ensure!(out.metadata().map(|m| m.len() > 0).unwrap_or(false), "the cut file is empty");
    Ok(())
}

/// The name a track was given, if any.
fn tag_name(tags: &serde_json::Value) -> Option<String> {
    // OBS writes the track name as "name"; our own exports as title/handler_name.
    ["name", "title", "handler_name"].iter().find_map(|key| {
        let t = tags[key].as_str()?.trim();
        (!t.is_empty() && !t.eq_ignore_ascii_case("SoundHandler")).then(|| t.to_string())
    })
}

pub fn track_name(pos: usize, tags: &serde_json::Value, total: usize) -> String {
    if let Some(t) = tag_name(tags) {
        return t;
    }
    if total == 4 || total == 3 && pos < 3 { LAYOUT.get(pos).copied().unwrap_or("Audio").into() }
    else { format!("Track {}", pos + 1) }
}

/// Open a clip in the editor: probe it and extract the source tracks for the preview.
pub async fn open(tools: &Tools, cache: &Path, path: &Path) -> Result<ClipInfo> {
    probe_into(tools, Some(cache), path).await
}

/// Only read what the clip contains (no files written): enough for an export.
pub async fn probe(tools: &Tools, path: &Path) -> Result<ClipInfo> {
    probe_into(tools, None, path).await
}

async fn probe_into(tools: &Tools, cache: Option<&Path>, path: &Path) -> Result<ClipInfo> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-show_entries",
            "format=duration,start_time:format_tags=comment:stream=index,codec_type,codec_name,width,height,avg_frame_rate,color_transfer:stream_tags=name,title,handler_name",
            "-of", "json"]).arg(path);
    let probe: serde_json::Value = serde_json::from_slice(&run(c).await?.stdout)?;
    let duration: f64 = probe["format"]["duration"].as_str().and_then(|d| d.parse().ok()).context("no duration")?;
    let streams = probe["streams"].as_array().cloned().unwrap_or_default();
    let video = streams.iter().find(|s| s["codec_type"] == "video").context("no video stream")?;
    let audio: Vec<&serde_json::Value> = streams.iter().filter(|s| s["codec_type"] == "audio").collect();

    // With a Mix + sources layout, the sources are what you edit. The first track
    // is the Mix when it is called that (or, in older clips, has no name at all);
    // a file with other named tracks shows all of them.
    let first_is_mix = audio.first().is_some_and(|a| tag_name(&a["tags"]).is_none_or(|n| n.eq_ignore_ascii_case("Mix")));
    let picks: Vec<usize> = if audio.len() >= 2 && first_is_mix { (1..audio.len()).collect() } else { (0..audio.len()).collect() };

    let mut sources = vec![];
    if let Some(cache) = cache {
        let _ = std::fs::remove_dir_all(cache);
        std::fs::create_dir_all(cache)?;
    }
    if cache.is_none() {
        for &i in &picks {
            sources.push(Track { index: i, name: track_name(i, &audio[i]["tags"], audio.len()), file: String::new() });
        }
    } else if let Some(cache) = cache.filter(|_| !picks.is_empty()) {
        let mut c = command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-i"]).arg(path);
        for &i in &picks {
            // As they are: AAC (what Clipper records) in m4a, Opus (other recorders) in ogg. Anything else is converted.
            let (codec, ext) = match audio[i]["codec_name"].as_str() {
                Some("aac") => ("copy", "m4a"),
                Some("opus") => ("copy", "ogg"),
                _ => ("aac", "m4a"),
            };
            let f = cache.join(format!("track{i}.{ext}"));
            c.args(["-map", &format!("0:a:{i}"), "-c", codec, "-vn"]);
            // The page plays a long clip's tracks from these files: without its index first,
            // WebKitGTK can't jump in one.
            if ext == "m4a" { c.args(["-movflags", "+faststart"]); }
            c.arg(&f);
            sources.push(Track {
                index: i,
                name: track_name(i, &audio[i]["tags"], audio.len()),
                file: f.to_string_lossy().into_owned(),
            });
        }
        run(c).await.context("could not read the audio tracks")?;
    }
    let start: f64 = probe["format"]["start_time"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0);
    let (fade_in, fade_out) = parse_fades(probe["format"]["tags"]["comment"].as_str().unwrap_or(""));
    Ok(ClipInfo {
        path: path.to_string_lossy().into_owned(),
        name: path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        duration,
        width: video["width"].as_u64().unwrap_or(0) as u32,
        height: video["height"].as_u64().unwrap_or(0) as u32,
        fps: video["avg_frame_rate"].as_str().and_then(parse_rate).unwrap_or(60.0),
        sources,
        thumbs: vec![],
        start,
        cache: cache.map(|c| c.to_string_lossy().into_owned()).unwrap_or_default(),
        fade_in,
        fade_out,
        hdr: hdr_transfer(video["color_transfer"].as_str().unwrap_or("")),
    })
}

/// "60000/1001" → 59.94.
fn parse_rate(r: &str) -> Option<f64> {
    let (n, d) = r.split_once('/').unwrap_or((r, "1"));
    let v = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
    (v.is_finite() && v > 1.0 && v < 1000.0).then_some(v)
}

/// A frame saved from a clip is a screenshot like any other: it goes where a
/// screenshot of that moment would go. The game's (or app's) folder for its
/// clips and recordings, "Screenshots" for the desktop. Returns (folder, name).
pub fn screenshot_place(src: &Path, stem: &str) -> Option<(PathBuf, String)> {
    use crate::clips::{sanitize, DESKTOP, RECORDINGS, SCREENSHOTS};
    let folder_dir = src.parent()?;
    // A clip at the top of a clips folder (or of a drive): its frames go to
    // that folder's Screenshots, not next to it.
    if folder_dir.parent().is_none() || folder_dir.join(crate::clips::MARKER).exists() {
        return Some((folder_dir.join(SCREENSHOTS), SCREENSHOTS.to_string()));
    }
    let root = folder_dir.parent()?;
    let folder = folder_dir.file_name()?.to_string_lossy().into_owned();
    let mut what = if folder == RECORDINGS { base_name(stem) } else { folder };
    // "Cyberpunk 2077 (edit)" → "Cyberpunk 2077".
    while let Some(i) = what.rfind(" (").filter(|_| what.ends_with(')')) {
        what.truncate(i);
    }
    if let Some(w) = what.strip_suffix(" recording") {
        what = w.to_string();
    }
    let what = sanitize(what.trim());
    let what = if what.is_empty() || [DESKTOP, SCREENSHOTS, RECORDINGS, "Recovered", "Clip"].contains(&what.as_str()) {
        SCREENSHOTS.to_string()
    } else {
        what
    };
    Some((root.join(&what), what))
}

/// Save the frame at `time` as a PNG, as a screenshot (see screenshot_place).
pub async fn save_frame(tools: &Tools, info: &ClipInfo, time: f64) -> Result<PathBuf> {
    let src = Path::new(&info.path);
    let (dir, name) = screenshot_place(src, &info.name).context("clip has no folder")?;
    let dir = dir.as_path();
    std::fs::create_dir_all(dir).context("could not make the screenshot folder")?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let out = crate::clips::free_name(dir, &format!("{name} {stamp}"), Some("png"));
    // Own temp name per save: two saves in the same second pick the same `out`.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = out.with_extension(format!("{n}.part.png"));
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-ss", &format!("{:.3}", time.clamp(0.0, (info.duration - 1.0 / info.fps.max(1.0)).max(0.0)))])
        .arg("-i").arg(src)
        .args(["-map", "0:v:0", "-frames:v", "1", "-update", "1", "-f", "image2", "-c:v", "png"]);
    // A screenshot is a normal picture: an HDR frame is tone-mapped (8-bit RGB).
    if info.hdr {
        c.args(["-vf", &format!("{TONEMAP},format=rgb24")]);
    }
    c.arg(&part);
    let done = match run(c).await.context("could not save the frame") {
        Ok(_) if part.exists() => {
            // The name may have been taken by another save meanwhile.
            let out = if out.exists() { crate::clips::free_name(dir, &out.file_stem().unwrap_or_default().to_string_lossy(), Some("png")) } else { out.clone() };
            std::fs::rename(&part, &out).map(|_| out).context("could not save the frame")
        }
        Ok(_) => Err(anyhow::anyhow!("no picture at this point of the clip")),
        Err(e) => Err(e),
    };
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// The loudest sample per 1/200 s of a sound file, as little-endian 16-bit numbers. Read while
/// ffmpeg writes: an hour of sound never has to fit in memory.
pub async fn peaks(tools: &Tools, file: &Path) -> Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    const PER: usize = 16_000 / 200;
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-i"]).arg(file).args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"]);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut pcm = child.stdout.take().context("no sound")?;
    let (mut out, mut buf, mut have) = (vec![], vec![0u8; 64 * 1024], 0);
    let loudest = |b: &[u8]| b.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs().min(32767)).max().unwrap_or(0).to_le_bytes();
    loop {
        let n = pcm.read(&mut buf[have..]).await?;
        have += n;
        let whole = if n == 0 { have } else { have / (PER * 2) * (PER * 2) };
        for b in buf[..whole].chunks(PER * 2) { out.extend(loudest(b)); }
        buf.copy_within(whole..have, 0);
        have -= whole;
        if n == 0 { break }
    }
    anyhow::ensure!(child.wait().await?.success(), "could not read the sound");
    Ok(out)
}

/// Peak level of one audio stream over the export range.
async fn peak_db(tools: &Tools, path: &Path, index: usize, start: f64, end: f64) -> Result<f64> {
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-nostats", "-ss", &format!("{start:.3}"), "-to", &format!("{end:.3}"), "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{index}"), "-af", "volumedetect", "-f", "null", "-"]);
    let out = run(c).await?;
    let err = String::from_utf8_lossy(&out.stderr);
    Ok(err
        .lines()
        .find_map(|l| l.split("max_volume:").nth(1))
        .and_then(|v| v.trim().trim_end_matches("dB").trim().parse().ok())
        .unwrap_or(f64::NEG_INFINITY))
}

/// "<Game> 2026-11-01 14-17-58" → "<Game>"; also strips an earlier " (edited)".
pub fn base_name(stem: &str) -> String {
    let mut s = stem.trim().to_string();
    // The last 19 characters (not bytes: "é" is two bytes and must not be cut).
    let cut = s.char_indices().rev().nth(18).map(|(i, _)| i);
    if let Some(cut) = cut.filter(|&c| c > 0) {
        let tail = &s[cut..];
        let shape_ok = tail.chars().enumerate().all(|(i, ch)| match i {
            4 | 7 | 13 | 16 => ch == '-',
            10 => ch == ' ',
            _ => ch.is_ascii_digit(),
        });
        if shape_ok {
            s.truncate(cut);
        }
    }
    let s = s.trim().trim_end_matches("(edited)").trim().to_string();
    if s.is_empty() { "Clip".into() } else { s }
}

/// Most cut parts the all-GPU path takes on: each part is its own CUDA decoder.
const MAX_GPU_PARTS: usize = 4;
/// Set when the all-GPU path failed once; later saves go straight to the CPU path.
static GPU_PATH_FAILED: AtomicBool = AtomicBool::new(false);

/// Pixel format of the first video stream.
async fn pix_fmt(tools: &Tools, src: &Path) -> Option<String> {
    let mut c = command(&tools.ffprobe);
    c.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=pix_fmt", "-of", "default=nw=1:nk=1"]).arg(src);
    let out = run(c).await.ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// How the video bitrate is chosen: a target (export) or a constant quality (combine).
pub enum Rate<'a> {
    Vbr { b: &'a str, max: &'a str, buf: &'a str, gop: &'a str },
    Quality,
}

/// ffmpeg video codec arguments for one encoder. The one place encoder settings live.
pub fn video_args(encoder: &str, rate: Rate) -> Vec<String> {
    let mut a: Vec<&str> = match encoder {
        "h264_nvenc" => vec!["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "vbr"],
        "h264_amf" => vec!["-c:v", "h264_amf", "-quality", "quality"],
        "h264_qsv" => vec!["-c:v", "h264_qsv", "-preset", "medium"],
        // HDR edits: 10-bit AV1 in Rec. 2100 PQ, like the recording.
        "av1_nvenc" | "av1_amf" | "av1_qsv" => vec!["-c:v", encoder, "-pix_fmt", "p010le", "-color_primaries", "bt2020",
            "-color_trc", "smpte2084", "-colorspace", "bt2020nc"],
        _ => vec!["-c:v", "libx264", "-preset", "veryfast"],
    };
    let gop = match rate {
        Rate::Vbr { b, max, buf, gop } => {
            if encoder == "h264_amf" || encoder == "av1_amf" {
                a.extend(["-rc", "vbr_peak"]);
            }
            a.extend(["-b:v", b, "-maxrate", max, "-bufsize", buf]);
            gop
        }
        Rate::Quality => {
            a.extend(match encoder {
                "h264_nvenc" => &["-cq", "19", "-b:v", "0"][..],
                "h264_amf" => &["-rc", "cqp", "-qp_i", "19", "-qp_p", "21", "-qp_b", "23"][..],
                "h264_qsv" => &["-global_quality", "21"][..],
                _ => &["-crf", "18"][..],
            });
            "60"
        }
    };
    a.extend(["-g", gop]);
    a.into_iter().map(String::from).collect()
}

/// Runs an ffmpeg command that writes `-progress pipe:1`, reporting progress
/// against `total` seconds. stderr is read at the same time: a full stderr pipe
/// (~4 KB on Windows, e.g. many decode errors) would otherwise stall ffmpeg.
/// `None` = success, `Some(last error lines)` = failed.
pub async fn run_with_progress(mut c: tokio::process::Command, total: f64, progress: &impl Fn(u32)) -> Result<Option<String>> {
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let stderr = child.stderr.take().context("no stderr")?;
    let errors = tokio::spawn(async move {
        let mut tail = std::collections::VecDeque::new();
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            if tail.len() == 3 {
                tail.pop_front();
            }
            tail.push_back(l);
        }
        tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
    });
    let mut lines = BufReader::new(child.stdout.take().context("no stdout")?).lines();
    while let Some(l) = lines.next_line().await? {
        if let Some(us) = l.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
            progress(((us / 1e6 / total.max(0.1)) * 100.0).clamp(0.0, 99.0) as u32);
        }
    }
    let status = child.wait().await?;
    let err = errors.await.unwrap_or_default();
    Ok(if status.success() { None } else { Some(err) })
}

/// (Its first picture is moved to the very start, see `setpts` below: a cut falls between two camera
/// pictures, and the clip would begin with a frame without a camera.)
/// The camera's part of `a..b` of the clip: (seek in its file, seconds to wait, length); None when it wasn't on.
fn cam_part(offset: f64, a: f64, b: f64) -> Option<(f64, f64, f64)> {
    let (seek, wait) = ((a - offset).max(0.0), (offset - a).max(0.0));
    (b - a - wait > 0.05).then_some((seek, wait, b - a - wait))
}

/// The loose camera of an edited clip: the same parts kept, black where the camera was off.
pub async fn cut_camera(tools: &Tools, cam: &crate::camera::Cam, ranges: &[(f64, f64)], out: &Path) -> Result<()> {
    let mut last = String::new();
    for encoder in [crate::gpu::detect().ffmpeg_encoder(), "libx264"] {
        let mut c = command(&tools.ffmpeg);
        c.args(["-hide_banner", "-v", "error", "-y"]);
        let (mut graph, mut all, mut input) = (vec![], String::new(), 0);
        for (k, &(a, b)) in ranges.iter().enumerate() {
            graph.push(format!("color=black:s=1280x720:r=30:d={:.3}[b{k}]", b - a));
            match cam_part(cam.offset, a, b) {
                Some((seek, wait, len)) => {
                    c.args(["-ss", &format!("{seek:.3}"), "-t", &format!("{len:.3}"), "-i"]).arg(&cam.file);
                    graph.push(format!("[{input}:v:0]setpts='if(N,PTS,0)+{wait:.3}/TB',scale=1280:720:force_original_aspect_ratio=decrease[c{k}];[b{k}][c{k}]overlay=(W-w)/2:(H-h)/2:eof_action=repeat[p{k}]"));
                    input += 1;
                }
                None => graph.push(format!("[b{k}]null[p{k}]")),
            }
            all += &format!("[p{k}]");
        }
        graph.push(format!("{all}concat=n={}:v=1:a=0[v]", ranges.len()));
        c.args(["-filter_complex", &graph.join(";"), "-map", "[v]"])
            .args(video_args(encoder, Rate::Vbr { b: "6M", max: "9M", buf: "9M", gop: "15" }))
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart", "-f", "mp4"]).arg(out);
        match run(c).await {
            Ok(_) => return Ok(()),
            Err(e) => last = format!("{e:#}"),
        }
    }
    let _ = std::fs::remove_file(out);
    bail!("{last}")
}

pub async fn export(
    tools: &Tools,
    clips_dir: &Path,
    info: &ClipInfo,
    req: &ExportRequest,
    progress: impl Fn(u32),
) -> Result<PathBuf> {
    let src = Path::new(&req.path);
    let ranges = keep_ranges(req, info.duration);
    anyhow::ensure!(!ranges.is_empty(), "Nothing left to save: every part was cut out");
    let (start, end) = (ranges[0].0, ranges[ranges.len() - 1].1);
    let cut = ranges.len() > 1;
    let trimmed = start > 0.05 || end < info.duration - 0.05;
    let length = ranges.iter().map(|(a, b)| b - a).sum::<f64>().max(0.1);
    let fade = if req.fade > 0.0 { req.fade.min(length / 3.0) } else { 0.0 };
    // An end that keeps the file's own fade (not trimmed past it) isn't faded again.
    let kept_in = info.fade_in > 0.0 && start < info.fade_in;
    let kept_out = info.fade_out > 0.0 && end > info.duration - info.fade_out;
    let fin = if kept_in { 0.0 } else { fade };
    let fout = if kept_out { 0.0 } else { fade };
    // What the new file has: a kept fade (what is left of it), or the new one.
    let has_in = if kept_in { info.fade_in - start } else { fin };
    let has_out = if kept_out { info.fade_out - (info.duration - end) } else { fout };
    let faded = fin > 0.0 || fout > 0.0;
    // Cuts and fades go through the filter graph (on the GPU or the CPU, see `on_gpu`).
    // Your camera in the picture (only where it was on).
    let cam = req.camera.map(|p| p.checked()).zip(req.cam.as_ref())
        .filter(|(_, c)| ranges.iter().any(|&(a, b)| cam_part(c.offset, a, b).is_some()));
    let video_graph = cut || faded || cam.is_some();
    // Fit-to-size: total bits / seconds, minus the audio, with 7 % headroom for the container.
    // Capped at the "High" recording bitrate: a big limit (Nitro, 1 GB) must not
    // make the file larger than the original.
    if let Some(mb) = req.target_mb {
        // Below ~250 kb/s of video the clip can't be made to fit in a watchable way.
        let max_secs = (mb * 8000.0 * 0.93 / (250.0 + 128.0)).floor();
        if length > max_secs {
            bail!("{}", crate::i18n::tf("This clip is too long for {mb} MB. Trim it to {secs} seconds or less in the editor first.", &[("mb", &mb), ("secs", &format!("{max_secs:.0}"))]));
        }
    }
    let fit_kbps = req.target_mb.map(|mb| ((mb * 8000.0 * 0.93 / length) - 128.0).clamp(250.0, 40_000.0) as u32);
    let reencode = trimmed || cut || faded || cam.is_some() || fit_kbps.is_some();
    // Video bitrate of the original (file size minus ~160 kb/s per audio track).
    // A trimmed copy may not use more per second than that, or it ends up
    // bigger than the clip it was cut from.
    let src_kbps: u32 = {
        let bytes = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0) as f64;
        let total = bytes * 8.0 / 1000.0 / info.duration.max(0.1);
        (total - 160.0 * (info.sources.len() + 1) as f64).clamp(1500.0, 60_000.0) as u32
    };
    // Average 85 % of the original, never above it; a 1 s buffer keeps short
    // clips from bursting past the original's size.
    let (sb, smax, sbuf) = (format!("{}k", src_kbps * 85 / 100), format!("{src_kbps}k"), format!("{src_kbps}k"));
    let max_h: Option<u32> = fit_kbps
        .and_then(|k| if k < 2500 { Some(720) } else if k < 6000 { Some(1080) } else if k < 12_000 { Some(1440) } else { None })
        .filter(|&h| h < info.height);

    // Which sources carry sound in the range?
    // Only the kept parts count: sound in a cut-out part doesn't make a track
    // worth keeping. All tracks are measured at the same time.
    let peaks = futures_util::future::join_all(info.sources.iter().map(|t| {
        let ranges = &ranges;
        async move {
            let mut peak = f64::NEG_INFINITY;
            for &(a, b) in ranges {
                peak = peak.max(peak_db(tools, src, t.index, a, b).await.unwrap_or(0.0));
                if peak > SILENT_DB {
                    break;
                }
            }
            peak
        }
    }))
    .await;
    let mut keep: Vec<(&Track, f64)> = vec![];
    for ((t, &v), peak) in info.sources.iter().zip(req.volumes.iter().chain(std::iter::repeat(&1.0))).zip(peaks) {
        if peak > SILENT_DB {
            keep.push((t, v));
        } else {
            crate::clog!("export: leaving out silent track {} ({peak:.0} dB)", t.name);
        }
    }
    if keep.is_empty() {
        keep = info.sources.iter().zip(req.volumes.iter().copied().chain(std::iter::repeat(1.0))).collect();
    }

    // Every kept source goes into the new Mix.
    let mixed = &keep;

    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let tag = if req.target_mb.is_some() { "(Discord)" } else { "(edited)" };
    let out = crate::clips::free_name(clips_dir, &format!("{} {tag} {stamp}", base_name(&info.name)), Some("mp4"));
    let part = out.with_extension("part.mp4");

    // `on_gpu`: on NVIDIA, a re-encode without a fade keeps every frame on the
    // graphics card (CUDA decode → concat/scale_cuda → NVENC). Copying 3440×1440
    // frames to the CPU and back made a 60 s clip take ~50 s.
    // Mix + every kept source as its own track (so the clip can be edited again).
    let sources_mapped = fit_kbps.is_none() && (keep.len() > 1 || info.sources.len() > 1);
    let attempt = |encoder: &'static str, on_gpu: bool| {
        let mut c = command(&tools.ffmpeg);
        c.args(["-hide_banner", "-v", "error", "-y", "-progress", "pipe:1", "-nostats"]);
        let hw = |c: &mut tokio::process::Command| {
            if on_gpu {
                c.args(["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"]);
            } else if reencode {
                // GPU decoding for what gets re-encoded (falls back to CPU by itself).
                c.args(["-hwaccel", "auto"]);
            }
        };
        if cut {
            // One input per kept part: ffmpeg only decodes what is kept.
            for (a, b) in &ranges {
                hw(&mut c);
                c.args(["-ss", &format!("{a:.3}"), "-to", &format!("{b:.3}"), "-i"]).arg(src);
            }
        } else {
            hw(&mut c);
            if trimmed {
                c.args(["-ss", &format!("{start:.3}"), "-to", &format!("{end:.3}")]);
            }
            c.arg("-i").arg(src);
        }
        // Filter chains, joined with ';'. A filter output can be used only once;
        // an input stream ([0:a:1]) as often as needed.
        let mut graph: Vec<String> = vec![];
        let mut pictures: Vec<String> = (0..ranges.len()).map(|k| format!("[{k}:v:0]")).collect();
        if let Some((place, cam)) = &cam {
            let mut input = if cut { ranges.len() } else { 1 };
            for (k, &(a, b)) in ranges.iter().enumerate() {
                let Some((seek, wait, len)) = cam_part(cam.offset, a, b) else { continue };
                c.args(["-ss", &format!("{seek:.3}"), "-t", &format!("{len:.3}"), "-i"]).arg(&cam.file);
                // Colours first: a normal picture laid over an HDR one would come out wrong.
                let under = if info.hdr { graph.push(format!("{}{TONEMAP}[sd{k}]", pictures[k])); format!("[sd{k}]") } else { pictures[k].clone() };
                let w = ((place.w * info.width as f64 / 2.0).round() as u32 * 2).max(2);
                graph.push(format!("[{input}:v:0]setpts='if(N,PTS,0)+{wait:.3}/TB',scale={w}:-2[cam{k}]"));
                // The same sums as ui/clipcam.js: the bottom never falls outside the picture.
                graph.push(format!("{under}[cam{k}]overlay=x=W*{:.5}:y='max(0,min(H*{:.5},H-h))':eof_action=pass[pic{k}]", place.x, place.y));
                pictures[k] = format!("[pic{k}]");
                input += 1;
            }
            if info.hdr {
                for (k, p) in pictures.iter_mut().enumerate().filter(|(_, p)| p.ends_with(":v:0]")) {
                    graph.push(format!("{p}{TONEMAP}[sd{k}]"));
                    *p = format!("[sd{k}]");
                }
            }
        }
        let mut mix_label = std::collections::HashMap::new();
        let mut own_label = std::collections::HashMap::new();
        let video_label: String;
        if cut {
            let used: Vec<usize> = keep.iter().map(|(t, _)| t.index).collect();
            let mut chain = String::new();
            for k in 0..ranges.len() {
                chain += &pictures[k];
                for &i in &used {
                    chain += &format!("[{k}:a:{i}]");
                }
            }
            chain += &format!("concat=n={}:v=1:a={}[vc]", ranges.len(), used.len());
            for &i in &used {
                chain += &format!("[c{i}]");
            }
            graph.push(chain);
            for &i in &used {
                // In the Mix, and (when sources are kept) as its own track too.
                if sources_mapped {
                    graph.push(format!("[c{i}]asplit=2[m{i}][o{i}]"));
                    mix_label.insert(i, format!("[m{i}]"));
                    own_label.insert(i, format!("[o{i}]"));
                } else {
                    mix_label.insert(i, format!("[c{i}]"));
                }
            }
            video_label = "[vc]".into();
        } else {
            for (t, _) in &keep {
                mix_label.insert(t.index, format!("[0:a:{}]", t.index));
                own_label.insert(t.index, format!("[0:a:{}]", t.index));
            }
            video_label = pictures[0].clone();
        }
        let mut af: Vec<String> = vec![];
        if fin > 0.0 { af.push(format!("afade=t=in:st=0:d={fin:.3}")); }
        if fout > 0.0 { af.push(format!("afade=t=out:st={:.3}:d={fout:.3}", length - fout)); }
        let afade = af.join(",");
        if !mixed.is_empty() {
            for (k, (t, v)) in mixed.iter().enumerate() {
                graph.push(format!("{}volume={:.3}[s{k}]", mix_label[&t.index], v.clamp(0.0, 20.0)));
            }
            let fades = if faded { format!(",{afade}") } else { String::new() };
            let ins: String = (0..mixed.len()).map(|k| format!("[s{k}]")).collect();
            graph.push(if mixed.len() == 1 {
                format!("[s0]anull{fades}[mix]")
            } else {
                format!("{ins}amix=inputs={}:normalize=0:dropout_transition=0{fades}[mix]", mixed.len())
            });
        }
        // The sources' own tracks: faded like the Mix, or straight from the input.
        let mut own_maps: Vec<String> = vec![];
        if sources_mapped {
            for (k, (t, _)) in keep.iter().enumerate() {
                let l = &own_label[&t.index];
                if faded {
                    graph.push(format!("{l}{afade}[f{k}]"));
                    own_maps.push(format!("[f{k}]"));
                } else if cut {
                    own_maps.push(l.clone());
                } else {
                    own_maps.push(format!("0:a:{}", t.index));
                }
            }
        }
        let mut vf: Vec<String> = vec![];
        // An HDR clip made into H.264 (Discord, or a card without AV1): normal colours.
        let av1 = encoder.starts_with("av1_");
        if info.hdr && !av1 && reencode && cam.is_none() {
            vf.push(TONEMAP.into());
        }
        if fin > 0.0 { vf.push(format!("fade=t=in:st=0:d={fin:.3}")); }
        if fout > 0.0 { vf.push(format!("fade=t=out:st={:.3}:d={fout:.3}", length - fout)); }
        if let Some(h) = max_h {
            vf.push(if on_gpu { format!("scale_cuda=-2:{h}") } else { format!("scale=-2:{h}") });
        }
        let video_map = if video_graph {
            let f = if vf.is_empty() { "null".to_string() } else { vf.join(",") };
            graph.push(format!("{video_label}{f}[vout]"));
            "[vout]".to_string()
        } else {
            "0:v:0".to_string()
        };
        if !graph.is_empty() {
            c.args(["-filter_complex", &graph.join(";")]);
        }
        c.args(["-map", &video_map]);
        if !mixed.is_empty() {
            c.args(["-map", "[mix]"]);
            for l in &own_maps {
                c.args(["-map", l]);
            }
        }
        if !video_graph && !vf.is_empty() {
            c.args(["-vf", &vf.join(",")]);
        }
        match (fit_kbps, reencode) {
            (Some(k), _) => {
                let (b, buf) = (format!("{k}k"), format!("{}k", k * 2));
                c.args(video_args(encoder, Rate::Vbr { b: &b, max: &b, buf: &buf, gop: "120" }));
            }
            (None, false) => {
                c.args(["-c:v", "copy"]);
            }
            (None, true) => {
                c.args(video_args(encoder, Rate::Vbr { b: &sb, max: &smax, buf: &sbuf, gop: "60" }));
            }
        }
        if !on_gpu && !av1 {
            c.args(["-pix_fmt", "yuv420p"]);
        }
        if !keep.is_empty() {
            c.args(MIX_FIRST);
            let ab = if fit_kbps.is_some() { "128k" } else { "160k" }; // same as OBS
            c.args(["-c:a:0", "aac", "-b:a:0", ab, "-metadata:s:a:0", "title=Mix", "-metadata:s:a:0", "handler_name=Mix"]);
            if sources_mapped {
                for (k, (t, _)) in keep.iter().enumerate() {
                    let o = k + 1;
                    if reencode {
                        c.args([format!("-c:a:{o}"), "aac".into(), format!("-b:a:{o}"), "160k".into()]);
                    } else {
                        c.args([format!("-c:a:{o}"), "copy".into()]);
                    }
                    c.args([format!("-metadata:s:a:{o}"), format!("title={}", t.name),
                            format!("-metadata:s:a:{o}"), format!("handler_name={}", t.name)]);
                }
            }
        }
        // The file's record of its fades (an empty comment drops an old one).
        let tag = if has_in > 0.0 || has_out > 0.0 { fades_comment(has_in, has_out) } else { String::new() };
        c.args(["-metadata".to_string(), format!("comment={tag}")]);
        c.args(["-movflags", "+faststart", "-f", "mp4"]).arg(&part);
        c
    };

    let mut last_err = None;
    let gpu = crate::gpu::detect().ffmpeg_encoder();
    let mut encoders: Vec<(&'static str, bool)> = vec![];
    // Everything on the graphics card whenever the video is re-encoded, except
    // fades (no CUDA fade filter: those go through the CPU path below). Only for
    // plain 8-bit 4:2:0 sources: NVDEC can't decode 4:4:4 H.264, and without
    // the CPU path's `-pix_fmt yuv420p` a 10-bit source would stay 10-bit.
    // Few cut parts only (one decoder each), and never again this session once
    // it has failed, so a failing GPU path doesn't double every save.
    if gpu == "h264_nvenc"
        && reencode
        && !faded
        && cam.is_none()
        && ranges.len() <= MAX_GPU_PARTS
        && !GPU_PATH_FAILED.load(Ordering::Relaxed)
        && matches!(pix_fmt(tools, src).await.as_deref(), Some("yuv420p" | "yuvj420p" | "nv12"))
    {
        encoders.push((gpu, true));
    }
    // An HDR clip stays HDR (AV1) when edited, if this card records AV1; a copy
    // for Discord becomes normal H.264 (it plays everywhere), as does any later try.
    if info.hdr && reencode && fit_kbps.is_none() && cam.is_none() {
        if let Some(av1) = crate::gpu::detect().ffmpeg_av1_encoder() {
            encoders.push((av1, false));
        }
    }
    if gpu != "libx264" {
        encoders.push((gpu, false));
    }
    encoders.push(("libx264", false));
    for (encoder, on_gpu) in encoders {
        let t0 = std::time::Instant::now();
        let Some(err) = run_with_progress(attempt(encoder, on_gpu), length, &progress).await? else {
            crate::clog!("export: {encoder}{} {:.1} s for {length:.1} s of video", if on_gpu { " (all on GPU)" } else { "" }, t0.elapsed().as_secs_f64());
            std::fs::rename(&part, &out)?;
            progress(100);
            return Ok(out);
        };
        crate::clog!("export with {encoder}{} failed: {err}", if on_gpu { " (all on GPU)" } else { "" });
        if encoder.starts_with("av1_") {
            // Better a correct normal-colour edit than none: the next try tone-maps to H.264.
            crate::clog!("export: AV1 failed, so this HDR edit is saved in normal colours (H.264)");
        }
        if on_gpu {
            GPU_PATH_FAILED.store(true, Ordering::Relaxed);
        }
        let _ = std::fs::remove_file(&part);
        last_err = Some(err);
        if !reencode {
            break; // no video encoding involved: another encoder won't help
        }
    }
    bail!("export failed: {}", last_err.unwrap_or_default())
}

/// Shared setup for the ignored real-ffmpeg tests: CLIPPER_TEST_CLIP and
/// CLIPPER_TEST_OUT; logs to <out>/clipper.log from the start.
#[cfg(test)]
async fn test_env() -> (Tools, PathBuf, ClipInfo) {
    let clip = PathBuf::from(std::env::var("CLIPPER_TEST_CLIP").unwrap());
    let out = PathBuf::from(std::env::var("CLIPPER_TEST_OUT").unwrap());
    crate::log::init(out.join("clipper.log"));
    let tools = crate::tools::ensure(&out, |_| {}).await.unwrap();
    let info = open(&tools, &out.join("cache"), &clip).await.unwrap();
    (tools, out, info)
}

/// Average brightness (0-255) of the frame at `t` s.
#[cfg(test)]
async fn luma_at(tools: &Tools, path: &Path, t: f64) -> f64 {
    let mut c = command(&tools.ffmpeg);
    c.args(["-v", "error", "-ss", &format!("{t:.3}"), "-i"]).arg(path)
        .args(["-frames:v", "1", "-vf", "format=gray,scale=1:1", "-f", "rawvideo", "-"]);
    run(c).await.unwrap().stdout[0] as f64
}

/// A faded clip edited again with "Fade in and out" on keeps one fade, not two.
/// Run: CLIPPER_TEST_CLIP=<mp4> CLIPPER_TEST_OUT=<dir> cargo test fade_is_not_doubled -- --ignored
#[tokio::test]
#[ignore]
async fn fade_is_not_doubled() {
    let (tools, out, info) = test_env().await;
    let d = info.duration;
    let req = |info: &ClipInfo, start: f64, end: f64| ExportRequest {
        path: info.path.clone(), start, end, volumes: vec![], target_mb: None, keep: vec![], fade: 0.5, ..Default::default() };
    let once = export(&tools, &out, &info, &req(&info, 0.0, d), |_| {}).await.unwrap();
    let i1 = probe(&tools, &once).await.unwrap();
    assert!((i1.fade_in - 0.5).abs() < 0.01 && (i1.fade_out - 0.5).abs() < 0.01, "{} {}", i1.fade_in, i1.fade_out);
    let twice = export(&tools, &out, &i1, &req(&i1, 0.0, i1.duration), |_| {}).await.unwrap();
    let i2 = probe(&tools, &twice).await.unwrap();
    assert!((i2.fade_in - 0.5).abs() < 0.01 && (i2.fade_out - 0.5).abs() < 0.01);
    // Halfway into the fade: one fade gives about half the brightness, a double one a quarter.
    let (a, b) = (luma_at(&tools, &once, 0.25).await, luma_at(&tools, &twice, 0.25).await);
    assert!((a - b).abs() <= 6.0, "fade applied twice: {a} vs {b}");
    // Trimmed past the old fade: the new start fades in again.
    let trimmed = export(&tools, &out, &i2, &req(&i2, 2.0, i2.duration), |_| {}).await.unwrap();
    let i3 = probe(&tools, &trimmed).await.unwrap();
    assert!((i3.fade_in - 0.5).abs() < 0.01 && (i3.fade_out - 0.5).abs() < 0.01);
    assert!(luma_at(&tools, &trimmed, 0.02).await < 30.0, "no new fade-in after trimming");
}

#[cfg(test)]
mod fade_tag_tests {
    #[test]
    fn fades_tag_round_trips() {
        assert_eq!(super::parse_fades(&super::fades_comment(0.5, 0.25)), (0.5, 0.25));
        assert_eq!(super::parse_fades(&super::fades_comment(0.5, 0.0)), (0.5, 0.0));
        assert_eq!(super::parse_fades("Recorded with OBS"), (0.0, 0.0));
        assert_eq!(super::parse_fades(""), (0.0, 0.0));
        assert_eq!(super::parse_fades("Clipper fades: in=NaN out=-1"), (0.0, 0.0));
    }
}

#[cfg(test)]
mod screenshot_place_tests {
    use std::path::Path;
    #[test]
    fn frames_go_where_screenshots_go() {
        let at = |p: &str, stem: &str| super::screenshot_place(Path::new(p), stem).map(|(d, n)| (d.to_string_lossy().replace('\\', "/"), n)).unwrap();
        let s = |d: &str, n: &str| (d.to_string(), n.to_string());
        assert_eq!(at("/v/Clipper/Cyberpunk 2077/Cyberpunk 2077 2026-12-14 10-00-00.mp4", "Cyberpunk 2077 2026-12-14 10-00-00"), s("/v/Clipper/Cyberpunk 2077", "Cyberpunk 2077"));
        assert_eq!(at("/v/Clipper/Desktop/Desktop 2026-12-14 10-00-00.mp4", "Desktop 2026-12-14 10-00-00"), s("/v/Clipper/Screenshots", "Screenshots"));
        assert_eq!(at("/v/Clipper/Recordings/Cyberpunk 2077 (edit) 2026-12-14 10-00-00.mp4", "Cyberpunk 2077 (edit) 2026-12-14 10-00-00"), s("/v/Clipper/Cyberpunk 2077", "Cyberpunk 2077"));
        assert_eq!(at("/v/Clipper/Recordings/Desktop recording 2026-12-14 10-00-00.mp4", "Desktop recording 2026-12-14 10-00-00"), s("/v/Clipper/Screenshots", "Screenshots"));
        assert_eq!(at("/v/Clipper/Recordings/Cyberpunk 2077 recording 2026-12-14 10-00-00.mp4", "Cyberpunk 2077 recording 2026-12-14 10-00-00"), s("/v/Clipper/Cyberpunk 2077", "Cyberpunk 2077"));
        // At the top of a clips folder (it has the marker) or of a drive.
        let top = std::env::temp_dir().join(format!("clipper-top-{}", std::process::id()));
        std::fs::create_dir_all(&top).unwrap();
        std::fs::write(top.join(crate::clips::MARKER), "").unwrap();
        let (d, n) = super::screenshot_place(&top.join("Old 2020-01-01 10-00-00.mp4"), "Old 2020-01-01 10-00-00").unwrap();
        assert_eq!((d, n.as_str()), (top.join("Screenshots"), "Screenshots"));
        std::fs::remove_dir_all(&top).ok();
        assert_eq!(at("/Old.mp4", "Old"), s("/Screenshots", "Screenshots"));
    }
}

#[cfg(test)]
mod tests {
    use super::base_name;

    /// Needs ffmpeg on the PATH (CI installs it).
    #[cfg(not(windows))]
    #[tokio::test]
    async fn copies_keep_their_track_names() {
        let Some(tools) = crate::tools::installed(std::path::Path::new("/")) else { return };
        let dir = std::env::temp_dir().join(format!("clipper-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, cut, joined) = (dir.join("a.mp4"), dir.join("cut.mp4"), dir.join("joined.mp4"));
        let mut c = crate::tools::command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=s=64x64:d=4:r=10", "-f", "lavfi", "-i", "sine=d=4", "-map", "0", "-map", "1", "-map", "1", "-map", "1",
            "-c:v", "mpeg4", "-g", "10", "-metadata:s:a:0", "title=Mix", "-metadata:s:a:1", "title=Game", "-metadata:s:a:2", "title=Mic"]).arg(&a);
        super::run(c).await.unwrap();
        super::tail_copy(&tools, &a, 2, &cut).await.unwrap();
        super::join_copy(&tools, &[a.clone(), cut.clone()], &joined).await.unwrap();
        for f in [&cut, &joined] {
            let names: Vec<String> = super::probe(&tools, f).await.unwrap().sources.into_iter().map(|t| t.name).collect();
            assert_eq!(names, ["Game", "Mic"]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn filmstrips_are_kept_and_old_ones_go() {
        let root = std::env::temp_dir().join(format!("clipper-strips-{}", std::process::id()));
        let make = |key: &str| {
            let work = root.join(format!("{key}.work"));
            std::fs::create_dir_all(&work).unwrap();
            let f = work.join("d00001.jpg");
            std::fs::write(&f, "x").unwrap();
            std::fs::write(work.join("s00001.jpg"), "x").unwrap();
            super::keep_strip(&root, key, &work, &[(0.5, f.to_string_lossy().into_owned())]).unwrap()
        };
        std::fs::create_dir_all(root.join("dead.work")).unwrap();
        for i in 0..super::KEEP_STRIPS + 2 {
            let s = make(&format!("k{i:02}"));
            assert!(s[0].0 == 0.5 && std::path::Path::new(&s[0].1).is_file());
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        assert!(super::kept_strip(&root, "k00").is_none() && super::kept_strip(&root, "k21").is_some());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), super::KEEP_STRIPS);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn names() {
        assert_eq!(base_name("Rocket League 2026-11-01 14-17-58"), "Rocket League");
        assert_eq!(base_name("Rocket League (edited) 2026-11-01 14-17-58"), "Rocket League");
        assert_eq!(base_name("2026-11-01 14-17-58"), "2026-11-01 14-17-58");
        assert_eq!(base_name("My clip"), "My clip");
    }
}

#[cfg(test)]
mod real_tests {
    /// cargo test editor_roundtrip -- --ignored --nocapture  (CLIPPER_TEST_CLIP, CLIPPER_TEST_OUT)
    #[tokio::test]
    #[ignore]
    async fn editor_roundtrip() {
        let (tools, out, info) = super::test_env().await;
        println!("{info:#?}");
        for (s, e) in [(1.0, 4.0), (0.0, info.duration)] {
            let req = super::ExportRequest { path: info.path.clone(), start: s, end: e, volumes: vec![0.5, 2.0, 1.0], target_mb: None, keep: vec![], fade: 0.0, ..Default::default() };
            let p = super::export(&tools, &out, &info, &req, |_| {}).await.unwrap();
            println!("exported {}", p.display());
        }
    }
}

#[cfg(test)]
mod fit_tests {
    /// cargo test editor_fit -- --ignored --nocapture  (CLIPPER_TEST_CLIP, CLIPPER_TEST_OUT)
    #[tokio::test]
    #[ignore]
    async fn editor_fit() {
        let (tools, out, info) = super::test_env().await;
        let req = super::ExportRequest { path: info.path.clone(), start: 0.0, end: info.duration, volumes: vec![], target_mb: Some(10.0), keep: vec![], fade: 0.0, ..Default::default() };
        let p = super::export(&tools, &out, &info, &req, |_| {}).await.unwrap();
        println!("fit {} -> {:.2} MB", p.display(), std::fs::metadata(&p).unwrap().len() as f64 / 1e6);
    }
}

/// Put clips after each other in one video (in the given order). Every part is
/// scaled to the first clip's size; only the Mix track is kept (clips can have
/// different source tracks).
pub async fn combine(tools: &Tools, out_dir: &Path, paths: &[PathBuf], progress: impl Fn(u32)) -> Result<PathBuf> {
    anyhow::ensure!(paths.len() >= 2, "Pick at least two clips");
    let (mut lens, mut sound, mut hdr) = (vec![], vec![], vec![]);
    let (mut w, mut h) = (0u32, 0u32);
    for (i, p) in paths.iter().enumerate() {
        let mut c = command(&tools.ffprobe);
        c.args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,width,height,color_transfer", "-of", "json"]).arg(p);
        let v: serde_json::Value = serde_json::from_slice(&run(c).await?.stdout)?;
        let d: f64 = v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).context("no duration")?;
        let streams = v["streams"].as_array().cloned().unwrap_or_default();
        // A clip without sound gets silence of its own length.
        sound.push(streams.iter().any(|s| s["codec_type"] == "audio"));
        // HDR clips are tone-mapped: the combined video is normal H.264, so mixed clips match.
        hdr.push(streams.iter().any(|s| s["codec_type"] == "video" && hdr_transfer(s["color_transfer"].as_str().unwrap_or(""))));
        if i == 0 {
            let vs = streams.iter().find(|s| s["codec_type"] == "video").context("no video")?;
            w = vs["width"].as_u64().unwrap_or(1920) as u32 & !1;
            h = vs["height"].as_u64().unwrap_or(1080) as u32 & !1;
        }
        lens.push(d);
    }
    let total: f64 = lens.iter().sum();
    let first = paths[0].file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let out = crate::clips::free_name(out_dir, &format!("{} (combined) {stamp}", base_name(&first)), Some("mp4"));
    let part = out.with_extension("part.mp4");

    let mut graph = String::new();
    for i in 0..paths.len() {
        graph += &format!(
            "[{i}:v:0]{}scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=60,format=yuv420p[v{i}];",
            to_sdr(hdr[i])
        );
        graph += &if sound[i] {
            format!("[{i}:a:0]aformat=sample_rates=48000:channel_layouts=stereo[a{i}];")
        } else {
            format!("anullsrc=r=48000:cl=stereo,atrim=duration={:.3}[a{i}];", lens[i])
        };
    }
    for i in 0..paths.len() {
        graph += &format!("[v{i}][a{i}]");
    }
    graph += &format!("concat=n={}:v=1:a=1[v][a]", paths.len());

    let fades = (file_fades(tools, &paths[0]).await.0, file_fades(tools, &paths[paths.len() - 1]).await.1);
    let gpu = crate::gpu::detect().ffmpeg_encoder();
    let encoders: Vec<&'static str> = if gpu == "libx264" { vec!["libx264"] } else { vec![gpu, "libx264"] };
    let mut last_err = String::new();
    for encoder in encoders {
        let mut c = command(&tools.ffmpeg);
        c.args(["-hide_banner", "-v", "error", "-y", "-progress", "pipe:1", "-nostats"]);
        for p in paths {
            c.args(["-hwaccel", "auto", "-i"]).arg(p);
        }
        c.args(["-filter_complex", &graph, "-map", "[v]", "-map", "[a]"]);
        c.args(video_args(encoder, Rate::Quality));
        // Its ends are the first clip's start and the last clip's end, fades included.
        let tag = if fades.0 > 0.0 || fades.1 > 0.0 { fades_comment(fades.0, fades.1) } else { String::new() };
        c.args(["-metadata".to_string(), format!("comment={tag}")]);
        c.args(["-c:a", "aac", "-b:a", "192k", "-metadata:s:a:0", "title=Mix", "-metadata:s:a:0", "handler_name=Mix",
                "-movflags", "+faststart", "-f", "mp4"]).arg(&part);
        let Some(err) = run_with_progress(c, total, &progress).await? else {
            std::fs::rename(&part, &out)?;
            progress(100);
            return Ok(out);
        };
        last_err = err;
        crate::clog!("combine with {encoder} failed: {last_err}");
        let _ = std::fs::remove_file(&part);
    }
    bail!("combining failed: {last_err}")
}

#[cfg(test)]
mod combine_tests {
    /// cargo test editor_combine -- --ignored --nocapture  (CLIPPER_TEST_CLIPS = a|b|c, CLIPPER_TEST_OUT)
    #[tokio::test]
    #[ignore]
    async fn editor_combine() {
        let clips: Vec<std::path::PathBuf> = std::env::var("CLIPPER_TEST_CLIPS").unwrap().split('|').map(Into::into).collect();
        let out = std::path::PathBuf::from(std::env::var("CLIPPER_TEST_OUT").unwrap());
        let tools = crate::tools::ensure(&out, |_| {}).await.unwrap();
        let p = super::combine(&tools, &out, &clips, |_| {}).await.unwrap();
        println!("combined {}", p.display());
    }
}

#[cfg(test)]
mod base_name_tests {
    #[test]
    fn non_ascii_names_do_not_panic() {
        assert_eq!(super::base_name("Rocket League 2026-11-01 14-17-58"), "Rocket League");
        assert_eq!(super::base_name("Résumé van de finale é"), "Résumé van de finale é");
        assert_eq!(super::base_name("Ölçek ü 2026-11-01 14-17-58"), "Ölçek ü");
        assert_eq!(super::base_name("ééééééééééééééééééééé"), "ééééééééééééééééééééé");
        assert_eq!(super::base_name("Goal (edited)"), "Goal");
    }
}

#[cfg(test)]
mod keep_tests {
    use super::{keep_ranges, parse_rate, ExportRequest};
    fn req(start: f64, end: f64, keep: Vec<(f64, f64)>) -> ExportRequest {
        ExportRequest { path: String::new(), start, end, volumes: vec![], target_mb: None, keep, fade: 0.0, ..Default::default() }
    }
    #[test]
    fn ranges() {
        assert_eq!(keep_ranges(&req(1.0, 9.0, vec![]), 10.0), vec![(1.0, 9.0)]);
        // clamped to the trim, sorted, touching parts merged, slivers dropped
        assert_eq!(keep_ranges(&req(1.0, 9.0, vec![(5.0, 12.0), (0.0, 3.0), (3.0, 4.0), (4.5, 4.55)]), 10.0),
                   vec![(1.0, 4.0), (5.0, 9.0)]);
        assert!(keep_ranges(&req(0.0, 10.0, vec![(20.0, 30.0)]), 10.0).is_empty());
    }
    #[test]
    fn rates() {
        assert_eq!(parse_rate("60/1"), Some(60.0));
        assert!((parse_rate("60000/1001").unwrap() - 59.94).abs() < 0.01);
        assert_eq!(parse_rate("0/0"), None);
    }
}

#[cfg(test)]
mod cut_tests {
    /// cargo test editor_cut -- --ignored --nocapture  (CLIPPER_TEST_CLIP, CLIPPER_TEST_OUT)
    #[tokio::test]
    #[ignore]
    async fn editor_cut() {
        let (tools, out, info) = super::test_env().await;
        let d = info.duration;
        let req = super::ExportRequest {
            path: info.path.clone(), start: 0.5, end: d - 0.5, volumes: vec![1.0, 0.5, 2.0], target_mb: None,
            keep: vec![(0.5, d * 0.3), (d * 0.5, d * 0.7), (d * 0.8, d - 0.5)], fade: 0.5, ..Default::default()
        };
        let p = super::export(&tools, &out, &info, &req, |_| {}).await.unwrap();
        println!("cut {} (expected {:.2} s)", p.display(), d * 0.3 - 0.5 + d * 0.2 + d * 0.2 - 0.5);
        let f = super::save_frame(&tools, &info, d / 2.0).await.unwrap();
        println!("frame {}", f.display());
    }
}

#[cfg(test)]
mod perf_tests {
    /// cargo test editor_perf -- --ignored --nocapture  (CLIPPER_TEST_CLIP, CLIPPER_TEST_OUT)
    #[tokio::test]
    #[ignore]
    async fn editor_perf() {
        let (tools, out, info) = super::test_env().await;
        let d = info.duration;
        assert!(d > 40.0, "editor_perf needs a test clip longer than 40 s (the cut case would be a plain trim)");
        let cases = [
            ("trim", vec![], 0.0),
            ("cut", vec![(5.0, 20.0), (30.0, d - 5.0)], 0.0),
            ("trim+fade", vec![], 0.5),
        ];
        for (name, keep, fade) in cases {
            let req = super::ExportRequest {
                path: info.path.clone(), start: 5.0, end: d - 5.0, volumes: vec![], target_mb: None, keep, fade, ..Default::default()
            };
            let t0 = std::time::Instant::now();
            let p = super::export(&tools, &out, &info, &req, |_| {}).await.unwrap();
            println!("{name}: {:.1} s -> {}", t0.elapsed().as_secs_f64(), p.display());
        }
    }
}

#[cfg(all(test, not(windows)))]
mod camera_tests {
    use super::*;

    /// The camera lands on its place, at its time, in cut and uncut clips; loose it is cut the same way.
    #[tokio::test]
    async fn the_camera_in_the_picture() {
        let t = crate::testutil::TempDir::new("camexport");
        let tools = Tools { ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into() };
        let (clip, file) = (t.join("clip.mp4"), t.join("cam.mp4"));
        let mut a = command(Path::new("ffmpeg"));
        a.args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=6", "-f", "lavfi", "-i", "sine=d=6", "-pix_fmt", "yuv420p", "-shortest"]).arg(&clip);
        run(a).await.unwrap();
        // Camera: grey for 2 s, then white; it began 1 s into the clip.
        let mut b = command(Path::new("ffmpeg"));
        b.args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=gray:s=320x180:r=10:d=2", "-f", "lavfi", "-i", "color=white:s=320x180:r=10:d=2",
            "-filter_complex", "[0][1]concat=n=2", "-pix_fmt", "yuv420p", "-g", "15"]).arg(&file);
        run(b).await.unwrap();
        let info = open(&tools, &t.join("cache"), &clip).await.unwrap();
        let cam = crate::camera::Cam { file, offset: 1.0, place: None };
        // Brightness at a spot (part of the picture) and time.
        let at = |f: PathBuf, x: f64, y: f64, s: f64| { let tools = tools.ffmpeg.clone(); async move {
            let mut c = command(&tools);
            c.args(["-v", "error", "-ss", &format!("{s}"), "-i"]).arg(f)
                .args(["-frames:v", "1", "-vf", &format!("crop=2:2:iw*{x}:ih*{y},format=gray"), "-f", "rawvideo", "-"]);
            run(c).await.unwrap().stdout[0]
        } };
        let place = crate::camera::Place { x: 0.5, y: 0.9, w: 0.25 }; // too low: it moves up to 0.75
        let req = |keep: Vec<(f64, f64)>, camera| ExportRequest { path: info.path.clone(), start: 0.0, end: 6.0, keep, camera, cam: Some(cam.clone()), ..Default::default() };
        let whole = export(&tools, &t, &info, &req(vec![], Some(place)), |_| {}).await.unwrap();
        let v = [at(whole.clone(), 0.6, 0.8, 0.5).await, at(whole.clone(), 0.6, 0.8, 2.0).await, at(whole.clone(), 0.6, 0.8, 4.0).await,
            at(whole.clone(), 0.6, 0.8, 5.5).await, at(whole.clone(), 0.6, 0.7, 4.0).await, at(whole.clone(), 0.45, 0.8, 4.0).await];
        assert!(v[0] < 25 && (90..170).contains(&v[1]) && v[2] > 220 && v[3] < 25 && v[4] < 25 && v[5] < 25, "{v:?}");
        // 1.5-2.5 (grey) and 3.5-4.5 (white) kept.
        let parts = vec![(1.5, 2.5), (3.5, 4.5)];
        let cut = export(&tools, &t, &info, &req(parts.clone(), Some(place)), |_| {}).await.unwrap();
        let v = [at(cut.clone(), 0.6, 0.8, 0.5).await, at(cut, 0.6, 0.8, 1.5).await];
        assert!((90..170).contains(&v[0]) && v[1] > 220, "{v:?}");
        // A cut between two camera pictures: the first frame has the camera, too.
        let between = export(&tools, &t, &info, &req(vec![(1.53, 2.5)], Some(place)), |_| {}).await.unwrap();
        let v = at(between, 0.6, 0.8, 0.0).await;
        assert!((90..170).contains(&v), "{v}");
        let loose = t.join("loose.mp4");
        cut_camera(&tools, &cam, &[(0.0, 2.0), (3.5, 4.5)], &loose).await.unwrap();
        let v = [at(loose.clone(), 0.5, 0.5, 0.5).await, at(loose.clone(), 0.5, 0.5, 1.5).await, at(loose, 0.5, 0.5, 2.5).await];
        assert!(v[0] < 25 && (90..170).contains(&v[1]) && v[2] > 220, "{v:?}");
    }
}

#[cfg(all(test, not(windows)))]
mod quick_editor_tests {
    use super::*;

    async fn ff(args: &str, out: &Path) {
        let mut c = command(Path::new("ffmpeg"));
        c.args(["-v", "error", "-y"]).args(args.split(' ')).arg(out);
        run(c).await.unwrap();
    }
    /// How loud one tone is on a track (dB), from `at` for half a second. 440 Hz = the game, 880 Hz = the mic.
    async fn loud(f: &Path, track: usize, at: f64, tone: u32) -> f64 {
        let mut c = command(Path::new("ffmpeg"));
        c.args(["-ss", &at.to_string(), "-t", "0.5", "-i"]).arg(f).args(["-map", &format!("0:a:{track}"), "-af", &format!("bandpass=f={tone}:width_type=h:w=20,bandpass=f={tone}:width_type=h:w=20,volumedetect"), "-f", "null", "-"]);
        let e = String::from_utf8_lossy(&run(c).await.unwrap().stderr).into_owned();
        e.split("mean_volume: ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()
    }

    /// Cut, volumes, fade, a size limit and combining, on a clip as Clipper records it.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_the_quick_editor_makes() {
        let t = crate::testutil::TempDir::new("quick");
        let tools = Tools { ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into() };
        let (clip, mute) = (t.join("Portal 2026-12-01 10-00-00.mp4"), t.join("mute.mp4"));
        // Red for 4 s, then blue. Tracks: Mix (both tones), Game, Mic.
        ff("-f lavfi -i color=red:s=640x360:r=30:d=4 -f lavfi -i color=blue:s=640x360:r=30:d=4 -f lavfi -i sine=440:d=8:r=48000 -f lavfi -i sine=880:d=8:r=48000 -filter_complex [0][1]concat=n=2[v];[2]asplit[g][g2];[3]asplit[m][m2];[g2][m2]amix[x] -map [v] -map [x] -map [g] -map [m] -metadata:s:a:0 handler_name=Mix -metadata:s:a:1 handler_name=Game -metadata:s:a:2 handler_name=Mic -pix_fmt yuv420p -g 30 -c:a aac", &clip).await;
        ff("-f lavfi -i color=white:s=320x240:r=30:d=2 -pix_fmt yuv420p", &mute).await;
        let info = open(&tools, &t.join("cache"), &clip).await.unwrap();
        assert_eq!(info.sources.len(), 2, "Game and Mic have their own volume");
        let base = ExportRequest { path: info.path.clone(), start: 0.0, end: info.duration, ..Default::default() };

        // 1-2 s (red) and 5-7 s (blue) kept, the game silent.
        let cut = export(&tools, &t, &info, &ExportRequest { keep: vec![(1.0, 2.0), (5.0, 7.0)], volumes: vec![0.0, 1.0], ..base.clone() }, |_| {}).await.unwrap();
        let i = open(&tools, &t.join("cache2"), &cut).await.unwrap();
        assert!((i.duration - 3.0).abs() < 0.1, "{} s", i.duration);
        assert_eq!(i.sources.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), info.sources.iter().map(|s| s.name.clone()).collect::<Vec<_>>());
        // The Mix follows the volumes; the game's own track stays as it was, for a next edit.
        let (game, mic, own) = (loud(&cut, 0, 1.0, 440).await, loud(&cut, 0, 1.0, 880).await, loud(&cut, 1, 1.0, 440).await);
        assert!(game < mic - 30.0 && mic > -35.0 && own > -35.0, "in the Mix: game {game}, mic {mic}; the game's own track {own}");
        let (red, blue) = (luma_at(&tools, &cut, 0.5).await, luma_at(&tools, &cut, 2.0).await);
        assert!(red > blue + 20.0, "red {red}, blue {blue}");

        // The size limit holds, and the whole clip is still there.
        let fit = export(&tools, &t, &info, &ExportRequest { target_mb: Some(0.5), ..base.clone() }, |_| {}).await.unwrap();
        assert!(std::fs::metadata(&fit).unwrap().len() <= 500_000 && (probe(&tools, &fit).await.unwrap().duration - 8.0).abs() < 0.1);

        // Faded twice is faded once.
        let once = export(&tools, &t, &info, &ExportRequest { fade: 0.5, ..base.clone() }, |_| {}).await.unwrap();
        let i1 = probe(&tools, &once).await.unwrap();
        let twice = export(&tools, &t, &i1, &ExportRequest { path: i1.path.clone(), fade: 0.5, ..base }, |_| {}).await.unwrap();
        let (a, b) = (luma_at(&tools, &once, 0.25).await, luma_at(&tools, &twice, 0.25).await);
        assert!((a - b).abs() <= 6.0, "fade applied twice: {a} and {b}");

        // Together with a clip of another shape and without sound.
        let both = combine(&tools, &t, &[clip.clone(), mute], |_| {}).await.unwrap();
        let i = probe(&tools, &both).await.unwrap();
        assert!((i.duration - 10.0).abs() < 0.15 && (i.width, i.height) == (640, 360), "{} s, {}x{}", i.duration, i.width, i.height);
        assert!(loud(&both, 0, 1.0, 440).await > -40.0 && loud(&both, 0, 9.0, 440).await < -60.0);
        assert!(clip.is_file(), "the clip itself stays");
    }
}
