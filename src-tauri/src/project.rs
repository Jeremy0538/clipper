//! The editor's videos (0.10): one folder per project in `<data>/projects/<id>/` with
//! `project.json`, older versions, and the photos and sounds that were added. The page
//! owns the document (ui/studio.js); this file keeps it safe. A month's video has the
//! month as its id ("2026-11").

use crate::{editor, i18n, inbox, render, tools, AppState};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, State};

/// A version is kept at most this often while working, and this many of them;
/// older ones thin out to one a day.
const VERSION_EVERY: u64 = 5 * 60;
const VERSIONS: usize = 40;
const DAYS: usize = 60;

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("projects")
}

/// Ids come from the page: only what this file makes itself.
fn dir_of(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    let ok = (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if ok { Ok(root(data_dir).join(id)) } else { Err("bad project".into()) }
}

#[derive(Serialize, Clone)]
pub struct Entry {
    id: String,
    name: String,
    month: String,
    modified: u64,
    /// Frames.
    len: i64,
    /// Ids of friends' clips on the timeline.
    clips: Vec<String>,
    /// The user's own clips and cameras in the video (paths): they stay where they are, no copy.
    files: Vec<String>,
    /// The clip this video was started with in the quick editor.
    source: String,
    /// The last exported video, while the file is there; `fresh`: nothing changed on the timeline since.
    file: String,
    fresh: bool,
}

/// What a video looks like, without its name and what the editor only remembers.
fn looks(v: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() { for k in ["name", "month", "known", "rows"] { o.remove(k); } }
    Sha256::digest(v.to_string().as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}
/// `exported.json` in the project's folder: which file it became, and how it looked then.
fn exported(dir: &Path, v: &Value) -> (String, bool) {
    let e: Value = std::fs::read(dir.join("exported.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let file = e["file"].as_str().filter(|f| Path::new(f).is_file()).unwrap_or("");
    (file.into(), !file.is_empty() && e["looks"] == looks(v).as_str())
}

fn entry(id: &str, v: &Value, modified: u64) -> Entry {
    let (mut clips, mut files, mut seen) = (vec![], vec![], HashSet::new());
    // Switched off, but kept: a clip that stepped aside, with what lay on it.
    let aside = v["aside"].as_array().into_iter().flatten().flat_map(|a| std::iter::once(&a["i"]).chain(a["on"].as_array().into_iter().flatten()));
    for it in ["items", "layers"].iter().flat_map(|k| v[*k].as_array().into_iter().flatten()).chain(aside) {
        let Some(m) = it["m"].as_str().map(|m| &v["media"][m]) else { continue };
        if let Some(c) = m["clip"].as_str() {
            if seen.insert(c) { clips.push(c.to_string()) }
        } else if let Some(p) = m["path"].as_str().filter(|_| m["own"] == true || m["camera_of"].is_string()) {
            if seen.insert(p) { files.push(p.to_string()) }
        }
    }
    Entry {
        id: id.into(), name: v["name"].as_str().unwrap_or(id).into(), month: v["month"].as_str().unwrap_or("").into(), modified,
        len: v["items"].as_array().into_iter().flatten().filter_map(|i| i["len"].as_i64()).sum(), clips, files,
        source: v["source"]["path"].as_str().unwrap_or("").into(),
        file: String::new(), fresh: false,
    }
}

fn secs(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn versions(dir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = std::fs::read_dir(dir.join("versions")).into_iter().flatten().flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v
}

fn read(p: &Path) -> Option<Value> {
    serde_json::from_slice::<Value>(&std::fs::read(p).ok()?).ok().filter(|v| v["items"].is_array())
}

/// The project, or its newest version that can still be read.
fn load(dir: &Path) -> Option<Value> {
    read(&dir.join("project.json")).or_else(|| {
        let v = versions(dir).into_iter().find_map(|t| read(&dir.join("versions").join(format!("{t}.json"))));
        if v.is_some() { crate::clog!("ERROR project {} was unreadable: an older version opened", dir.display()) }
        v
    })
}

fn save(dir: &Path, data: &Value, now: u64) -> Result<(), String> {
    // What can't be exported isn't saved over something that can.
    render::parse(data).map_err(|e| format!("{e:#}"))?;
    let file = dir.join("project.json");
    let old = dir.join("versions");
    std::fs::create_dir_all(&old).map_err(|e| e.to_string())?;
    let have = versions(dir);
    if have.first().is_none_or(|t| now >= t + VERSION_EVERY) && read(&file).is_some() {
        let _ = std::fs::copy(&file, old.join(format!("{now}.json")));
        let mut days = HashSet::new();
        for (i, t) in have.iter().enumerate() {
            if i + 1 >= VERSIONS && (!days.insert(t / 86_400) || days.len() > DAYS) {
                let _ = std::fs::remove_file(old.join(format!("{t}.json")));
            }
        }
    }
    let tmp = dir.join("project.json.tmp");
    (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(data)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, &file)
    })().map_err(|e: std::io::Error| i18n::tf("Your video couldn't be saved: {error}", &[("error", &e)]))
}

fn list(data_dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = std::fs::read_dir(root(data_dir)).into_iter().flatten().flatten()
        .filter_map(|e| {
            let (id, dir) = (e.file_name().into_string().ok()?, e.path());
            dir_of(data_dir, &id).ok()?;
            let v = load(&dir)?;
            let (file, fresh) = exported(&dir, &v);
            Some(Entry { file, fresh, ..entry(&id, &v, secs(&dir.join("project.json"))) })
        }).collect();
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

/// Which friends' clips are in a video, and in which: for "already used".
static USED: Mutex<Option<Used>> = Mutex::new(None);
#[derive(Clone, Default)]
struct Used {
    clips: HashMap<String, String>,
    /// The user's own clips, by `clips::fav_key`.
    files: HashMap<String, String>,
}
fn in_videos(data_dir: &Path) -> Used {
    USED.lock().unwrap().get_or_insert_with(|| {
        let mut u = Used::default();
        for e in list(data_dir).into_iter().rev() {
            u.clips.extend(e.clips.into_iter().map(|c| (c, e.name.clone())));
            u.files.extend(e.files.iter().map(|f| (crate::clips::fav_key(f), e.name.clone())));
        }
        u
    }).clone()
}
pub fn used(data_dir: &Path) -> HashMap<String, String> {
    in_videos(data_dir).clips
}
/// The user's own clips that are in a video (`clips::fav_key` → the video's name).
pub fn used_files(data_dir: &Path) -> HashMap<String, String> {
    in_videos(data_dir).files
}

/// Every own clip and camera that a video uses, by its path.
pub fn own_files(data_dir: &Path) -> Vec<PathBuf> {
    list(data_dir).into_iter().flat_map(|e| e.files).map(PathBuf::from).collect()
}

/// Held while a project is read, changed and written.
static SAVING: Mutex<()> = Mutex::new(());
/// Clips that got another place since Clipper started: a page that had the video open meanwhile
/// may still save the old one.
static MOVED: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

/// Files that were moved, where `v` (a project, or its `exported.json`) names them. True: something changed.
fn follow(v: &mut Value, to: &HashMap<String, PathBuf>) -> bool {
    let mut hit = false;
    // The old file is gone; `fav_key` still gives the key it had.
    let mut new = |p: &mut Value| {
        let Some(old) = p.as_str().filter(|p| !Path::new(p).is_file()) else { return };
        if let Some(q) = to.get(&crate::clips::fav_key(old)) { *p = q.to_string_lossy().into_owned().into(); hit = true; }
    };
    for m in v["media"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) { if let Some(p) = m.get_mut("path") { new(p) } }
    if let Some(p) = v.get_mut("source").and_then(|s| s.get_mut("path")) { new(p) }
    if let Some(p) = v.get_mut("file") { new(p) }
    hit
}

/// Clips got another name or folder: (`clips::fav_key` of the old path, new path). The videos
/// they are in follow, older versions too.
pub fn moved_many(data_dir: &Path, moves: &[(String, PathBuf)]) {
    if moves.is_empty() { return }
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let to: HashMap<String, PathBuf> = moves.iter().cloned().collect();
    {
        let mut all = MOVED.lock().unwrap();
        let all = all.get_or_insert_with(HashMap::new);
        // Moved for the second time: the first old place leads to the newest one too.
        for p in all.values_mut() { if let Some(q) = to.get(&crate::clips::fav_key(&p.to_string_lossy())) { *p = q.clone() } }
        all.extend(to.clone());
    }
    for dir in std::fs::read_dir(root(data_dir)).into_iter().flatten().flatten().map(|e| e.path()) {
        let old = std::fs::read_dir(dir.join("versions")).into_iter().flatten().flatten().map(|e| e.path());
        for f in [dir.join("project.json"), dir.join("exported.json")].into_iter().chain(old).filter(|f| f.extension().is_some_and(|e| e == "json")) {
            let Some(mut v) = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            let was = f.ends_with("project.json").then(|| looks(&v));
            if !follow(&mut v, &to) { continue }
            let time = std::fs::metadata(&f).and_then(|m| m.modified());
            inbox::save_json(&f, &v);
            // Not worked on now: the list keeps its order.
            if let (Ok(t), Ok(o)) = (time, std::fs::File::options().write(true).open(&f)) { let _ = o.set_modified(t); }
            // What is exported looks the same after a move: the video isn't "changed since".
            let ex = dir.join("exported.json");
            if let Some(mut e) = was.and_then(|w| serde_json::from_slice::<Value>(&std::fs::read(&ex).ok()?).ok().filter(|e| e["looks"] == w.as_str())) {
                e["looks"] = looks(&v).into();
                inbox::save_json(&ex, &e);
            }
        }
    }
    *USED.lock().unwrap() = None;
}
fn changed(app: &AppHandle) {
    *USED.lock().unwrap() = None;
    let _ = app.emit("projects", ());
}

/// Files the page may ask about: the user's clips, what came in, and what is in a project.
fn checked(st: &AppState, path: &str) -> Result<PathBuf, String> {
    let p = std::fs::canonicalize(path).map_err(|_| i18n::t("This file is gone"))?;
    let ok = [st.sharing.inbox.dir(), root(&st.obs.data_dir), crate::camera::Cams::new(&st.obs.data_dir).dir()].iter()
        .filter_map(|d| std::fs::canonicalize(d).ok()).any(|d| p.starts_with(d));
    if (ok && p.is_file()) || crate::clips::checked_in(&st.clip_dirs(), path).is_ok() { Ok(PathBuf::from(path)) } else { Err("not allowed".into()) }
}

async fn tools_of(st: &AppState) -> Result<tools::Tools, String> {
    tools::ensure(&st.obs.data_dir, |_| {}).await
        .map_err(|e| i18n::tf("Could not get ffmpeg: {error}", &[("error", &format!("{e:#}"))]))
}

// ---------- the document ----------

#[tauri::command(async)]
pub fn project_list(state: State<'_, AppState>) -> Vec<Entry> {
    list(&state.obs.data_dir)
}

/// None: this project doesn't exist yet.
#[tauri::command(async)]
pub fn project_load(state: State<'_, AppState>, id: String) -> Result<Option<Value>, String> {
    let dir = dir_of(&state.obs.data_dir, &id)?;
    let Some(mut v) = load(&dir) else { return Ok(None) };
    // Clips are known by their content: the inbox knows where the file is now.
    let view = state.sharing.inbox.view().clips;
    let cams: HashMap<String, String> = view.iter().filter(|c| !c.camera_path.is_empty()).map(|c| (c.clip.id.clone(), c.camera_path.clone())).collect();
    let inbox: HashMap<String, String> = view.into_iter().map(|c| (c.clip.id, c.path)).collect();
    for m in v["media"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        if let Some(p) = m["clip"].as_str().and_then(|c| inbox.get(c)) { m["path"] = p.clone().into() }
        if let Some(p) = m["camera_of"].as_str().and_then(|c| cams.get(c)) { m["path"] = p.clone().into() }
        m["gone"] = (!Path::new(m["path"].as_str().unwrap_or("")).is_file()).into();
    }
    Ok(Some(v))
}

#[tauri::command(async)]
pub fn project_save(app: AppHandle, state: State<'_, AppState>, id: String, mut data: Value) -> Result<(), String> {
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir_of(&state.obs.data_dir, &id)?;
    let before = read(&dir.join("project.json")).map(|v| { let e = entry(&id, &v, 0); (e.name, e.clips, e.files) });
    if let Some(to) = MOVED.lock().unwrap().as_ref() { follow(&mut data, to); }
    save(&dir, &data, inbox::now()).inspect_err(|e| crate::clog!("ERROR project {id}: {e}"))?;
    let e = entry(&id, &data, 0);
    if before != Some((e.name, e.clips, e.files)) { changed(&app) }
    Ok(())
}

/// Moved aside, not gone: it stays in `projects-removed`.
#[tauri::command(async)]
pub fn project_delete(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let dir = dir_of(&state.obs.data_dir, &id)?;
    let bin = state.obs.data_dir.join("projects-removed");
    std::fs::create_dir_all(&bin).and_then(|_| std::fs::rename(&dir, bin.join(format!("{id}-{}", inbox::now())))).map_err(|e| e.to_string())?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn project_rename(app: AppHandle, state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() { return Ok(()) }
    let dir = dir_of(&state.obs.data_dir, &id)?;
    let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = load(&dir).ok_or("no project")?;
    v["name"] = name.into();
    save(&dir, &v, inbox::now())?;
    changed(&app);
    Ok(())
}

/// A copy under another name; its id.
#[tauri::command(async)]
pub fn project_copy(app: AppHandle, state: State<'_, AppState>, id: String, name: String) -> Result<String, String> {
    let (from, new) = (dir_of(&state.obs.data_dir, &id)?, format!("p-{}", inbox::now()));
    let to = dir_of(&state.obs.data_dir, &new)?;
    let v = load(&from).ok_or("no project")?;
    std::fs::create_dir_all(to.join("media")).map_err(|e| e.to_string())?;
    for f in std::fs::read_dir(from.join("media")).into_iter().flatten().flatten() {
        std::fs::copy(f.path(), to.join("media").join(f.file_name())).map_err(|e| e.to_string())?;
    }
    // Its own photos and sounds are the copied ones.
    let mut v = v;
    for m in v["media"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        let own = m["path"].as_str().map(PathBuf::from).filter(|p| p.starts_with(&from)).and_then(|p| Some(to.join("media").join(p.file_name()?)));
        if let Some(p) = own { m["path"] = p.to_string_lossy().into_owned().into() }
    }
    v["name"] = name.into();
    v["month"] = "".into(); // friends' new clips go to the first one
    save(&to, &v, inbox::now())?;
    changed(&app);
    Ok(new)
}

#[tauri::command(async)]
pub fn project_versions(state: State<'_, AppState>, id: String) -> Result<Vec<u64>, String> {
    Ok(versions(&dir_of(&state.obs.data_dir, &id)?))
}

#[tauri::command(async)]
pub fn project_version(state: State<'_, AppState>, id: String, at: u64) -> Result<Value, String> {
    read(&dir_of(&state.obs.data_dir, &id)?.join("versions").join(format!("{at}.json"))).ok_or_else(|| i18n::t("This version can't be opened"))
}

// ---------- photos, sounds, other videos ----------

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
const SOUNDS: &[&str] = &["mp3", "wav", "m4a", "aac", "ogg", "opus", "flac"];
const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "webm"];

fn kind_of(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_str()?.to_lowercase();
    [(PICTURES, "image"), (SOUNDS, "audio"), (VIDEOS, "video")].into_iter().find(|(l, _)| l.contains(&e.as_str())).map(|(_, k)| k)
}

/// The user picks files; they are copied into the project, so they can't go missing later.
#[tauri::command]
pub async fn project_import(app: AppHandle, state: State<'_, AppState>, id: String, sound: bool) -> Result<Vec<Value>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dir = dir_of(&state.obs.data_dir, &id)?.join("media");
    let (tx, rx) = tokio::sync::oneshot::channel();
    let d = app.dialog().file();
    let d = if sound { d.set_title(i18n::t("Add sound")).add_filter(i18n::t("Sound"), SOUNDS) }
        else { d.set_title(i18n::t("Add photos or videos")).add_filter(i18n::t("Photos and videos"), &[PICTURES, VIDEOS].concat()) };
    d.pick_files(move |f| { let _ = tx.send(f); });
    let files = rx.await.ok().flatten().unwrap_or_default();
    if files.is_empty() { return Ok(vec![]) }
    let tools = tools_of(&state).await?;
    let mut out = vec![];
    for f in files {
        let Ok(p) = f.into_path() else { continue };
        out.push(import(&tools, &dir, &p).await.map_err(|e| {
            crate::clog!("ERROR import: {e:#}");
            i18n::tf("{name} can't be opened", &[("name", &p.file_name().unwrap_or_default().to_string_lossy())])
        })?);
    }
    Ok(out)
}

async fn import(tools: &tools::Tools, dir: &Path, p: &Path) -> anyhow::Result<Value> {
    let kind = kind_of(p).ok_or_else(|| anyhow::anyhow!("unknown kind"))?;
    let mut v = probe(tools, p, kind).await?;
    tokio::fs::create_dir_all(dir).await?;
    let (stem, ext) = (p.file_stem().unwrap_or_default().to_string_lossy(), p.extension().unwrap_or_default().to_string_lossy().to_lowercase());
    let to = crate::clips::free_name(dir, &crate::clips::sanitize(&stem), Some(&ext));
    let (from, dst) = (p.to_path_buf(), to.clone());
    if kind == "image" && tokio::task::spawn_blocking(move || upright(&from, &dst)).await? { v = probe(tools, &to, kind).await? }
    else { tokio::fs::copy(p, &to).await?; }
    v["path"] = to.to_string_lossy().into_owned().into();
    v["name"] = stem.into_owned().into();
    Ok(v)
}

/// A phone's upright photo lies on its side in the file, with a note to turn it. Not every
/// program reads that note, so the project gets a copy that is turned. False: nothing to turn.
fn upright(p: &Path, to: &Path) -> bool {
    use image::ImageDecoder;
    let turn = || -> Option<()> {
        let r = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
        let format = r.format()?;
        let mut d = r.into_decoder().ok()?;
        let how = d.orientation().ok().filter(|o| *o != image::metadata::Orientation::NoTransforms)?;
        let mut i = image::DynamicImage::from_decoder(d).ok()?;
        i.apply_orientation(how);
        let mut f = std::io::BufWriter::new(std::fs::File::create(to).ok()?);
        let done = if format == image::ImageFormat::Jpeg { i.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 95)) } else { i.write_to(&mut f, format) };
        done.ok().and_then(|_| std::io::Write::flush(&mut f).ok())
    };
    turn().is_some()
}

// ---------- the camera ----------

fn cam_file(data_dir: &Path, id: &str, rec: &str) -> Result<PathBuf, String> {
    if !(1..=20).contains(&rec.len()) || !rec.bytes().all(|b| b.is_ascii_alphanumeric()) { return Err("bad recording".into()) }
    Ok(dir_of(data_dir, id)?.join("media").join(format!("cam-{rec}.webm")))
}

/// The next second of a camera recording, as the page's recorder made it.
#[tauri::command]
pub fn project_cam(state: State<'_, AppState>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    use std::io::Write;
    let head = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let f = cam_file(&state.obs.data_dir, head("x-project"), head("x-rec"))?;
    let tauri::ipc::InvokeBody::Raw(b) = request.body() else { return Err("no data".into()) };
    std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::File::options().create(true).append(true).open(&f)?.write_all(b))
        .map_err(|e| i18n::tf("The recording can't be saved: {err}", &[("err", &e.to_string())]))
}

#[tauri::command]
pub async fn project_cam_done(state: State<'_, AppState>, id: String, rec: String) -> Result<Value, String> {
    let f = cam_file(&state.obs.data_dir, &id, &rec)?;
    let r = keep_cam(&tools_of(&state).await?, &f).await;
    r.map_err(|e| { crate::clog!("ERROR camera: {e:#}"); i18n::t("The recording couldn't be saved. Try again.") })
}

/// Recordings that a crash cut off.
#[tauri::command]
pub async fn project_cam_left(state: State<'_, AppState>, id: String) -> Result<Vec<Value>, String> {
    let dir = dir_of(&state.obs.data_dir, &id)?.join("media");
    let left: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "webm") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("cam-"))).collect();
    let mut out = vec![];
    for f in left {
        match keep_cam(&tools_of(&state).await?, &f).await {
            Ok(v) => out.push(v),
            Err(e) => {
                crate::clog!("ERROR a camera recording that was cut off can't be read: {e:#}");
                let _ = std::fs::rename(&f, f.with_extension("broken")); // not again at every start
            }
        }
    }
    Ok(out)
}

