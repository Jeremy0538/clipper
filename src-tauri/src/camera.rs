//! Your camera next to the clips (0.10, owner 2026-12-23): opt-in, and only while Discord shows
//! it. The camera runs along in a short ring of its own; a saved clip gets the same seconds as a
//! loose file, `<data>/camera/<id>.mp4`, tied to the clip in `<data>/camera.json`. It is never
//! part of the clip itself: a clip dragged into Discord has no camera in it unless the user put
//! it in the picture with the editor, or wants it in every copy (`camera_share`).
//!
//! Linux: a camera serves one program at a time, so Clipper reads a copy: another virtual
//! camera (v4l2loopback) that is fed by the same program as the one Discord has open.
//! Reading keeps such a camera on, so Clipper lets go as soon as Discord does.
//!
//! Windows: programs can look along ("shared, read only"), and Windows tells such a program
//! whenever somebody takes or releases the camera for real, also before it reads anything. So
//! while the option is on, Clipper keeps the camera open without reading (that doesn't turn it
//! on), reads once somebody has it while it clips and Discord runs, and stops the moment nobody
//! has. Only changes are told: a camera that was in use already is asked for once (`with_discord`). That signal is the only one
//! that counts: a reading Clipper would keep the camera on by itself. Test it in the VM with
//! `scripts/vm/fakecam`.

use crate::clips::fav_key;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex};

/// Where the camera sits over the clip: left, top and width as a part of the picture.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Place { pub x: f64, pub y: f64, pub w: f64 }

impl Default for Place {
    /// Bottom right.
    fn default() -> Self { Self { x: 0.73, y: 0.70, w: 0.25 } }
}

impl Place {
    pub fn checked(self) -> Self {
        let ok = |v: f64, or: f64| if v.is_finite() { v } else { or };
        let d = Self::default();
        let w = ok(self.w, d.w).clamp(0.08, 1.0);
        Self { x: ok(self.x, d.x).clamp(0.0, 1.0 - w), y: ok(self.y, d.y).clamp(0.0, 0.95), w }
    }
}

/// The camera file of one clip.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Cam {
    pub file: PathBuf,
    /// The camera's first frame, in seconds from the clip's start (negative: it began earlier).
    pub offset: f64,
    /// Only when the user moved it for this clip.
    #[serde(default)]
    pub place: Option<Place>,
}

pub struct Cams(PathBuf);
static LOCK: Mutex<()> = Mutex::new(());

impl Cams {
    pub fn new(data_dir: &Path) -> Self { Self(data_dir.to_path_buf()) }
    pub fn dir(&self) -> PathBuf { self.0.join("camera") }
    fn load(&self) -> HashMap<String, Cam> { self.read().unwrap_or_default() }
    /// None: the list is there but another program holds it. Then nothing may be written over it,
    /// and no camera may be taken for one without a clip.
    fn read(&self) -> Option<HashMap<String, Cam>> {
        let file = self.0.join("camera.json");
        for _ in 0..5 {
            match std::fs::read(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(std::time::Duration::from_millis(100)),
                _ => return Some(crate::inbox::load_json(&file)),
            }
        }
        crate::clog!("ERROR camera.json can't be read now; left as it is");
        None
    }
    fn change<T>(&self, f: impl FnOnce(&mut HashMap<String, Cam>) -> T) -> T {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let read = self.read();
        let ok = read.is_some();
        let mut m = read.unwrap_or_default();
        let before = m.clone();
        let r = f(&mut m);
        if ok && m != before { crate::inbox::save_json(&self.0.join("camera.json"), &m) }
        r
    }
    pub fn all(&self) -> HashMap<String, Cam> { self.load() }
    pub fn of(&self, clip: &Path) -> Option<Cam> {
        self.load().remove(&fav_key(&clip.to_string_lossy())).filter(|c| c.file.is_file())
    }
    pub fn set(&self, clip: &Path, cam: Cam) {
        if let Some(old) = self.change(|m| m.insert(fav_key(&clip.to_string_lossy()), cam.clone())) {
            if old.file != cam.file { let _ = std::fs::remove_file(old.file); }
        }
    }
    pub fn place(&self, clip: &Path, p: Place) {
        self.change(|m| if let Some(c) = m.get_mut(&fav_key(&clip.to_string_lossy())) { c.place = Some(p.checked()) });
    }
    /// The user doesn't want this clip's camera: the file goes for good.
    pub fn drop_of(&self, clip: &Path) {
        if let Some(c) = self.change(|m| m.remove(&fav_key(&clip.to_string_lossy()))) { let _ = std::fs::remove_file(c.file); }
    }
    /// After moving files: (fav_key of the old path, new path).
    pub fn moved_many(&self, moves: &[(String, PathBuf)]) {
        self.change(|m| for (from, to) in moves {
            if let Some(c) = m.remove(from) { m.insert(fav_key(&to.to_string_lossy()), c); }
        });
    }
    /// At start: the camera of a clip that is gone goes too (a clip on an unplugged drive keeps
    /// it), and files that belong to no clip. Not sooner: a deleted clip can be undone.
    /// `keep`: files that still go to the editor.
    pub fn clean(&self, keep: &[PathBuf]) {
        let gone = self.change(|m| {
            // An emptied game folder is removed too: then the clips folder above it says the drive is there.
            let there = |p: &Path| p.parent().is_some_and(|d| d.is_dir() || d.parent().is_some_and(crate::clips::is_ours));
            let gone: Vec<String> = m.keys().filter(|k| { let p = Path::new(k); !p.exists() && there(p) }).cloned().collect();
            for k in &gone { m.remove(k); }
            gone.len()
        });
        // The list was damaged once: which files belong to a clip isn't known any more, so all stay.
        if self.0.join("camera.broken.json").exists() { return }
        let Some(used) = self.read() else { return };
        let used: Vec<PathBuf> = used.into_values().map(|c| c.file).collect();
        for f in std::fs::read_dir(self.dir()).into_iter().flatten().flatten().map(|f| f.path()) {
            if !used.contains(&f) && !keep.contains(&f) { let _ = std::fs::remove_file(f); }
        }
        if gone > 0 { crate::clog!("camera: {gone} files of deleted clips removed") }
    }
}

