//! The Linux recorder: gpu-screen-recorder (gsr) in replay mode, driven over its
//! own unix socket (`-ipc`). One process does the buffer and recordings; OBS is
//! never started on Linux (owner, 2026-12-22).
//!
//! gsr records every sound source on its own track without filters. `finish` makes
//! the clip out of that: a Mix track in front with the volumes and the microphone's
//! filters, the sources behind it, the picture copied as it is.

use crate::{
    clog,
    recorder::{Event, Output},
    settings::{AudioSettings, GameAudioMode},
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex as StdMutex,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::Command,
    sync::{broadcast, Mutex},
};

pub const EXE: &str = "gpu-screen-recorder";
/// gsr drops whole keyframe groups, so a clip of N s needs N plus one interval.
const KEYINT_SECS: u32 = 1;
/// The names Discord (and its other clients) plays sound under in PipeWire.
pub const DISCORD_APPS: [&str; 7] = ["Discord", "WEBRTC VoiceEngine", "vesktop", "webcord", "legcord", "equibop", "discord-screenaudio"];

/// Never game sound, by the name it plays under in PipeWire: Clipper itself and its chime, and music players.
/// (`AudioSettings::music_apps` has the Windows programs and what the user adds.)
const NOT_GAME: [&str; 25] = ["clipper", "pw-play", "paplay", "Tonal", "Spotify", "spotify-launcher", "ncspot", "librespot", "Strawberry", "Rhythmbox",
    "Lollypop", "Amberol", "Elisa", "Clementine", "Audacious", "DeaDBeeF", "Quod Libet", "Tauon", "Cider", "Feishin", "Supersonic", "tidal-hifi",
    "YouTube Music", "Music Player Daemon", "cmus"];
/// Also left out of "Only the game": browsers and video players.
const NOT_ONLY_GAME: [&str; 14] = ["Firefox", "LibreWolf", "Zen", "Chromium", "Google Chrome", "Helium", "Brave", "Microsoft Edge", "Vivaldi", "Opera",
    "mpv", "VLC media player", "VLC media player (LibVLC 3.0.24)", "Haruna"];

/// Everything the gsr process is started with; another value needs a new process.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// Monitor name ("DP-1").
    pub monitor: String,
    pub buffer_secs: u32,
    pub fps: u32,
    pub kbps: u32,
    pub cpu: bool,
    pub dir: PathBuf,
    /// Track name and gsr audio source, in track order.
    pub audio: Vec<(String, String)>,
}

/// One track per source: Game, Discord, Mic and the extra apps.
pub fn sources(a: &AudioSettings) -> Vec<(String, String)> {
    let any = |names: &[&str], kind: &str| names.iter().map(|n| format!("{kind}:{n}")).collect::<Vec<_>>().join("|");
    let extra: Vec<&str> = a.apps.iter().take(2).map(|x| x.exe.as_str()).collect();
    // Programs with a track of their own must not be in the game's sound as well.
    let mut own: Vec<&str> = extra.clone();
    if a.discord_enabled {
        own.extend(DISCORD_APPS);
    }
    let mut v = vec![];
    match a.game_mode {
        GameAudioMode::Off => {}
        GameAudioMode::Desktop => v.push(("Desktop".to_string(), device(&a.desktop_device, "default_output"))),
        GameAudioMode::Game | GameAudioMode::ExceptMusic => {
            let music = a.game_mode == GameAudioMode::ExceptMusic;
            let mut leave_out = own;
            leave_out.extend(NOT_GAME);
            leave_out.extend(a.music_apps.iter().map(|m| m.trim_end_matches(".exe")).filter(|m| !NOT_GAME.iter().any(|n| n.eq_ignore_ascii_case(m))));
            if !music {
                leave_out.extend(NOT_ONLY_GAME);
            }
            let src = if leave_out.is_empty() { "default_output".into() } else { any(&leave_out, "app-inverse") };
            v.push((if music { "Game & apps" } else { "Game" }.to_string(), src));
        }
    }
    if a.discord_enabled {
        v.push(("Discord".into(), any(&DISCORD_APPS, "app")));
    }
    if a.mic_enabled {
        v.push(("Mic".into(), device(&a.mic_device, "default_input")));
    }
    v.extend(a.apps.iter().take(2).map(|x| (x.name.clone(), format!("app:{}", x.exe))));
    v
}