/// The browser's recording (no length, frames when they came) as a normal 60 fps video.
async fn keep_cam(tools: &tools::Tools, f: &Path) -> anyhow::Result<Value> {
    let out = f.with_extension("mp4");
    let mut last = None;
    for enc in ["h264_nvenc", "h264_amf", "h264_qsv", "libx264"] {
        let mut c = tools::command(&tools.ffmpeg);
        c.args(["-hide_banner", "-v", "error", "-y", "-i"]).arg(f)
            .args(["-map", "0:v:0", "-map", "0:a:0?", "-vf", "fps=60,scale=trunc(iw/2)*2:trunc(ih/2)*2,format=yuv420p", "-af", "aresample=48000:async=1:first_pts=0"])
            .args(editor::video_args(enc, editor::Rate::Quality)).args(["-c:a", "aac", "-b:a", "192k", "-metadata:s:a:0", "title=", "-movflags", "+faststart"]).arg(&out);
        last = editor::run(c).await.err();
        if last.is_none() { break }
    }
    if let Some(e) = last { let _ = std::fs::remove_file(&out); return Err(e) }
    let mut v = probe(tools, &out, "video").await?;
    v["path"] = out.to_string_lossy().into_owned().into();
    let _ = std::fs::remove_file(f);
    Ok(v)
}