/// One finished stretch of camera, in clock time (seconds since 1970).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece { pub file: PathBuf, pub start: f64, pub end: f64 }

/// The pieces that lie in `from..to` and follow each other without a gap; with a gap (the
/// camera was off for a moment) the longest stretch.
pub fn pick(ring: &[Piece], from: f64, to: f64) -> Vec<Piece> {
    let mut best: Vec<Piece> = vec![];
    let mut run: Vec<Piece> = vec![];
    let len = |r: &[Piece]| match (r.first(), r.last()) { (Some(a), Some(b)) => b.end.min(to) - a.start.max(from), _ => 0.0 };
    for p in ring.iter().filter(|p| p.end > from + 0.05 && p.start < to - 0.05) {
        if run.last().is_some_and(|l| p.start - l.end > 0.3) {
            if len(&run) > len(&best) { best = std::mem::take(&mut run) } else { run.clear() }
        }
        run.push(p.clone());
    }
    if len(&run) > len(&best) { run } else { best }
}

/// When the buffer of a finished file ended (clock time), until `store_clip` asks.
static ENDS: Mutex<Vec<(PathBuf, f64)>> = Mutex::new(vec![]);

pub fn clock() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn saved_at(file: &Path, end: f64) {
    let mut e = ENDS.lock().unwrap();
    if e.len() > 20 { e.remove(0); }
    e.push((file.to_path_buf(), end));
}

pub fn take_end(file: &Path) -> Option<f64> {
    let mut e = ENDS.lock().unwrap();
    let i = e.iter().position(|(f, _)| f == file)?;
    Some(e.remove(i).1)
}

/// What the page shows: off, idle (waits for Discord's camera), on, nocopy (Linux: Discord has
/// the camera and there is no copy to read), busy (the copy is taken by another program), gone (the chosen camera isn't connected), denied (Windows' privacy setting).
static STATE: Mutex<&'static str> = Mutex::new("off");
pub fn state() -> &'static str { *STATE.lock().unwrap() }

pub use ring::{attach, forget_all};
#[cfg(not(windows))]
pub use linux::run;
#[cfg(windows)]
pub use looking_along::run;

/// The last minutes of camera in short pieces, made by one ffmpeg.
mod ring {
    use super::*;
    use crate::{clog, AppState};
    use anyhow::{Context, Result};
    use std::process::Stdio;
    use tauri::{AppHandle, Emitter, Manager};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    pub(super) static RING: Mutex<Vec<Piece>> = Mutex::new(vec![]);
    /// Kept longer than the buffer, so a clip that is being stored finds its pieces.
    const SPARE: f64 = 30.0;

    /// Linux: memory, not the disk. Windows has no such folder: the temporary one, emptied at
    /// start, at quit and when the buffer is off.
    pub(super) fn ring_dir() -> PathBuf {
        std::env::var_os("XDG_RUNTIME_DIR").filter(|_| !cfg!(windows)).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
            .join(format!("clipper-camera-{}", std::process::id()))
    }

    /// Rings of a Clipper that crashed.
    pub(super) fn sweep() {
        let sys = sysinfo::System::new_with_specifics(sysinfo::RefreshKind::nothing().with_processes(sysinfo::ProcessRefreshKind::nothing()));
        for d in std::fs::read_dir(ring_dir().parent().unwrap_or(Path::new("/tmp"))).into_iter().flatten().flatten() {
            let n = d.file_name().to_string_lossy().into_owned();
            if n.strip_prefix("clipper-camera-").and_then(|p| p.parse::<u32>().ok()).is_some_and(|p| sys.process(sysinfo::Pid::from_u32(p)).is_none()) {
                let _ = std::fs::remove_dir_all(d.path());
            }
        }
    }

    /// ffmpeg's list of finished pieces: "c000001.mkv,<start>,<end>". The first start is always 0.
    fn piece(line: &str, dir: &Path) -> Option<Piece> {
        let mut p = line.trim().split(',');
        let (f, a, b) = (p.next()?, p.next()?.parse::<f64>().ok()?, p.next()?.parse::<f64>().ok()?);
        (b > 0.0).then(|| Piece { file: dir.join(f), start: a, end: b })
    }

    pub(super) fn ring_args(input: &[&str], encoder: &str, dir: &Path, n: u32) -> Vec<String> {
        let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-v", "error", "-use_wallclock_as_timestamps", "1"].map(String::from).to_vec();
        a.extend(input.iter().map(|s| s.to_string()));
        a.extend(["-copyts", "-an", "-fps_mode", "passthrough"].map(String::from));
        a.extend(crate::editor::video_args(encoder, crate::editor::Rate::Vbr { b: "6M", max: "9M", buf: "9M", gop: "15" }));
        a.extend(["-bf", "0", "-pix_fmt", "yuv420p", "-f", "segment", "-segment_time", "2", "-segment_format", "matroska",
            "-segment_list", "pipe:1", "-segment_list_type", "csv"].map(String::from));
        a.push(dir.join(format!("r{n}-%06d.mkv")).to_string_lossy().into_owned());
        a
    }