/// The program that is being clipped is the game: an added browser or music player keeps its sound.
pub fn keep_sound_of(audio: &mut [(String, String)], names: &[String]) {
    for (_, src) in audio.iter_mut().filter(|(n, _)| n == "Game" || n == "Game & apps") {
        let kept: Vec<&str> = src.split('|')
            .filter(|s| s.strip_prefix("app-inverse:").is_none_or(|n| !names.iter().any(|m| m.eq_ignore_ascii_case(n))))
            .collect();
        *src = if kept.is_empty() { "default_output".into() } else { kept.join("|") };
    }
}

/// Adds the other names of a program next to the one in the settings, in every source that has it.
pub fn also_known(audio: &mut [(String, String)], names: &[(String, Vec<String>)]) {
    for (_, src) in audio.iter_mut() {
        let mut parts: Vec<String> = src.split('|').map(String::from).collect();
        for part in parts.clone() {
            let Some((kind, name)) = part.split_once(':').filter(|(k, _)| k.starts_with("app")) else { continue };
            for other in names.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).flat_map(|(_, o)| o) {
                let new = format!("{kind}:{other}");
                if !other.is_empty() && !other.contains('|') && !parts.iter().any(|p| p.eq_ignore_ascii_case(&new)) {
                    parts.push(new);
                }
            }
        }
        *src = parts.join("|");
    }
}

/// The running process records another microphone than wanted, or none, while the wanted one is
/// there. One that was unplugged is no reason: the buffer would be lost for nothing.
pub fn mic_changed(have: &Setup, want: Option<&str>, present: impl Fn(&str) -> bool) -> bool {
    let Some(want) = want else { return false };
    let has = have.audio.iter().find(|(n, _)| n == "Mic").map(|(_, src)| src.as_str());
    has != Some(want) && want.strip_prefix("device:").is_some_and(present)
}

fn device(id: &str, default: &str) -> String {
    if id.is_empty() || id == "default" { default.into() } else { format!("device:{id}") }
}

pub fn args(s: &Setup, socket: &Path) -> Vec<String> {
    let dir = s.dir.to_string_lossy().into_owned();
    let mut v: Vec<String> = [
        "-w", &s.monitor, "-c", "mp4", "-k", "h264", "-bm", "cbr", "-q", &s.kbps.to_string(),
        "-f", &s.fps.to_string(), "-keyint", &KEYINT_SECS.to_string(),
        "-r", &(s.buffer_secs + KEYINT_SECS).to_string(), "-encoder", if s.cpu { "cpu" } else { "gpu" },
        "-ac", "aac", "-ab", "192", "-v", "no", "-o", &dir, "-ro", &dir, "-ipc", &socket.to_string_lossy(),
    ]
    .map(String::from)
    .to_vec();
    for (_, src) in &s.audio {
        v.extend(["-a".into(), src.clone()]);
    }
    v
}