/// What the timeline has to know about a file.
async fn probe(tools: &tools::Tools, p: &Path, kind: &str) -> anyhow::Result<Value> {
    let mut c = tools::command(&tools.ffprobe);
    c.args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,width,height,color_transfer:stream_tags=name,title,handler_name:stream_side_data=rotation:stream_disposition=attached_pic", "-of", "json"]).arg(p);
    let v: Value = serde_json::from_slice(&editor::run(c).await?.stdout)?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let picture = streams.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    let sounds: Vec<&Value> = streams.iter().filter(|s| s["codec_type"] == "audio").collect();
    anyhow::ensure!(if kind == "audio" { !sounds.is_empty() } else { picture.is_some() }, "nothing to show");
    let dur: f64 = v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0);
    anyhow::ensure!(kind == "image" || dur > 0.02, "no length");
    let p0 = picture.cloned().unwrap_or_default();
    let (mut w, mut h) = (p0["width"].as_u64().unwrap_or(0), p0["height"].as_u64().unwrap_or(0));
    // A phone's upright video is stored lying down.
    let turned = p0["side_data_list"].as_array().into_iter().flatten().filter_map(|s| s["rotation"].as_i64()).any(|r| r % 180 != 0);
    if turned { std::mem::swap(&mut w, &mut h) }
    Ok(serde_json::json!({
        "kind": kind, "dur": dur, "w": w, "h": h, "hdr": p0["color_transfer"] == "smpte2084",
        "tracks": sounds.iter().enumerate().map(|(i, s)| editor::track_name(i, &s["tags"], sounds.len())).collect::<Vec<_>>(),
    }))
}