    async fn first_time(ffprobe: &Path, file: &Path) -> Option<f64> {
        let mut c = crate::tools::command(ffprobe);
        c.args(["-v", "error", "-show_entries", "format=start_time", "-of", "default=nw=1:nk=1"]).arg(file);
        String::from_utf8_lossy(&crate::editor::run(c).await.ok()?.stdout).trim().parse().ok()
    }

    /// Reads finished pieces into the ring until ffmpeg ends.
    async fn follow(out: tokio::process::ChildStdout, dir: PathBuf, ffprobe: PathBuf, keep: impl Fn() -> f64) {
        let mut lines = BufReader::new(out).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            let Some(mut p) = piece(&l, &dir) else { continue };
            if p.start <= 0.0 { p.start = first_time(&ffprobe, &p.file).await.unwrap_or(p.end - 2.0); }
            let old = p.end - keep() - SPARE;
            let mut r = RING.lock().unwrap();
            r.push(p);
            r.retain(|p| { let stay = p.end >= old; if !stay { let _ = std::fs::remove_file(&p.file); } stay });
        }
    }

    /// ffmpeg that fills the ring from `input`, and its last words once it ends.
    pub(super) fn launch(app: &AppHandle, tools: &crate::tools::Tools, input: &[&str], n: u32, cpu: bool) -> Result<(tokio::process::Child, tokio::task::JoinHandle<String>)> {
        let dir = ring_dir();
        std::fs::create_dir_all(&dir)?;
        let encoder = if cpu { "libx264" } else { crate::gpu::detect().ffmpeg_encoder() };
        let mut c = crate::tools::command(&tools.ffmpeg);
        c.args(ring_args(input, encoder, &dir, n))
            .stdin(if cfg!(windows) { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        // Whatever happens to Clipper: never leave the camera on behind it.
        #[cfg(not(windows))]
        unsafe { c.pre_exec(|| { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM); Ok(()) }); }
        let mut child = c.spawn().context("ffmpeg")?;
        let app = app.clone();
        let keep = move || app.state::<AppState>().obs.settings.lock().unwrap().buffer_secs as f64;
        tokio::spawn(follow(child.stdout.take().context("no output")?, dir, tools.ffprobe.clone(), keep));
        let mut e = child.stderr.take().context("no output")?;
        let err = tokio::spawn(async move { let mut s = String::new(); let _ = e.read_to_string(&mut s).await; s.lines().last().unwrap_or("").to_string() });
        Ok((child, err))
    }

    /// Clipper quits: nothing of the camera stays in memory.
    pub fn forget_all() { let _ = std::fs::remove_dir_all(ring_dir()); }

    /// The user turned the camera off: nothing of it may end up with a clip any more.
    pub(super) fn forget_now() {
        for p in RING.lock().unwrap().drain(..) { let _ = std::fs::remove_file(p.file); }
    }

    /// Called every tick. The buffer is off: what it held goes, after clips being stored had their
    /// time. All of it at once: a game closed right after a save must not take the start away.
    pub(super) fn forget_when_off(buffer: bool) {
        static OFF: Mutex<Option<f64>> = Mutex::new(None);
        let mut off = OFF.lock().unwrap();
        if buffer { *off = None; return }
        if clock() - *off.get_or_insert_with(clock) < SPARE { return }
        forget_now();
    }

    pub(super) fn set_state(app: &AppHandle, s: &'static str) {
        let was = std::mem::replace(&mut *STATE.lock().unwrap(), s);
        if was != s { let _ = app.emit("camera-state", s); }
    }

    /// The camera of a stored clip that ended at `end` (clock time), if it was on.
    pub async fn attach(data_dir: &Path, clip: &Path, end: f64) -> Result<bool> {
        let tools = crate::tools::installed(data_dir).context("ffmpeg is not there yet")?;
        // The piece with the last second is written up to 2 s later.
        for _ in 0..25 {
            let last = RING.lock().unwrap().last().map(|p| p.end);
            if last.is_none() || last.is_some_and(|l| l >= end) || state() != "on" { break }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let mut c = crate::tools::command(&tools.ffprobe);
        c.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(clip);
        let dur: f64 = String::from_utf8_lossy(&crate::editor::run(c).await?.stdout).trim().parse().context("the clip has no length")?;
        let from = end - dur;
        let pieces = { let r = RING.lock().unwrap(); pick(&r, from, end) };
        let (Some(a), Some(z)) = (pieces.first(), pieces.last()) else { return Ok(false) };
        if z.end.min(end) - a.start.max(from) < 1.0 { return Ok(false) }
        let cams = Cams::new(data_dir);
        std::fs::create_dir_all(cams.dir())?;
        let id = format!("{}-{}", (end * 1000.0) as u64, clip.file_stem().map_or(0, |s| s.len()));
        let (list, part, out) = (ring_dir().join(format!("{id}.txt")), cams.dir().join(format!("{id}.part")), cams.dir().join(format!("{id}.mp4")));
        std::fs::write(&list, pieces.iter().map(|p| format!("file '{}'\nduration {:.3}\n", p.file.to_string_lossy().replace('\\', "/").replace('\'', r"'\''"), p.end - p.start)).collect::<String>())?;
        let mut c = crate::tools::command(&tools.ffmpeg);
        c.args(["-v", "error", "-nostdin", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list)
            .args(["-map", "0:v:0", "-c", "copy", "-t", &format!("{:.3}", end - a.start), "-movflags", "+faststart", "-f", "mp4"]).arg(&part);
        let r = crate::editor::run(c).await;
        let _ = std::fs::remove_file(&list);
        if let Err(e) = r { let _ = std::fs::remove_file(&part); return Err(e) }
        std::fs::rename(&part, &out)?;
        cams.set(clip, Cam { file: out, offset: a.start - from, place: None });
        clog!("camera: {:.1} s with {} (starts at {:.2} s)", z.end.min(end) - a.start.max(from), clip.display(), a.start - from);
        Ok(true)
    }

    #[cfg(all(test, not(windows)))]
    mod tests {
        use super::*;
        use std::time::Duration;

        /// The whole way with a made-up camera: ring, clip, and the right seconds in the file.
        #[tokio::test]
        async fn the_camera_runs_with_the_clip() {
            // It films in real time: on a PC that is too busy the camera itself is late. A real mistake fails every time.
            let mut l = vec![];
            for _ in 0..3 {
                l = brightness().await;
                // 1 s and 4 s into the clip lie 3 s = 60 steps of brightness apart. The clip ended ~8.3 s
                // after the start (minus ffmpeg's own start), so 1 s in is ~4.3 s: 16 + 86.
                if (l[1] - l[0] - 60.0).abs() < 6.0 && (l[0] - 102.0).abs() < 22.0 { return }
            }
            panic!("{l:?}");
        }
        async fn brightness() -> Vec<f64> {
            let t = crate::testutil::TempDir::new("camera");
            let dir = t.join("ring");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::create_dir_all(ring_dir()).unwrap();
            // The picture gets brighter by 20 a second, so a frame tells its own time.
            let src = "color=black:s=320x180:r=30,geq=lum='16+20*T':cb=128:cr=128,realtime";
            let mut child = tokio::process::Command::new("ffmpeg").args(ring_args(&["-f", "lavfi", "-i", src], "libx264", &dir, 1))
                .stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
            let f = tokio::spawn(follow(child.stdout.take().unwrap(), dir.clone(), "ffprobe".into(), || 60.0));
            tokio::time::sleep(Duration::from_millis(8300)).await;
            let end = clock();
            std::process::Command::new("kill").arg(child.id().unwrap().to_string()).status().unwrap();
            child.wait().await.unwrap();
            f.await.unwrap();
            let clip = t.join("clip.mp4");
            let mut c = crate::tools::command(Path::new("ffmpeg"));
            c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=red:s=64x64:r=30:d=5"]).arg(&clip);
            crate::editor::run(c).await.unwrap();
            assert!(attach(&t, &clip, end).await.unwrap());
            let cam = Cams::new(&t).of(&clip).unwrap();
            assert!((-2.6..=0.05).contains(&cam.offset), "{cam:?}");
            let mut l = vec![];
            for s in [1.0, 4.0] {
                let mut c = crate::tools::command(Path::new("ffmpeg"));
                c.args(["-v", "error", "-ss", &format!("{:.3}", s - cam.offset), "-i"]).arg(&cam.file)
                    .args(["-frames:v", "1", "-vf", "extractplanes=y,crop=1:1:160:90", "-f", "rawvideo", "-"]);
                l.push(crate::editor::run(c).await.unwrap().stdout[0] as f64);
            }
            l
        }
    }
}

#[cfg(not(windows))]
mod linux {
    use super::{ring::*, *};
    use crate::{clog, AppState};
    use anyhow::Result;
    use std::{collections::{BTreeMap, BTreeSet}, time::Duration};
    use tauri::{AppHandle, Manager};

    #[derive(Debug, PartialEq)]
    pub(super) enum Look { Nothing, NoCopy, Gone, Copy(String) }

    /// The copy of the camera Discord has open: another virtual camera with the same feeder.
    pub(super) fn copy_of(open: &BTreeMap<String, BTreeSet<u32>>, discord: impl Fn(u32) -> bool) -> Look {
        let mut look = Look::Nothing;
        for pids in open.values().filter(|p| p.iter().any(|p| discord(*p))) {
            look = Look::NoCopy;
            let feeders: Vec<u32> = pids.iter().copied().filter(|p| !discord(*p)).collect();
            if let Some((d, _)) = open.iter().find(|(_, p)| !p.iter().any(|p| discord(*p)) && feeders.iter().any(|f| p.contains(f))) {
                return Look::Copy(d.clone());
            }
        }
        look
    }

    fn is_discord(pid: u32) -> bool {
        let c = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let exe = String::from_utf8_lossy(&c).to_lowercase().replace('\0', " ");
        ["discord", "vesktop", "equibop", "legcord", "webcord"].iter().any(|n| exe.contains(n))
    }

    /// The camera the user chose ("" = find the copy). Still only while Discord shows one; and
    /// the one Discord itself has open can't be read, so then its copy.
    pub(super) fn chosen_of(open: &BTreeMap<String, BTreeSet<u32>>, devices: &[(String, String)], chosen: &str, discord: impl Fn(u32) -> bool) -> Look {
        let auto = copy_of(open, &discord);
        if chosen.is_empty() || auto == Look::Nothing { return auto }
        match devices.iter().find(|(_, n)| n == chosen) {
            None => Look::Gone,
            Some((d, _)) if open.get(d).is_some_and(|p| p.iter().any(|p| discord(*p))) => auto,
            Some((d, _)) => Look::Copy(d.clone()),
        }
    }

    fn look(chosen: &str) -> Look {
        chosen_of(&crate::camera_test::open_cameras(), &crate::camera_test::devices(), chosen, is_discord)
    }

    struct Running { child: tokio::process::Child, device: String, err: tokio::task::JoinHandle<String> }

    async fn stop(r: Running) {
        // SIGTERM: ffmpeg finishes the piece it is writing.
        let mut child = r.child;
        if let Some(pid) = child.id() { let _ = std::process::Command::new("kill").arg(pid.to_string()).status(); }
        if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() { let _ = child.kill().await; }
        clog!("camera: let go of {}", r.device);
    }

    pub async fn run(app: AppHandle) {
        let st = app.state::<AppState>();
        sweep();
        let (mut on, mut n, mut seen, mut retry, mut cpu): (Option<Running>, u32, Option<String>, u32, bool) = (None, 0, None, 0, false);
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let buffer = st.status.lock().await.buffer;
            forget_when_off(buffer);
            let wanted = { st.user.lock().await.clip_camera };
            let want = wanted && buffer;
            let chosen = { st.user.lock().await.camera_id.clone() };
            let look = if want { tauri::async_runtime::spawn_blocking(move || look(&chosen)).await.unwrap_or(Look::Nothing) } else { Look::Nothing };
            // It stopped by itself: the camera went away, or the encoder doesn't work.
            if let Some(r) = on.as_mut() {
                if let Ok(Some(_)) = r.child.try_wait() {
                    let r = on.take().unwrap();
                    let why = r.err.await.unwrap_or_default();
                    clog!("camera: {} stopped: {why}", r.device);
                    if why.contains("ncode") { cpu = true }
                    retry = 5; // 10 s
                    set_state(&app, if why.contains("busy") { "busy" } else { "idle" });
                }
            }
            let dev = match &look { Look::Copy(d) => Some(d.clone()), _ => None };
            if on.as_ref().is_some_and(|r| Some(&r.device) != dev.as_ref()) {
                stop(on.take().unwrap()).await;
            }
            if !wanted { forget_now() }
            retry = retry.saturating_sub(1);
            // Twice in a row: Discord opens every camera for a moment to list them.
            if on.is_none() && dev.is_some() && dev == seen && retry == 0 {
                n += 1;
                match start(&app, dev.as_deref().unwrap(), n, cpu) {
                    Ok(r) => { clog!("camera: recording along from {}", r.device); on = Some(r) }
                    Err(e) => { clog!("ERROR camera: {e:#}"); retry = 15 }
                }
            }
            seen = dev;
            if on.is_some() { set_state(&app, "on") }
            else if !want { set_state(&app, "off") }
            else if look == Look::NoCopy { set_state(&app, "nocopy") }
            else if look == Look::Gone { set_state(&app, "gone") }
            else if state() != "busy" || look == Look::Nothing { set_state(&app, "idle") }
        }
    }

    fn start(app: &AppHandle, dev: &str, n: u32, cpu: bool) -> Result<Running> {
        let path = format!("/dev/{dev}");
        let tools = crate::tools::Tools { ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into() };
        let (child, err) = launch(app, &tools, &["-f", "v4l2", "-i", &path], n, cpu)?;
        Ok(Running { child, device: dev.into(), err })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finds_the_copy_of_discords_camera() {
            // 1 = Discord, 2 = the ffmpeg behind both virtual cameras, 3 = the script, 4 = OBS with another one.
            let open = |l: &[(&str, &[u32])]| l.iter().map(|(d, p)| (d.to_string(), p.iter().copied().collect::<BTreeSet<u32>>())).collect::<BTreeMap<_, _>>();
            let d = |p: u32| p == 1;
            assert_eq!(copy_of(&open(&[("video0", &[3]), ("video10", &[1, 2]), ("video11", &[2]), ("video12", &[4])]), d), Look::Copy("video11".into()));
            assert_eq!(copy_of(&open(&[("video0", &[1]), ("video12", &[4])]), d), Look::NoCopy); // a plain webcam
            assert_eq!(copy_of(&open(&[("video10", &[2]), ("video11", &[2])]), d), Look::Nothing);
        }

        #[test]
        fn the_chosen_camera_is_used() {
            let open: BTreeMap<String, BTreeSet<u32>> = [("video10", vec![1, 2]), ("video11", vec![2])].into_iter().map(|(d, p)| (d.to_string(), p.into_iter().collect())).collect();
            let devs: Vec<_> = [("video0", "Real"), ("video10", "Virtual"), ("video11", "Copy")].map(|(d, n)| (d.to_string(), n.to_string())).to_vec();
            let of = |c: &str| chosen_of(&open, &devs, c, |p| p == 1);
            assert_eq!(of(""), Look::Copy("video11".into()));
            assert_eq!(of("Real"), Look::Copy("video0".into()));
            assert_eq!(of("Virtual"), Look::Copy("video11".into())); // Discord has it: its copy
            assert_eq!(of("Unplugged"), Look::Gone);
            assert_eq!(chosen_of(&BTreeMap::new(), &devs, "Real", |p| p == 1), Look::Nothing); // never on by itself
        }
    }
}

#[cfg(windows)]
mod looking_along {
    use super::ring::*;
    use crate::{camera_test, clog, AppState};
    use anyhow::{bail, Context, Result};
    use std::{collections::HashMap, sync::{atomic::{AtomicBool, AtomicU8, Ordering::Relaxed}, Arc}, time::Duration};
    use tauri::{AppHandle, Manager};
    use tokio::{io::AsyncWriteExt, sync::{mpsc, oneshot}};
    use windows::{core::{Ref, HSTRING}, Foundation::TypedEventHandler, Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Capture::{Frames::*, *}, Storage::Streams::{Buffer, DataReader}};

    /// Only used from threads in Windows' "multithreaded" group (every thread that didn't ask
    /// for another one, like the runtime's), where it may be shared.
    #[derive(Clone)]
    struct Cap(MediaCapture);
    unsafe impl Send for Cap {}
    unsafe impl Sync for Cap {}

    /// Whether somebody has a camera for real. Unknown until the first change.
    const UNKNOWN: u8 = 0;
    const FREE: u8 = 1;
    const USED: u8 = 2;

    /// A camera, open but not read.
    struct Watch { id: String, name: String, cap: Cap, used: Arc<AtomicU8> }

    impl Watch {
        fn used(&self) -> bool { self.used.load(Relaxed) == USED }
    }

    impl Drop for Watch {
        fn drop(&mut self) { let _ = self.cap.0.Close(); }
    }

    /// A picture: width, height and its bytes (NV12).
    pub(super) type Frame = (u32, u32, Vec<u8>);

    struct Running { child: tokio::process::Child, id: String, name: String, err: tokio::task::JoinHandle<String>, reader: MediaFrameReader, end: oneshot::Sender<()> }

    /// Camera drivers can hang: never wait for one longer than this.
    async fn slow<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
        tokio::time::timeout(Duration::from_secs(10), tauri::async_runtime::spawn_blocking(f)).await.context("the camera did not answer")??
    }

    fn open(id: String, name: String) -> Result<Watch> {
        let cap = Cap(camera_test::open_shared(&HSTRING::from(&id))?);
        let used = Arc::new(AtomicU8::new(UNKNOWN));
        let w = Watch { id, name: name.clone(), cap, used: used.clone() };
        w.cap.0.CaptureDeviceExclusiveControlStatusChanged(&TypedEventHandler::new(move |_, e: Ref<MediaCaptureDeviceExclusiveControlStatusChangedEventArgs>| {
            let on = e.ok()?.Status()? == MediaCaptureDeviceExclusiveControlStatus::SharedReadOnlyAvailable;
            let now = if on { USED } else { FREE };
            if used.swap(now, Relaxed) != now { clog!("camera: {name} is {}", if on { "in use" } else { "free" }) }
            Ok(())
        }))?;
        Ok(w)
    }

    pub(super) fn nv12(b: &SoftwareBitmap) -> Result<Frame> {
        let b = if b.BitmapPixelFormat()? == BitmapPixelFormat::Nv12 { b.clone() } else { SoftwareBitmap::Convert(b, BitmapPixelFormat::Nv12)? };
        let (w, h) = (b.PixelWidth()? as u32, b.PixelHeight()? as u32);
        let buf = Buffer::Create(w * h * 3 / 2)?;
        b.CopyToBuffer(&buf)?;
        let mut v = vec![0u8; buf.Length()? as usize];
        if v.len() != (w * h * 3 / 2) as usize { bail!("a picture of {w}x{h} came as {} bytes", v.len()) }
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
        Ok((w, h, v))
    }

    /// Starts reading; the pictures come out of the channel (a full one drops them).
    fn read(cap: &Cap) -> Result<(MediaFrameReader, mpsc::Receiver<Frame>)> {
        let cap = &cap.0;
        let src = camera_test::colour(cap)?;
        // Many webcams send JPEG: Windows makes plain pictures of it.
        let reader = cap.CreateFrameReaderWithSubtypeAsync(&src, &HSTRING::from("NV12")).and_then(|r| r.get())
            .or_else(|_| cap.CreateFrameReaderAsync(&src)?.get())?;
        let (tx, rx) = mpsc::channel(3);
        let told = AtomicBool::new(false);
        reader.FrameArrived(&TypedEventHandler::new(move |r: Ref<MediaFrameReader>, _| {
            // Nothing new since the last one: not an error (windows-rs gives "success" as the error then).
            let frame = match r.ok()?.TryAcquireLatestFrame() { Err(e) if e.code().is_ok() => return Ok(()), f => f };
            let got = frame.and_then(|f| f.VideoMediaFrame()).and_then(|v| v.SoftwareBitmap());
            match got.map_err(Into::into).and_then(|b| nv12(&b)) {
                Ok(f) => { let _ = tx.try_send(f); }
                Err(e) => if !told.swap(true, Relaxed) { clog!("camera: a picture could not be read: {e:#}") }
            }
            Ok(())
        }))?;
        let st = reader.StartAsync()?.get()?;
        if st != MediaFrameReaderStartStatus::Success { bail!("could not start reading ({})", st.0) }
        Ok((reader, rx))
    }

    /// Whole pictures only, until told to stop or the size changes; then ffmpeg sees the end and finishes its piece.
    pub(super) async fn feed(mut to: tokio::process::ChildStdin, first: Frame, mut rx: mpsc::Receiver<Frame>, mut end: oneshot::Receiver<()>) {
        let (w, h) = (first.0, first.1);
        let mut f = Some(first);
        while let Some((_, _, v)) = f.filter(|f| (f.0, f.1) == (w, h)) {
            if to.write_all(&v).await.is_err() { return }
            f = tokio::select! { biased; _ = &mut end => None, f = rx.recv() => f };
        }
    }

    /// ffmpeg's input: when a picture comes in is its time (in ms), at a steady 30 a second.
    pub(super) fn input(w: u32, h: u32) -> Vec<String> {
        ["-f", "rawvideo", "-pix_fmt", "nv12", "-framerate", "1000", "-s", &format!("{w}x{h}"), "-i", "pipe:0", "-vf", "fps=30"].map(String::from).to_vec()
    }

    async fn start(app: &AppHandle, w: &Watch, n: u32, cpu: bool) -> Result<Running> {
        let tools = crate::tools::ensure(&app.state::<AppState>().obs.data_dir, |_| {}).await?;
        // That can have been a download: reading a camera nobody has any more would turn it on.
        if !w.used() { bail!("the camera is free again") }
        let cap = w.cap.clone();
        let (reader, mut rx) = slow(move || read(&cap)).await?;
        let r = async {
            let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.ok().flatten().context("no picture came")?;
            let args = input(first.0, first.1);
            let (mut child, err) = launch(app, &tools, &args.iter().map(String::as_str).collect::<Vec<_>>(), n, cpu)?;
            clog!("camera: recording along from {} ({}x{})", w.name, first.0, first.1);
            let (end, ended) = oneshot::channel();
            tokio::spawn(feed(child.stdin.take().context("no input")?, first, rx, ended));
            anyhow::Ok((child, err, end))
        }.await;
        match r {
            Ok((child, err, end)) => Ok(Running { child, id: w.id.clone(), name: w.name.clone(), err, reader, end }),
            Err(e) => { let _ = slow(move || { let _ = reader.Close(); Ok(()) }).await; Err(e) }
        }
    }

    async fn stop(r: Running) {
        // The camera first: it must go off with Discord's.
        let (reader, mut child) = (r.reader, r.child);
        let _ = slow(move || { let _ = reader.StopAsync().and_then(|a| a.get()); let _ = reader.Close(); Ok(()) }).await;
        let _ = r.end.send(());
        if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() { let _ = child.kill().await; }
        clog!("camera: let go of {}", r.name);
    }

    pub async fn run(app: AppHandle) {
        let st = app.state::<AppState>();
        sweep();
        let (mut watches, mut on, mut tick, mut n): (Vec<Watch>, Option<Running>, u32, u32) = (vec![], None, 0, 0);
        let (mut discord, mut retry, mut seen, mut cpu, mut there, mut denied) = (false, 0u32, 0u32, false, true, false);
        // Cameras that didn't open: not again before this tick.
        let mut later: HashMap<String, u32> = HashMap::new();
        let mut other: Vec<String> = vec![]; // for the log: who had it, last time it wasn't Discord
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            tick = tick.wrapping_add(1);
            let (wanted, chosen) = { let u = st.user.lock().await; (u.clip_camera, u.camera_id.clone()) };
            let buffer = st.status.lock().await.buffer;
            if wanted && buffer && tick % 5 == 0 {
                let now = tauri::async_runtime::spawn_blocking(crate::soundapps::discord_runs).await.unwrap_or(false);
                if now != discord { clog!("camera: Discord {}", if now { "is running" } else { "isn't running" }) }
                discord = now;
            }
            let go = wanted && buffer && discord;
            if !go { if let Some(r) = on.take() { stop(r).await } }
            if !buffer { discord = false }
            forget_when_off(buffer);
            if !wanted {
                forget_now();
                let old = std::mem::take(&mut watches);
                if !old.is_empty() { let _ = slow(move || { drop(old); Ok(()) }).await; }
                (seen, retry) = (0, 0);
                later.clear();
                set_state(&app, "off");
                continue;
            }
            // The cameras to look at: the chosen one, or all of them.
            if tick % 5 == 0 {
                let list = slow(|| Ok(camera_test::cameras())).await.unwrap_or_default();
                let list: Vec<_> = list.into_iter().filter(|c| chosen.is_empty() || c.0 == chosen).collect();
                there = !list.is_empty();
                let (keep, old): (Vec<_>, Vec<_>) = watches.into_iter().partition(|w| list.iter().any(|c| c.0 == w.id));
                watches = keep;
                if on.as_ref().is_some_and(|r| old.iter().any(|w| w.id == r.id)) { stop(on.take().unwrap()).await }
                if !old.is_empty() { let _ = slow(move || { drop(old); Ok(()) }).await; }
                for (id, name) in list {
                    if watches.iter().any(|w| w.id == id) || later.get(&id).is_some_and(|t| *t > tick) { continue }
                    let (i, m) = (id.clone(), name.clone());
                    match slow(move || open(i, m)).await {
                        Ok(w) => { clog!("camera: looking at {name}"); denied = false; watches.push(w) }
                        Err(e) => {
                            clog!("camera: {name} can't be looked at: {e:#}");
                            denied = camera_test::is_denied(&e);
                            later.insert(id, tick + 60);
                        }
                    }
                }
            }
            if !go {
                (seen, retry) = (0, 0);
                set_state(&app, if !there && !chosen.is_empty() { "gone" } else if denied { "denied" } else { "idle" });
                continue;
            }
            // In use before Clipper looked: ask, now and then.
            if tick % 10 == 1 {
                let only = watches.len() == 1;
                for w in watches.iter().filter(|w| w.used.load(Relaxed) == UNKNOWN) {
                    let id = w.id.clone();
                    if slow(move || Ok(camera_test::with_discord(&id, only))).await.unwrap_or(false)
                        && w.used.compare_exchange(UNKNOWN, USED, Relaxed, Relaxed).is_ok() { clog!("camera: Discord had {} already", w.name) }
                }
            }
            // It stopped by itself: another picture size, the camera went away, or the encoder doesn't work.
            if on.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(Some(_)))) {
                let r = on.take().unwrap();
                let why = tokio::time::timeout(Duration::from_secs(2), r.err).await.ok().and_then(|w| w.ok()).unwrap_or_default();
                clog!("camera: {} stopped: {why}", r.name);
                if why.contains("ncode") { cpu = true }
                let reader = r.reader;
                let _ = slow(move || { let _ = reader.Close(); Ok(()) }).await;
                retry = if why.is_empty() { 1 } else { 10 };
            }
            // Nobody has it any more: Clipper lets go too.
            if on.as_ref().is_some_and(|r| !watches.iter().any(|w| w.id == r.id && w.used())) { stop(on.take().unwrap()).await }
            retry = retry.saturating_sub(1);
            let used = watches.iter().find(|w| w.used());
            seen = if used.is_some() { seen + 1 } else { 0 };
            // Twice in a row: programs open every camera for a moment to list them.
            if let (None, Some(w), true, 0) = (&on, used, seen > 1, retry) {
                // Windows doesn't always say who it is; when it does, it must be Discord.
                let who = slow(|| Ok(camera_test::who())).await.unwrap_or_default();
                if !who.is_empty() && !who.iter().any(|p| crate::soundapps::is_discord(p)) {
                    if other != who { clog!("camera: {} is used by {who:?}, not by Discord", w.name) }
                    other = who;
                    retry = 10;
                } else {
                    n += 1;
                    match start(&app, w, n, cpu).await {
                        Ok(r) => on = Some(r),
                        Err(e) => { clog!("ERROR camera: {e:#}"); denied = camera_test::is_denied(&e); retry = 30 }
                    }
                }
            }
            set_state(&app, if on.is_some() { "on" } else if !there && !chosen.is_empty() { "gone" } else if denied { "denied" } else { "idle" });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Pictures as a webcam sends them (YUY2) come out as NV12, whole.
        #[test]
        fn a_picture_becomes_nv12() {
            let b = SoftwareBitmap::Create(BitmapPixelFormat::Yuy2, 640, 360).unwrap();
            let (w, h, v) = nv12(&b).unwrap();
            assert_eq!((w, h, v.len()), (640, 360, 640 * 360 * 3 / 2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_seconds_of_the_clip() {
        let p = |a: f64, b: f64| Piece { file: format!("{a}").into(), start: a, end: b };
        let ring = [p(0., 2.), p(2., 4.), p(4., 6.), p(9., 11.), p(11., 11.5)];
        assert_eq!(pick(&ring, 2.5, 5.0), [p(2., 4.), p(4., 6.)]);
        assert_eq!(pick(&ring, 1.0, 11.5), [p(0., 2.), p(2., 4.), p(4., 6.)]); // the longest stretch
        assert_eq!(pick(&ring, 5.5, 11.5), [p(9., 11.), p(11., 11.5)]);
        assert!(pick(&ring, 6.5, 8.5).is_empty() && pick(&[], 0.0, 9.0).is_empty());
    }

    #[test]
    fn the_camera_follows_its_clip() {
        let t = crate::testutil::TempDir::new("cams");
        let c = Cams::new(&t);
        std::fs::create_dir_all(c.dir()).unwrap();
        let (a, b) = (t.join("a.mp4"), t.join("b.mp4"));
        let file = c.dir().join("1.mp4");
        for f in [&a, &file, &c.dir().join("stray.mp4")] { std::fs::write(f, "x").unwrap(); }
        c.set(&a, Cam { file: file.clone(), offset: -0.5, place: None });
        let old = fav_key(&a.to_string_lossy());
        std::fs::rename(&a, &b).unwrap();
        c.moved_many(&[(old, b.clone())]);
        c.place(&b, Place { x: 9.0, y: f64::NAN, w: 0.3 });
        assert!(c.of(&a).is_none());
        assert_eq!(c.of(&b).unwrap().place, Some(Place { x: 0.7, y: 0.70, w: 0.3 }));
        c.clean(&[]);
        assert!(file.exists() && !c.dir().join("stray.mp4").exists());
        std::fs::remove_file(&b).unwrap();
        c.clean(&[]);
        assert!(!file.exists() && c.all().is_empty());
    }

    #[test]
    fn no_camera_goes_by_mistake() {
        let t = crate::testutil::TempDir::new("cams-stay");
        let c = Cams::new(&t);
        let (clips, cam) = (t.join("Clips"), |n: &str| c.dir().join(n));
        for d in [&clips.join("Portal"), &c.dir()] { std::fs::create_dir_all(d).unwrap(); }
        let clip = clips.join("Portal").join("a.mp4");
        for f in [&clip, &cam("1.mp4")] { std::fs::write(f, "x").unwrap(); }
        c.set(&clip, Cam { file: cam("1.mp4"), offset: 0.0, place: None });
        // The drive with the clips is gone: nothing goes.
        std::fs::remove_dir_all(&clips).unwrap();
        c.clean(&[]);
        assert!(cam("1.mp4").exists());
        // The clips folder is there, the emptied game folder isn't: the clip was deleted.
        std::fs::create_dir_all(&clips).unwrap();
        crate::clips::mark(&clips).unwrap();
        c.clean(&[]);
        assert!(!cam("1.mp4").exists());
        // A list that can't be read says nothing about the files, now and after the next save.
        std::fs::write(cam("2.mp4"), "x").unwrap();
        std::fs::write(t.join("camera.json"), "{ damaged").unwrap();
        c.clean(&[]);
        c.set(&clips.join("b.mp4"), Cam { file: cam("3.mp4"), offset: 0.0, place: None });
        c.clean(&[]);
        assert!(cam("2.mp4").exists());
    }
}