/// The ffmpeg filter for the Mix (`[mix]`) and, with a microphone, its own
/// filtered track (`[mic]`). None without sound. `mic_right`: the microphone is
/// only on the right channel (the second input of an audio interface).
pub fn mix_filter(names: &[String], a: &AudioSettings, model: Option<&Path>, mic_right: bool) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut graph = String::new();
    let mut mixed = String::new();
    let mut app = 0;
    for (i, n) in names.iter().enumerate() {
        let vol = match n.as_str() {
            "Game" | "Desktop" | "Game & apps" => a.game_volume,
            "Discord" => a.discord_volume,
            "Mic" => a.mic_volume,
            _ => {
                app += 1;
                a.app_volumes.get(app - 1).copied().unwrap_or(1.0)
            }
        }
        .clamp(0.0, 20.0);
        if n == "Mic" {
            let mut f: Vec<String> = vec![];
            if let Some(m) = model.filter(|_| a.mic_noise_suppression) {
                // Mono float and adenorm: without them arnndn gives NaNs on silence. It works in blocks of
                // 480 samples and reads past the end of a shorter last one: a loud pop at the end of the
                // clip (0.9.0 to 0.10.0-test.8). asetnsamples fills that block up with silence.
                f.push(format!("pan=mono|c0=c{},aformat=sample_fmts=flt:sample_rates=48000,highpass=f=80,adenorm,asetnsamples=n=480:p=1,arnndn=m='{}'", mic_right as u8, m.display()));
                // RNNoise leaves some hiss, which the boost lifts: what is under -60 dB (soft speech is
                // well above it) goes down, 24 dB at most, so pauses are quiet and words stay whole.
                f.push("agate=threshold=0.001:ratio=3:range=0.06:attack=8:release=220:knee=6".into());
            } else if a.mic_mono {
                f.push("aformat=channel_layouts=mono".into());
            }
            if a.mic_boost_db > 0.05 {
                f.push(format!("volume={:.1}dB", a.mic_boost_db.clamp(0.0, 30.0)));
            }
            f.push("alimiter=limit=0.89:release=60:level=disabled".into());
            f.push("aformat=channel_layouts=stereo".into());
            graph += &format!("[0:a:{i}]{},asplit[mic][micm];[micm]volume={vol}[m{i}];", f.join(","));
        } else {
            graph += &format!("[0:a:{i}]volume={vol}[m{i}];");
        }
        mixed += &format!("[m{i}]");
    }
    Some(format!("{graph}{mixed}amix=inputs={}:normalize=0:duration=longest,alimiter=limit=0.97:level=disabled[mix]", names.len()))
}

struct Proc {
    pid: u32,
    setup: Setup,
    socket: PathBuf,
}

pub struct Gsr {
    /// One start or stop at a time: two at once would leave a process nobody knows.
    ops: Mutex<()>,
    proc: Mutex<Option<Proc>>,
    /// What the buffer should run with once the recording that kept the old process is done.
    stale: StdMutex<Option<Setup>>,
    /// The last file being finished: files are handed over in the order they were made.
    last: StdMutex<Option<tokio::task::JoinHandle<()>>>,
    events: broadcast::Sender<Event>,
    /// The buffer is on for the user (the process may also run just for a recording).
    buffer: AtomicBool,
    recording: AtomicBool,
    next: AtomicU64,
    /// The audio settings a clip is mixed with (read when it is saved).
    mix: StdMutex<AudioSettings>,
    model: StdMutex<Option<PathBuf>>,
}

impl Gsr {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            ops: Mutex::new(()),
            proc: Mutex::new(None),
            stale: StdMutex::new(None),
            last: StdMutex::new(None),
            events: broadcast::channel(1024).0,
            buffer: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            next: AtomicU64::new(1),
            mix: StdMutex::new(AudioSettings::default()),
            model: StdMutex::new(None),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    pub fn buffer_active(&self) -> bool {
        self.buffer.load(Ordering::SeqCst)
    }

    pub fn recording(&self) -> bool {
        self.recording.load(Ordering::SeqCst)
    }

    /// Volumes and microphone filters: used from the next saved clip on.
    pub fn set_mix(&self, a: AudioSettings, model: Option<PathBuf>) {
        *self.mix.lock().unwrap() = a;
        *self.model.lock().unwrap() = model;
    }

    /// What the running process records, if any.
    pub async fn running(&self) -> Option<Setup> {
        self.proc.lock().await.as_ref().map(|p| p.setup.clone())
    }

    pub async fn start_buffer(self: &Arc<Self>, setup: Setup) -> Result<()> {
        let _one = self.ops.lock().await;
        if self.buffer_active() {
            return Ok(());
        }
        self.emit(Event::Buffer { active: false, state: Output::Starting });
        let wanted = setup.clone();
        if let Err(e) = self.ensure(setup).await {
            self.emit(Event::Buffer { active: false, state: Output::Stopped });
            return Err(e);
        }
        *self.stale.lock().unwrap() = (self.running().await.as_ref() != Some(&wanted)).then_some(wanted);
        self.buffer.store(true, Ordering::SeqCst);
        self.emit(Event::Buffer { active: true, state: Output::Started });
        Ok(())
    }

    pub async fn stop_buffer(self: &Arc<Self>) -> Result<()> {
        let _one = self.ops.lock().await;
        *self.stale.lock().unwrap() = None;
        if !self.buffer.swap(false, Ordering::SeqCst) {
            bail!("the buffer isn't running");
        }
        // A recording lives in the same process: that one goes on.
        if !self.recording() {
            self.quit().await;
        }
        self.emit(Event::Buffer { active: false, state: Output::Stopped });
        Ok(())
    }