#[tauri::command]
pub async fn project_probe(state: State<'_, AppState>, path: String) -> Result<Value, String> {
    let p = checked(&state, &path)?;
    let tools = tools_of(&state).await?;
    let mut v = probe(&tools, &p, kind_of(&p).unwrap_or("video")).await.map_err(|e| format!("{e:#}"))?;
    // One of the user's own clips: its real place (that is how a rename finds it), and its camera.
    if let Ok(own) = crate::clips::checked_in(&state.clip_dirs(), &path) {
        v["path"] = own.to_string_lossy().into_owned().into();
        if let Some(c) = crate::camera::Cams::new(&state.obs.data_dir).of(&own) {
            if let Ok(mut cam) = probe(&tools, &c.file, "video").await {
                cam["path"] = c.file.to_string_lossy().into_owned().into();
                cam["offset"] = c.offset.into();
                v["own_cam"] = cam;
            }
        }
    }
    Ok(v)
}

/// Two ffmpegs at a time for the timeline's pictures, so playing stays smooth.
static PICTURES_AT_ONCE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

fn cached(st: &AppState, p: &Path, what: &str, ext: &str) -> Result<PathBuf, String> {
    use std::hash::{Hash, Hasher};
    let m = std::fs::metadata(p).map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (p, m.len(), secs(p), what).hash(&mut h);
    let dir = st.obs.data_dir.join("project-pictures");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{:016x}.{ext}", h.finish())))
}

/// Makes `out` once: written under another name first, so half a file is never used.
async fn make(out: &Path, mut c: tokio::process::Command) -> Result<(), String> {
    if out.is_file() { return Ok(()) }
    let _turn = PICTURES_AT_ONCE.acquire().await.map_err(|e| e.to_string())?;
    if out.is_file() { return Ok(()) }
    let part = out.with_file_name(format!("part-{}-{}", rand::random::<u32>(), out.file_name().unwrap_or_default().to_string_lossy()));
    c.arg(&part);
    let r = editor::run(c).await;
    if let Err(e) = r { let _ = std::fs::remove_file(&part); return Err(format!("{e:#}")) }
    std::fs::rename(&part, out).map_err(|e| e.to_string())
}

/// One picture with `n` little ones next to each other, one every `every` seconds.
#[tauri::command]
pub async fn project_strip(state: State<'_, AppState>, path: String, dur: f64, hdr: bool) -> Result<(String, u32, f64), String> {
    let p = checked(&state, &path)?;
    let every = (dur / 120.0).max(1.0);
    let n = (dur / every).ceil().clamp(1.0, 120.0) as u32;
    let out = cached(&state, &p, "strip", "jpg")?;
    let mut c = tools::command(&tools_of(&state).await?.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-skip_frame", "nokey", "-i"]).arg(&p)
        .args(["-map", "0:v:0", "-an", "-vf", &format!("fps=1/{every:.4}:start_time=0:round=up,{}scale=128:72:force_original_aspect_ratio=increase,crop=128:72,tpad=stop=-1:stop_mode=clone,tile={n}x1", editor::to_sdr(hdr)),
               "-frames:v", "1", "-q:v", "6", "-f", "image2", "-update", "1"]);
    make(&out, c).await?;
    Ok((out.to_string_lossy().into_owned(), n, every))
}

/// The sound as a picture, stretched over the whole length by the page.
#[tauri::command]
pub async fn project_wave(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let p = checked(&state, &path)?;
    let out = cached(&state, &p, "wave", "png")?;
    let mut c = tools::command(&tools_of(&state).await?.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-vn", "-i"]).arg(&p)
        .args(["-filter_complex", "[0:a:0]aformat=channel_layouts=mono,showwavespic=s=3000x64:colors=white:scale=sqrt:draw=full", "-frames:v", "1", "-f", "image2", "-update", "1"]);
    make(&out, c).await?;
    Ok(out.to_string_lossy().into_owned())
}

/// How loud a sound track is, ten times a second (LUFS over the last 0.4 s). The page works out
/// the loudness of the part that is used (ui/sound.js `auLufs`), so a file is measured once.
#[tauri::command]
pub async fn project_loud(state: State<'_, AppState>, path: String, index: usize) -> Result<Vec<f64>, String> {
    let p = checked(&state, &path)?;
    let out = cached(&state, &p, &format!("loud{index}"), "json")?;
    if let Some(v) = std::fs::read(&out).ok().and_then(|b| serde_json::from_slice(&b).ok()) { return Ok(v) }
    let mut c = tools::command(&tools_of(&state).await?.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-vn", "-i"]).arg(&p)
        .args(["-map", &format!("0:a:{index}"), "-af", &format!("aresample=48000,{},ebur128=metadata=1:framelog=quiet,ametadata=print:key=lavfi.r128.M:file=-", render::STEREO), "-f", "null", "-"]);
    let _turn = PICTURES_AT_ONCE.acquire().await.map_err(|e| e.to_string())?;
    let r = editor::run(c).await.map_err(|e| format!("{e:#}"))?;
    let v = loud_values(&String::from_utf8_lossy(&r.stdout));
    let _ = std::fs::write(&out, serde_json::to_vec(&v).unwrap_or_default());
    Ok(v)
}

/// Silence is "-inf" or "nan" in some ffmpegs, and JSON has neither.
fn loud_values(text: &str) -> Vec<f64> {
    text.lines().filter_map(|l| l.trim().strip_prefix("lavfi.r128.M="))
        .map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite()).map_or(-120.0, |x| (x.max(-120.0) * 10.0).round() / 10.0)).collect()
}

/// Each sound track as its own file, for the preview with a volume per source.
#[tauri::command]
pub async fn project_track(state: State<'_, AppState>, path: String, index: usize) -> Result<String, String> {
    let p = checked(&state, &path)?;
    let out = cached(&state, &p, &format!("track{index}"), "m4a")?;
    let mut c = tools::command(&tools_of(&state).await?.ffmpeg);
    c.args(["-hide_banner", "-v", "error", "-y", "-i"]).arg(&p)
        .args(["-map", &format!("0:a:{index}"), "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", "-f", "mp4"]);
    make(&out, c).await?;
    Ok(out.to_string_lossy().into_owned())
}

/// A text as the page drew it (PNG): what you see is what is exported.
#[tauri::command(async)]
pub fn project_text(state: State<'_, AppState>, id: String, layer: String, png: String) -> Result<String, String> {
    use base64::Engine;
    let dir = dir_of(&state.obs.data_dir, &id)?.join("texts");
    if layer.is_empty() || layer.len() > 40 || !layer.bytes().all(|b| b.is_ascii_alphanumeric()) { return Err("bad text".into()) }
    let b = base64::engine::general_purpose::STANDARD.decode(png.strip_prefix("data:image/png;base64,").ok_or("no picture")?).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("{layer}.png"));
    std::fs::write(&out, b).map_err(|e| e.to_string())?;
    Ok(out.to_string_lossy().into_owned())
}

// ---------- export ----------

static EXPORT: Mutex<Option<tokio::task::AbortHandle>> = Mutex::new(None);
/// Closing or updating Clipper would cut the video off.
pub fn exporting() -> bool {
    rendering() || PACKING.load(std::sync::atomic::Ordering::SeqCst)
}
fn rendering() -> bool {
    EXPORT.lock().unwrap().as_ref().is_some_and(|h| !h.is_finished())
}

/// `data` is the project as it is on screen, texts already drawn. Gives the finished file.
#[tauri::command]
pub async fn project_export(app: AppHandle, state: State<'_, AppState>, id: String, data: Value, height: u32) -> Result<String, String> {
    if rendering() { return Err(i18n::t("A video is being exported already")) }
    let dir = dir_of(&state.obs.data_dir, &id)?;
    let look = load(&dir).map(|v| looks(&v));
    let p = render::parse(&data).map_err(|e| format!("{e:#}"))?;
    for m in p.media_used() { checked(&state, m)?; }
    // The group's editor has a folder of its own; everyone else finds the video in the library.
    let own = !crate::editor_mode::on();
    let out_dir = if own { state.clips_dir().join(crate::clips::VIDEOS) } else { state.sharing.inbox.dir().join("Videos") };
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let name = crate::clips::sanitize(data["name"].as_str().unwrap_or("Video"));
    let out = crate::clips::free_name(&out_dir, if name.trim().is_empty() { "Video" } else { &name }, Some("mp4"));
    let (work, h, o) = (state.obs.data_dir.join("project-export"), app.clone(), out.clone());
    let _ = std::fs::remove_dir_all(&work);
    let w = work.clone();
    let task = tokio::spawn(async move {
        // In here, so that Stop works during ffmpeg's first download too.
        let tools = tools_of(&tauri::Manager::state(&h)).await.map_err(anyhow::Error::msg)?;
        render::export(&tools, &p, &w, &o, height, move |pct| { let _ = h.emit("project-progress", pct); }).await
    });
    *EXPORT.lock().unwrap() = Some(task.abort_handle());
    let r = task.await;
    let _ = std::fs::remove_dir_all(&work);
    match r {
        Ok(Ok(())) => {
            let file = out.to_string_lossy().into_owned();
            let _ = std::fs::write(dir.join("exported.json"), serde_json::json!({ "file": file, "looks": look }).to_string());
            changed(&app);
            if own { let _ = app.emit("clips-changed", ()); }
            Ok(file)
        }
        Ok(Err(e)) => { crate::clog!("ERROR export: {e:#}"); Err(i18n::tf("Exporting didn't work: {error}", &[("error", &format!("{e:#}"))])) }
        Err(_) => { crate::clog!("export stopped"); Err(String::new()) }
    }
}