    /// The last `secs` of the buffer; `Event::BufferSaved` follows with the finished file.
    pub async fn save(self: &Arc<Self>, secs: u32) -> Result<()> {
        anyhow::ensure!(self.buffer_active(), "the buffer isn't running");
        let names = self.track_names().await;
        let end = crate::camera::clock(); // the buffer is cut off here: the camera of the clip too
        let raw = self.ask("save-replay", json!({ "seconds": secs + KEYINT_SECS })).await?;
        let raw = PathBuf::from(raw.as_str().context("the recorder gave no file")?);
        let me = self.clone();
        self.in_order(async move {
            let file = me.finish(raw, names).await;
            crate::camera::saved_at(&file, end);
            me.emit(Event::BufferSaved(file));
        });
        Ok(())
    }

    pub async fn start_record(self: &Arc<Self>, setup: Setup) -> Result<()> {
        let _one = self.ops.lock().await;
        anyhow::ensure!(!self.recording(), "a recording is already running");
        self.ensure(setup).await?;
        if let Err(e) = self.ask("start-replay-recording", Value::Null).await {
            if !self.buffer_active() {
                self.quit().await;
            }
            return Err(e);
        }
        self.recording.store(true, Ordering::SeqCst);
        self.emit(Event::Record { active: true, state: Output::Started, path: None });
        Ok(())
    }

    pub async fn stop_record(self: &Arc<Self>) -> Result<()> {
        let _one = self.ops.lock().await;
        anyhow::ensure!(self.recording(), "no recording is running");
        self.emit(Event::Record { active: true, state: Output::Stopping, path: None });
        let names = self.track_names().await; // before the process may go
        let raw = self.ask("stop-replay-recording", Value::Null).await;
        self.recording.store(false, Ordering::SeqCst);
        let stale = self.stale.lock().unwrap().take();
        if !self.buffer_active() {
            self.quit().await;
        } else if let Some(setup) = stale {
            // The buffer was started again with other settings during the recording.
            self.quit().await;
            if let Err(e) = self.ensure(setup).await {
                clog!("ERROR the buffer could not go on after the recording: {e:#}");
                self.buffer.store(false, Ordering::SeqCst);
                self.emit(Event::Disconnected);
            }
        }
        let me = self.clone();
        match raw {
            Ok(v) => {
                let raw = v.as_str().map(PathBuf::from);
                self.in_order(async move {
                    let path = match raw {
                        Some(r) => Some(me.finish(r, names).await),
                        None => None,
                    };
                    me.emit(Event::Record { active: false, state: Output::Stopped, path });
                });
                Ok(())
            }
            Err(e) => {
                self.emit(Event::Record { active: false, state: Output::Stopped, path: None });
                Err(e)
            }
        }
    }