/// The frame at `time` as a picture, with texts, effects and camera. `data` as for `project_export`.
#[tauri::command]
pub async fn project_frame(app: AppHandle, state: State<'_, AppState>, data: Value, time: i64) -> Result<String, String> {
    let p = render::parse(&data).map_err(|e| format!("{e:#}"))?;
    // A clip that is gone elsewhere in the video doesn't matter for this picture.
    for m in p.media_used().filter(|m| Path::new(m).exists()) { checked(&state, m)?; }
    let base = if crate::editor_mode::on() { state.sharing.inbox.dir() } else { state.clips_dir() };
    let dir = base.join(crate::clips::SCREENSHOTS);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = crate::clips::sanitize(data["name"].as_str().unwrap_or(""));
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S");
    let out = crate::clips::free_name(&dir, &format!("{} {stamp}", if name.trim().is_empty() { "Video" } else { name.trim() }), Some("png"));
    let tools = tools_of(&state).await?;
    render::still(&tools, &p, time, &state.obs.data_dir.join("project-still"), &out).await
        .map_err(|e| { crate::clog!("ERROR project frame: {e:#}"); format!("{e:#}") })?;
    crate::clog!("project: saved frame {}", out.display());
    let _ = app.emit("clip-saved", out.to_string_lossy());
    Ok(out.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn project_export_stop() {
    if let Some(h) = EXPORT.lock().unwrap().take() { h.abort() }
}

#[tauri::command(async)]
pub fn project_reveal(state: State<'_, AppState>, path: String) -> Result<(), String> {
    crate::clips::reveal(&checked(&state, &path)?)
}

// ---------- a project as one file ----------

/// Project files are zips: `project.json` and `media/`. Nothing is squeezed: video doesn't get smaller.
const PACK_EXT: &str = "clipperproject";
static PACKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
struct Packing;
impl Packing {
    fn start() -> Result<Self, String> {
        if PACKING.swap(true, std::sync::atomic::Ordering::SeqCst) { return Err(i18n::t("Clipper is still busy with another project file")) }
        Ok(Packing)
    }
}
impl Drop for Packing {
    fn drop(&mut self) { PACKING.store(false, std::sync::atomic::Ordering::SeqCst) }
}

fn pack(v: &Value, out: &Path) -> anyhow::Result<()> {
    use std::io::Write;
    let used: HashSet<&str> = ["items", "layers"].iter().flat_map(|k| v[*k].as_array().into_iter().flatten()).filter_map(|i| i["m"].as_str()).collect();
    let part = out.with_extension("part");
    let r = (|| {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&part)?);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        let mut doc = v.clone();
        let mut keep = serde_json::Map::new();
        for (n, (k, m)) in v["media"].as_object().into_iter().flatten().enumerate() {
            if !used.contains(k.as_str()) && m["added"] != true { continue }
            let (mut m, from) = (m.clone(), PathBuf::from(m["path"].as_str().unwrap_or("")));
            // A file that is gone already stays gone; the rest still goes along.
            m["path"] = if from.is_file() {
                let name = format!("{n}-{}", from.file_name().unwrap_or_default().to_string_lossy());
                zip.start_file(format!("media/{name}"), opts)?;
                std::io::copy(&mut std::fs::File::open(&from)?, &mut zip)?;
                name.into()
            } else { "".into() };
            keep.insert(k.clone(), m);
        }
        doc["media"] = keep.into();
        zip.start_file("project.json", opts)?;
        zip.write_all(&serde_json::to_vec(&doc)?)?;
        zip.finish()?.sync_all()?;
        std::fs::rename(&part, out)?;
        Ok(())
    })();
    if r.is_err() { let _ = std::fs::remove_file(&part); }
    r
}

/// The file can come from anyone: names are made safe, only pictures, sounds and videos
/// come out, and the project can't point at anything outside its own folder.
fn unpack(file: &Path, dir: &Path) -> anyhow::Result<()> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(file)?)?;
    let mut text = vec![];
    zip.by_name("project.json")?.take(50 << 20).read_to_end(&mut text)?;
    let mut v: Value = serde_json::from_slice(&text)?;
    render::parse(&v)?;
    let media = dir.join("media");
    std::fs::create_dir_all(&media)?;
    let mut there = HashMap::new();
    for n in 0..zip.len() {
        let mut f = zip.by_index(n)?;
        let Some(name) = f.name().strip_prefix("media/").map(String::from) else { continue };
        let safe = PathBuf::from(crate::clips::sanitize(&name));
        if kind_of(&safe).is_none() { continue }
        let to = crate::clips::free_name(&media, &safe.file_stem().unwrap_or_default().to_string_lossy(), safe.extension().and_then(|e| e.to_str()));
        std::io::copy(&mut f, &mut std::fs::File::create(&to)?)?;
        there.insert(name, to.to_string_lossy().into_owned());
    }
    for m in v["media"].as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        m["path"] = m["path"].as_str().and_then(|p| there.get(p)).cloned().unwrap_or_default().into();
        if let Some(o) = m.as_object_mut() { o.remove("own"); o.remove("own_cam"); }
    }
    for l in v["layers"].as_array_mut().into_iter().flatten() {
        if let Some(o) = l.as_object_mut() { o.remove("png"); o.remove("framePng"); }
    }
    v["month"] = "".into(); // friends' new clips go to this PC's own video
    save(dir, &v, inbox::now()).map_err(anyhow::Error::msg)
}

/// False: the user picked no place.
#[tauri::command]
pub async fn project_pack(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let v = project_load(state.clone(), id)?.ok_or("no project")?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(i18n::t("Save the project as one file")).add_filter(i18n::t("Clipper project"), &[PACK_EXT])
        .set_file_name(format!("{}.{PACK_EXT}", crate::clips::sanitize(v["name"].as_str().unwrap_or("Video"))))
        .save_file(move |f| { let _ = tx.send(f); });
    let Some(out) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return Ok(false) };
    let busy = Packing::start()?;
    let _ = app.emit("project-packing", ());
    let to = out.clone();
    let r = tokio::task::spawn_blocking(move || { let _busy = busy; pack(&v, &to) }).await.map_err(anyhow::Error::from).and_then(|r| r);
    r.map_err(|e| { crate::clog!("ERROR project file: {e:#}"); i18n::tf("The project file couldn't be made: {error}", &[("error", &format!("{e:#}"))]) })?;
    let _ = crate::clips::reveal(&out);
    Ok(true)
}

/// The new project's id; None: nothing picked.
#[tauri::command]
pub async fn project_unpack(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(i18n::t("Open a project file")).add_filter(i18n::t("Clipper project"), &[PACK_EXT])
        .pick_file(move |f| { let _ = tx.send(f); });
    let Some(file) = rx.await.ok().flatten().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    let busy = Packing::start()?;
    let _ = app.emit("project-packing", ());
    let id = format!("p-{}", inbox::now());
    let dir = dir_of(&state.obs.data_dir, &id)?;
    if dir.exists() { return Err("busy".into()) }
    let to = dir.clone();
    let r = tokio::task::spawn_blocking(move || { let _busy = busy; unpack(&file, &to) }).await.map_err(anyhow::Error::from).and_then(|r| r);
    if let Err(e) = r {
        crate::clog!("ERROR opening a project file: {e:#}");
        let _ = std::fs::remove_dir_all(&dir);
        return Err(i18n::t("This project file can't be opened"));
    }
    changed(&app);
    Ok(Some(id))
}

// ---------- the PC's own fonts ----------

#[cfg(windows)]
fn font_names() -> Vec<String> {
    use windows::Win32::{Foundation::LPARAM, Graphics::Gdi::{EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW}};
    unsafe extern "system" fn each(f: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, out: LPARAM) -> i32 {
        unsafe {
            let name = &(*f).lfFaceName;
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            (*(out.0 as *mut Vec<String>)).push(String::from_utf16_lossy(&name[..end]));
        }
        1
    }
    let mut v: Vec<String> = vec![];
    unsafe {
        let dc = GetDC(None);
        let all = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(dc, &all, Some(each), LPARAM(&mut v as *mut _ as isize), 0);
        ReleaseDC(None, dc);
    }
    v
}
#[cfg(not(windows))]
fn font_names() -> Vec<String> {
    std::process::Command::new("fc-list").args(["--format", "%{family[0]}\n"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect()).unwrap_or_default()
}
/// "@" is a font turned on its side, "." a hidden one.
#[tauri::command(async)]
pub fn project_fonts() -> Vec<String> {
    let mut v: Vec<String> = font_names().into_iter().filter(|n| !n.is_empty() && !n.starts_with(['@', '.']) && !n.contains(['"', '\\'])).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
}

/// Left over from an export that was cut off by a crash.
pub fn clean(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(data_dir.join("project-export"));
}


#[cfg(test)]
mod tests {
    use super::*;
    fn doc(name: &str) -> Value {
        serde_json::json!({ "name": name, "month": "2026-11", "w": 3440, "h": 1440,
            "media": { "a": { "path": "/x.mp4", "kind": "video", "dur": 9.0, "w": 1920, "h": 1080, "tracks": ["Mix"], "clip": "sha1" } },
            "items": [{ "id": "i1", "m": "a", "in": 1.0, "len": 120 }], "layers": [] })
    }
    #[test]
    fn keeps_versions_and_survives_a_broken_file() {
        let d = std::env::temp_dir().join(format!("clipper-project-{}", rand::random::<u32>()));
        let dir = dir_of(&d, "2026-11").unwrap();
        save(&dir, &doc("one"), 1000).unwrap();
        save(&dir, &doc("two"), 1010).unwrap();
        save(&dir, &doc("three"), 1020).unwrap();   // too soon after the last version
        assert_eq!(versions(&dir), [1010]);
        save(&dir, &doc("four"), 1010 + VERSION_EVERY).unwrap();
        assert_eq!(versions(&dir).len(), 2);
        assert_eq!(load(&dir).unwrap()["name"], "four");
        // A power cut left rubbish: the newest version opens, and it isn't kept as a version.
        std::fs::write(dir.join("project.json"), b"{\"items\":[").unwrap();
        assert_eq!(load(&dir).unwrap()["name"], "three");
        save(&dir, &doc("five"), 9000).unwrap();
        assert_eq!(versions(&dir).len(), 2);
        let l = list(&d);
        assert_eq!((l[0].name.as_str(), l[0].clips.clone(), l[0].len), ("five", vec!["sha1".to_string()], 120));
        // Exported: a new name changes nothing, another timeline does, and a file that is gone isn't an export.
        let (out, v) = (d.join("out.mp4"), load(&dir).unwrap());
        std::fs::write(&out, b"x").unwrap();
        std::fs::write(dir.join("exported.json"), serde_json::json!({ "file": out, "looks": looks(&v) }).to_string()).unwrap();
        save(&dir, &doc("other name"), 9001).unwrap();
        assert!(list(&d)[0].fresh);
        let mut longer = doc("five"); longer["items"][0]["len"] = 150.into();
        save(&dir, &longer, 9002).unwrap();
        assert!(!list(&d)[0].fresh && !list(&d)[0].file.is_empty());
        std::fs::remove_file(&out).unwrap();
        assert!(list(&d)[0].file.is_empty());
        save(&dir, &doc("five"), 9003).unwrap();
        // Something that can't be exported never replaces something that can.
        assert!(save(&dir, &serde_json::json!({ "items": [{ "m": "zz" }] }), 9001).is_err());
        assert_eq!(load(&dir).unwrap()["name"], "five");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn own_clips_stay_with_their_video() {
        let d = crate::testutil::TempDir::new("own");
        let (a, b, vid) = (d.join("Goal.mp4"), d.join("Best goal.mp4"), d.join("Video.mp4"));
        for f in [&a, &vid] { std::fs::write(f, b"x").unwrap(); }
        let key = |p: &Path| crate::clips::fav_key(&p.to_string_lossy());
        let old = key(&a);
        let mut v = doc("mine");
        v["media"]["a"] = serde_json::json!({ "path": a, "kind": "video", "dur": 9.0, "w": 1920, "h": 1080, "tracks": ["Mix"], "own": true });
        v["source"] = serde_json::json!({ "path": a });
        let dir = dir_of(&d, "p-1").unwrap();
        save(&dir, &v, 1000).unwrap();
        save(&dir, &v, 1010).unwrap();   // one older version
        std::fs::write(dir.join("exported.json"), serde_json::json!({ "file": vid, "looks": looks(&v) }).to_string()).unwrap();
        let e = &list(&d)[0];
        assert_eq!((e.files.len(), e.clips.len(), e.fresh), (1, 0, true));
        assert_eq!(crate::clips::fav_key(&e.files[0]), old);
        std::fs::rename(&a, &b).unwrap();
        moved_many(&d, &[(old, b.clone())]);
        let (e, v) = (&list(&d)[0], load(&dir).unwrap());
        assert_eq!(key(Path::new(&e.files[0])), key(&b));
        assert_eq!(v["source"]["path"], v["media"]["a"]["path"]);
        assert!(e.fresh, "a new name isn't a change");
        assert_eq!(read(&dir.join("versions/1010.json")).unwrap()["media"]["a"]["path"], v["media"]["a"]["path"]);
        // A page that still had the old place saves it: that is put right.
        let mut late = v.clone();
        late["media"]["a"]["path"] = a.to_string_lossy().into_owned().into();
        assert!(follow(&mut late, MOVED.lock().unwrap().as_ref().unwrap()));
        assert_eq!(late["media"]["a"]["path"], v["media"]["a"]["path"]);
        // The exported video can be moved as well.
        let to = d.join("Other.mp4");
        let k = key(&vid);
        std::fs::rename(&vid, &to).unwrap();
        moved_many(&d, &[(k, to.clone())]);
        assert_eq!(key(Path::new(&list(&d)[0].file)), key(&to));
    }
    #[test]
    fn the_storage_limit_leaves_videos_alone() {
        let d = crate::testutil::TempDir::new("limit");
        let clips = d.join("clips");
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::create_dir_all(clips.join(crate::clips::VIDEOS)).unwrap();
        crate::clips::mark(&clips).unwrap();
        let (used, off, loose, made) = (clips.join("Used.mp4"), clips.join("Off.mp4"), clips.join("Loose.mp4"), clips.join(crate::clips::VIDEOS).join("Made.mp4"));
        for f in [&used, &off, &loose, &made] {
            std::fs::write(f, if f == &made { &[0; 100][..] } else { b"x" }).unwrap();
            std::fs::File::options().append(true).open(f).unwrap().set_modified(hour_ago).unwrap();
        }
        let mut v = doc("mine");
        v["media"]["a"] = serde_json::json!({ "path": used, "kind": "video", "dur": 9.0, "w": 1920, "h": 1080, "tracks": ["Mix"], "own": true });
        v["media"]["b"] = v["media"]["a"].clone();
        v["media"]["b"]["path"] = serde_json::json!(off);
        v["media"]["c"] = serde_json::json!({ "path": "/cam.mp4", "kind": "video", "dur": 9.0, "w": 640, "h": 360, "tracks": [], "camera_of": "x" });
        v["aside"] = serde_json::json!([{ "i": { "id": "i2", "m": "b", "in": 0, "len": 60 }, "next": null, "on": [{ "id": "l1", "m": "c", "at": 0, "len": 60 }] }]);
        save(&dir_of(&d, "p-1").unwrap(), &v, 1000).unwrap();
        assert!(list(&d)[0].files.contains(&"/cam.mp4".to_string()), "a camera that is in use");
        // Not through `used_files`: its cache is shared by all tests.
        let keep: Vec<String> = list(&d).iter().flat_map(|e| &e.files).map(|f| crate::clips::fav_key(f)).collect();
        let limit = |gb| crate::clips::enforce_limit(&[clips.clone()], gb, &crate::clips::Favorites::new(&d), &keep);
        assert_eq!(limit(5e-8), 0, "a big finished video costs no clips");
        assert_eq!(limit(1e-9), 1);
        assert!(used.exists() && off.exists() && made.exists() && !loose.exists());
    }
    #[test]
    fn a_phone_photo_stands_up() {
        let d = crate::testutil::TempDir::new("photo");
        let (a, b) = (d.join("a.jpg"), d.join("b.jpg"));
        image::RgbImage::new(40, 30).save(&a).unwrap();
        assert!(!upright(&a, &b) && !b.exists());
        // The same photo with "turn a quarter" (EXIF orientation 6) after its first two bytes.
        let j = std::fs::read(&a).unwrap();
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        let mut v = j[..2].to_vec();
        v.extend([0xff, 0xe1]);
        v.extend((exif.len() as u16 + 2).to_be_bytes());
        v.append(&mut exif);
        v.extend(&j[2..]);
        std::fs::write(&a, v).unwrap();
        assert!(upright(&a, &b));
        assert_eq!(image::image_dimensions(&b).unwrap(), (30, 40));
        assert!(!upright(&b, &d.join("c.jpg"))); // the note is gone too
    }
    #[test]
    fn a_project_file_comes_back_whole() {
        let d = std::env::temp_dir().join(format!("clipper-pack-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("clip.mp4"), b"video").unwrap();
        let mut v = doc("mine");
        v["media"]["a"]["path"] = d.join("clip.mp4").to_string_lossy().into_owned().into();
        v["media"]["b"] = v["media"]["a"].clone(); // not on the timeline: stays home
        let (file, to) = (d.join("x.clipperproject"), d.join("projects/p-1"));
        pack(&v, &file).unwrap();
        unpack(&file, &to).unwrap();
        let got = load(&to).unwrap();
        let p = PathBuf::from(got["media"]["a"]["path"].as_str().unwrap());
        assert!(p.starts_with(to.join("media")) && std::fs::read(&p).unwrap() == b"video", "{p:?}");
        assert_eq!((got["name"].as_str(), got["month"].as_str(), got["media"].get("b")), (Some("mine"), Some(""), None));
        assert!(!d.join("x.part").exists());

        // Made by someone who means harm: nothing lands outside, nothing outside is read.
        use std::io::Write;
        let bad = d.join("bad.clipperproject");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        v["media"]["a"]["path"] = "/etc/passwd".into();
        v["layers"] = serde_json::json!([{ "at": 0, "len": 10, "png": ["/etc/passwd", 0, 0] }]);
        for (n, b) in [("project.json", serde_json::to_vec(&v).unwrap()), ("media/../../../evil.mp4", b"x".to_vec()), ("media/run.exe", b"x".to_vec())] {
            z.start_file(n, o).unwrap(); z.write_all(&b).unwrap();
        }
        z.finish().unwrap();
        let to = d.join("projects/p-2");
        unpack(&bad, &to).unwrap();
        let got = load(&to).unwrap();
        assert_eq!(got["media"]["a"]["path"], "");
        assert!(got["layers"][0].get("png").is_none());
        assert!(!d.join("evil.mp4").exists() && !d.join("projects/evil.mp4").exists());
        assert!(std::fs::read_dir(to.join("media")).unwrap().flatten().all(|e| e.path().extension().is_some_and(|x| x == "mp4")));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn loudness_is_read() {
        let t = "frame:0    pts:0       pts_time:0\nlavfi.r128.M=-120.691\nframe:1    pts:4800    pts_time:0.1\r\nlavfi.r128.M=-31.748\r\nlavfi.r128.M=-inf\n";
        assert_eq!(loud_values(t), [-120.0, -31.7, -120.0]);
    }
    #[test]
    fn ids_stay_inside() {
        for bad in ["", "..", "a/b", "a\\b", "../x"] { assert!(dir_of(Path::new("/d"), bad).is_err(), "{bad}") }
    }
}