    /// Close gsr. A recording is finished first, so its file is never cut off.
    pub async fn quit(&self) {
        let Some(p) = self.proc.lock().await.take() else { return };
        let _ = request(&p.socket, 0, "stop", Value::Null, Duration::from_secs(3)).await;
        for _ in 0..30 {
            if !alive(p.pid) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        clog!("gpu-screen-recorder didn't stop: closing it");
        signal(p.pid, "-KILL");
    }

    /// Everything off, as when the process died: `Event::Disconnected` follows.
    pub async fn close(&self) {
        let _one = self.ops.lock().await;
        *self.stale.lock().unwrap() = None;
        let was = self.buffer.swap(false, Ordering::SeqCst) | self.recording.swap(false, Ordering::SeqCst);
        self.quit().await;
        if was {
            self.emit(Event::Disconnected);
        }
    }

    /// A process with this setup: the running one, or a new one. A running one is
    /// only replaced while nothing is buffered or recorded with it. Needs `ops`.
    async fn ensure(self: &Arc<Self>, setup: Setup) -> Result<()> {
        if let Some(have) = self.running().await {
            if have == setup || self.recording() || self.buffer_active() {
                return Ok(());
            }
            self.quit().await;
        }
        std::fs::create_dir_all(&setup.dir)?;
        let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let socket = run.join(format!("clipper-gsr-{}-{id}.sock", std::process::id()));
        let mut child = Command::new(EXE)
            .args(args(&setup, &socket))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("could not start {EXE}"))?;
        let pid = child.id().context("the recorder stopped right away")?;
        // Its last words explain a failed start; devices in them stay out of the log otherwise.
        let last = Arc::new(StdMutex::new(String::new()));
        if let Some(err) = child.stderr.take() {
            let last = last.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if l.contains("rror") {
                        *last.lock().unwrap() = l;
                    }
                }
            });
        }
        let why = || {
            let l = last.lock().unwrap().clone();
            if l.is_empty() { "gpu-screen-recorder didn't start".to_string() } else { l }
        };
        for _ in 0..100 {
            if let Some(st) = child.try_wait()? {
                tokio::time::sleep(Duration::from_millis(50)).await; // the last line
                bail!("{} ({st})", why());
            }
            if UnixStream::connect(&socket).await.is_ok() {
                clog!("recorder: gpu-screen-recorder on {} ({} s, {} kbit/s, {} audio tracks)",
                    setup.monitor, setup.buffer_secs, setup.kbps, setup.audio.len());
                *self.proc.lock().await = Some(Proc { pid, setup, socket });
                let me = self.clone();
                tokio::spawn(async move { me.watch(child, pid).await });
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = child.kill().await;
        bail!("{}", why());
    }

    /// gsr ended: expected after `quit`, otherwise everything it did is over.
    async fn watch(self: Arc<Self>, mut child: tokio::process::Child, pid: u32) {
        let status = child.wait().await;
        let mut p = self.proc.lock().await;
        if p.as_ref().map(|p| p.pid) != Some(pid) {
            return;
        }
        *p = None;
        drop(p);
        clog!("ERROR gpu-screen-recorder stopped by itself ({status:?})");
        // Before the event: whoever hears it may start again right away.
        self.buffer.store(false, Ordering::SeqCst);
        self.recording.store(false, Ordering::SeqCst);
        self.emit(Event::Disconnected);
    }

    async fn ask(&self, name: &str, data: Value) -> Result<Value> {
        let socket = self.proc.lock().await.as_ref().map(|p| p.socket.clone()).context("the recorder is not connected")?;
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        // Saving a long recording can take a while on a slow disk.
        request(&socket, id, name, data, Duration::from_secs(60)).await
    }

    fn in_order(&self, job: impl std::future::Future<Output = ()> + Send + 'static) {
        let mut last = self.last.lock().unwrap();
        let before = last.take();
        *last = Some(tokio::spawn(async move {
            if let Some(b) = before {
                let _ = b.await;
            }
            job.await;
        }));
    }

    /// The tracks in what the running process writes.
    async fn track_names(&self) -> Vec<String> {
        self.running().await.map(|s| s.audio).unwrap_or_default().into_iter().map(|(n, _)| n).collect()
    }

    /// Raw file → clip with a Mix track. Keeps the raw file when that fails.
    async fn finish(&self, raw: PathBuf, names: Vec<String>) -> PathBuf {
        let audio = self.mix.lock().unwrap().clone();
        let model = self.model.lock().unwrap().clone();
        let right = match names.iter().position(|n| n == "Mic") {
            Some(i) if model.is_some() && audio.mic_noise_suppression => only_right(&raw, i).await,
            _ => false,
        };
        let Some(filter) = mix_filter(&names, &audio, model.as_deref(), right) else { return raw };
        let stem = raw.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let (part, out) = (raw.with_file_name(format!("{stem}-mix.part.mp4")), raw.with_file_name(format!("{stem}-mix.mp4")));
        let mut c = crate::tools::command(Path::new("ffmpeg"));
        c.args(["-v", "error", "-nostdin", "-y", "-i"]).arg(&raw).args(["-filter_complex", &filter, "-map", "0:v", "-map", "[mix]"]);
        for (i, n) in names.iter().enumerate() {
            if n == "Mic" { c.args(["-map", "[mic]"]) } else { c.args(["-map".to_string(), format!("0:a:{i}")]) };
        }
        c.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart+use_metadata_tags"]);
        c.args(crate::editor::MIX_FIRST);
        for (i, n) in std::iter::once("Mix").chain(names.iter().map(String::as_str)).enumerate() {
            c.args([format!("-metadata:s:a:{i}"), format!("handler_name={n}"), format!("-metadata:s:a:{i}"), format!("name={n}")]);
        }
        let done = c.arg(&part).stdin(Stdio::null()).output().await;
        match done {
            Ok(o) if o.status.success() && std::fs::rename(&part, &out).is_ok() => {
                let _ = std::fs::remove_file(&raw);
                out
            }
            other => {
                let why = other.map(|o| String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or_default().to_string()).unwrap_or_else(|e| e.to_string());
                clog!("ERROR mixing the sound: {why}; keeping the clip as recorded");
                let _ = std::fs::remove_file(&part);
                raw
            }
        }
    }
}

/// Whether an audio track has its sound on the right channel only (the left 20 dB quieter or more).
async fn only_right(file: &Path, track: usize) -> bool {
    let mut c = crate::tools::command(Path::new("ffmpeg"));
    c.args(["-hide_banner", "-nostats", "-nostdin", "-i"]).arg(file)
        .args(["-map", &format!("0:a:{track}"), "-af", "astats=measure_overall=none:measure_perchannel=RMS_level", "-f", "null", "-"]);
    let Ok(out) = c.stdin(Stdio::null()).output().await else { return false };
    right_louder(&String::from_utf8_lossy(&out.stderr))
}

fn right_louder(astats: &str) -> bool {
    // "-inf" (digital silence) parses as minus infinity.
    let db: Vec<f64> = astats.lines().filter_map(|l| l.split("RMS level dB:").nth(1)?.trim().parse().ok()).collect();
    matches!(db[..], [l, r] if r.is_finite() && r - l >= 20.0)
}

async fn request(socket: &Path, id: u64, name: &str, data: Value, wait: Duration) -> Result<Value> {
    let talk = async {
        let (read, mut write) = UnixStream::connect(socket).await?.into_split();
        let mut msg = json!({ "id": id, "name": name });
        if !data.is_null() {
            msg["data"] = data;
        }
        write.write_all(format!("{msg}\n").as_bytes()).await?;
        let mut line = String::new();
        BufReader::new(read).read_line(&mut line).await?;
        reply(&line)
    };
    tokio::time::timeout(wait, talk).await.context("the recorder did not answer")?
}

fn reply(line: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(line).context("the recorder closed the connection")?;
    if v["result"] != "ok" {
        bail!("{}", v["data"].as_str().unwrap_or("the recorder refused"));
    }
    Ok(v["data"].clone())
}

fn alive(pid: u32) -> bool {
    // A zombie is gone too: `watch` still has to collect it.
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.rsplit(") ").next().unwrap_or("Z").starts_with('Z'))
}

/// A recorder whose Clipper crashed would go on forever: end it at the next start.
pub fn end_orphans() {
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let cmd = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        if owner_of(&cmd).is_some_and(|clipper| !alive(clipper)) {
            clog!("ending gpu-screen-recorder {pid}, left by an earlier Clipper");
            signal(pid, "-INT");
        }
    }
}

/// The Clipper that started this gsr, from the name of its socket.
fn owner_of(cmdline: &[u8]) -> Option<u32> {
    let mut args = cmdline.split(|b| *b == 0).map(String::from_utf8_lossy);
    if !args.next()?.ends_with(EXE) {
        return None;
    }
    args.find_map(|a| a.rsplit_once("/clipper-gsr-")?.1.split('-').next()?.parse().ok())
}

fn signal(pid: u32, sig: &str) {
    let _ = std::process::Command::new("kill").args([sig, &pid.to_string()]).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Discord plays only the track marked "default" (owner, 2026-12-23: voices gone after sending).
    #[tokio::test]
    async fn the_mix_is_what_other_players_play() {
        let Some(tools) = crate::tools::installed(Path::new("/")) else { return }; // CI has ffmpeg
        let dir = std::env::temp_dir().join(format!("clipper-default-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marks = |f: PathBuf| async move {
            let o = crate::tools::command(Path::new("ffprobe")).args(["-v", "error", "-select_streams", "a", "-show_entries", "stream_disposition=default", "-of", "csv=p=0"])
                .arg(&f).output().await.unwrap();
            String::from_utf8_lossy(&o.stdout).split_whitespace().map(|l| l.trim_end_matches(',').to_string()).collect::<String>()
        };
        // As gsr records it: a track per source, the first one marked.
        let raw = dir.join("raw.mp4");
        let mut c = crate::tools::command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=s=320x240:d=3:r=10", "-f", "lavfi", "-i", "sine=d=3", "-map", "0", "-map", "1", "-map", "1", "-map", "1",
            "-c:v", "mpeg4", "-g", "10"]).arg(&raw);
        crate::editor::run(c).await.unwrap();
        let clip = Gsr::new().finish(raw, ["Game", "Discord", "Mic"].map(String::from).to_vec()).await;
        assert_eq!(marks(clip.clone()).await, "1000");
        // A clip of 0.9.0 has the mark on Game: editing it puts it right, trimmed or cut.
        let old = dir.join("old.mp4");
        let mut c = crate::tools::command(&tools.ffmpeg);
        c.args(["-v", "error", "-y", "-i"]).arg(&clip).args(["-map", "0", "-c", "copy", "-disposition:a", "0", "-disposition:a:1", "default"]).arg(&old);
        crate::editor::run(c).await.unwrap();
        assert_eq!(marks(old.clone()).await, "0100");
        let info = crate::editor::probe(&tools, &old).await.unwrap();
        for keep in [vec![], vec![(0.5, 1.0), (1.5, 2.5)]] {
            let req = crate::editor::ExportRequest { path: info.path.clone(), start: 0.5, end: 2.5, volumes: vec![], target_mb: None, keep, fade: 0.0, ..Default::default() };
            let out = crate::editor::export(&tools, &dir, &info, &req, |_| {}).await.unwrap();
            assert_eq!(marks(out).await, "1000");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_source_with_its_own_track_is_not_in_the_game_too() {
        let mut a = AudioSettings::default();
        let s = sources(&a);
        assert_eq!(s.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Game", "Discord", "Mic"]);
        assert!(s[0].1.contains("app-inverse:vesktop") && s[1].1.contains("app:vesktop"));
        assert_eq!(s[2].1, "default_input");
        a.discord_enabled = false;
        a.mic_device = "alsa_input.usb".into();
        let s = sources(&a);
        assert!(!s[0].1.contains("vesktop"));
        assert_eq!(s[1].1, "device:alsa_input.usb");
    }

    #[test]
    fn programs_are_known_by_all_their_names() {
        let mut a = vec![("Game".to_string(), "app-inverse:chrome|app-inverse:Tonal".to_string()), ("Chrome".to_string(), "app:chrome".to_string()), ("Mic".to_string(), "device:x".to_string())];
        also_known(&mut a, &[("chrome".into(), vec!["chrome".into(), "Google Chrome".into(), "google chrome".into()])]);
        assert_eq!(a[0].1, "app-inverse:chrome|app-inverse:Tonal|app-inverse:Google Chrome");
        assert_eq!((a[1].1.as_str(), a[2].1.as_str()), ("app:chrome|app:Google Chrome", "device:x"));
    }

    #[test]
    fn a_returned_microphone_is_used() {
        let with = |mic: Option<&str>| Setup { monitor: "DP-1".into(), buffer_secs: 30, fps: 60, kbps: 1, cpu: false, dir: "/x".into(),
            audio: mic.map(|m| ("Mic".to_string(), m.to_string())).into_iter().collect() };
        assert!(mic_changed(&with(None), Some("device:a"), |_| true), "plugged back in");
        assert!(mic_changed(&with(Some("device:b")), Some("device:a"), |_| true), "another default");
        assert!(!mic_changed(&with(Some("device:a")), Some("device:a"), |_| true));
        assert!(!mic_changed(&with(None), Some("device:a"), |_| false), "still unplugged");
        assert!(!mic_changed(&with(Some("device:a")), None, |_| true));
    }

    #[test]
    fn a_microphone_on_the_second_input() {
        let s = |l: &str, r: &str| format!("[x] Channel: 1\n[x] RMS level dB: {l}\n[x] Channel: 2\n[x] RMS level dB: {r}\n");
        assert!(right_louder(&s("-inf", "-30.1")) && right_louder(&s("-70.0", "-30.1")));
        assert!(!right_louder(&s("-30.0", "-30.0")) && !right_louder(&s("-30.0", "-inf")) && !right_louder(&s("-inf", "-inf")) && !right_louder("[x] RMS level dB: -20"));
    }

    #[test]
    fn music_is_not_game_sound() {
        let has = |s: &[(String, String)], n: &str| s[0].1.split('|').any(|x| x == format!("app-inverse:{n}"));
        let mut a = AudioSettings::default();
        a.music_apps.push("my player".into());
        let mut s = sources(&a);
        assert!(["Tonal", "Spotify", "clipper", "pw-play", "Firefox", "my player"].iter().all(|n| has(&s, n)));
        // A browser that is clipped itself is heard, the music next to it isn't.
        keep_sound_of(&mut s, &["firefox".into()]);
        assert!(!has(&s, "Firefox") && has(&s, "Tonal"));
        a.game_mode = GameAudioMode::ExceptMusic;
        let s = sources(&a);
        assert!(has(&s, "Tonal") && !has(&s, "Firefox"));
    }

    #[test]
    fn the_mix_has_every_source_and_the_mic_filters() {
        let mut a = AudioSettings { mic_boost_db: 6.0, game_volume: 0.5, ..Default::default() };
        let names = ["Game", "Discord", "Mic"].map(String::from);
        let f = mix_filter(&names, &a, Some(Path::new("/m.rnnn")), false).unwrap();
        assert!(f.contains("[0:a:0]volume=0.5[m0]") && f.contains("asetnsamples=n=480:p=1,arnndn=m='/m.rnnn'") && f.contains("volume=6.0dB"));
        assert!(f.find("agate=").unwrap() < f.find("volume=6.0dB").unwrap(), "the gate measures the voice before the boost");
        assert!(f.contains("[m0][m1][m2]amix=inputs=3"));
        a.mic_noise_suppression = false;
        assert!(!mix_filter(&names, &a, Some(Path::new("/m.rnnn")), false).unwrap().contains("arnndn"));
        assert_eq!(mix_filter(&[], &a, None, false), None);
    }

    /// Clips of any length end as quietly as they were (the noise filter made a full-scale pop of
    /// a last block under 480 samples).
    #[tokio::test]
    async fn no_pop_at_the_end() {
        let model = concat!(env!("CARGO_MANIFEST_DIR"), "/src/rnnoise-bd.rnnn");
        let a = AudioSettings { mic_boost_db: 10.0, ..Default::default() };
        let filter = mix_filter(&["Mic".into()], &a, Some(Path::new(model)), false).unwrap();
        for n in [48_000, 48_100, 48_300, 95_900] {
            let mut c = crate::tools::command(Path::new("ffmpeg"));
            c.args(["-v", "error", "-f", "lavfi", "-i", &format!("anoisesrc=r=48000:a=0.0005:seed=1:d=3,atrim=end_sample={n},aformat=channel_layouts=stereo")])
                .args(["-filter_complex", &format!("{filter};[mic]anullsink"), "-map", "[mix]", "-ac", "1", "-f", "f32le", "-"]);
            let out = crate::editor::run(c).await.unwrap().stdout;
            let v: Vec<f32> = out.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            assert!(v.len() >= n && v.iter().all(|x| x.abs() < 0.05), "{n}: {:?}", v.iter().copied().fold(0.0, f32::max));
        }
    }

    #[test]
    fn finds_its_own_recorders_only() {
        assert_eq!(owner_of(b"/usr/bin/gpu-screen-recorder\0-ipc\0/run/user/1000/clipper-gsr-4242-1.sock\0"), Some(4242));
        assert_eq!(owner_of(b"gpu-screen-recorder\0-w\0DP-1\0"), None);
        assert_eq!(owner_of(b"grep\0/clipper-gsr-4242-1.sock\0"), None);
    }

    #[test]
    fn answers() {
        assert_eq!(reply("{\"id\":1,\"result\":\"ok\",\"data\":\"/x.mp4\"}\n").unwrap(), "/x.mp4");
        assert_eq!(reply("{\"id\":5,\"result\":\"error\",\"data\":\"no recording is running\"}").unwrap_err().to_string(), "no recording is running");
        assert!(reply("").is_err());
    }
}
