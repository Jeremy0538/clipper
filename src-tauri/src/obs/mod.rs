//! Owns the hidden OBS process: writes its config, starts it, connects, builds the
//! scene, and restarts it if it dies.
#![cfg_attr(not(windows), allow(dead_code, unused_imports))] // Linux records with gsr.rs (obs/linux.rs)

pub mod config;
pub mod download;
pub mod setup;
pub mod vcruntime;
pub mod ws;
#[cfg(not(windows))]
pub mod linux;

use anyhow::{bail, Result};
use config::{ObsPaths, Settings, COLLECTION, PROFILE, WS_PORT};
use std::{
    path::PathBuf,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::process::Command;
use ws::ObsClient;
#[cfg(windows)]
use crate::session_end;

pub struct ObsManager {
    pub client: ObsClient,
    pub paths: ObsPaths,
    pub data_dir: PathBuf,
    /// OBS saves replays here; the app moves them into the clips folder.
    incoming: Mutex<PathBuf>,
    /// Read again on every OBS (re)start; the buffer length can change at runtime.
    pub settings: Mutex<Settings>,
    password: String,
    pid: Mutex<Option<u32>>,
    quitting: AtomicBool,
    /// Set by `restart()`: the next OBS exit is expected.
    restarting: AtomicBool,
    /// Switched to x264 this session; the mark is written once a buffer starts on it.
    cpu_mark_pending: AtomicBool,
    /// The Visual C++ runtime install was tried this session (one admin prompt at most).
    vc_install_tried: AtomicBool,
    /// Wakes the supervisor from its wait after a failure ("Restart recorder").
    retry: tokio::sync::Notify,
    /// The supervisor is in that wait (a wake-up at another moment would be kept and
    /// cut a later, needed wait short).
    backing_off: AtomicBool,
    /// Editor mode: no recorder at all.
    paused: AtomicBool,
    /// Linux: the recorder itself, and what it should record.
    #[cfg(not(windows))]
    pub gsr: Arc<crate::gsr::Gsr>,
    #[cfg(not(windows))]
    target: Mutex<linux::Target>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Incoming {
    There,
    Recreated,
    /// Missing and can't be made (drive unplugged): not the encoder's fault.
    Unavailable,
}

/// File in the data folder: "<GPU vendor> <Clipper version>" once the GPU
/// encoder failed (see ObsManager::new).
const CPU_MARK: &str = "cpu-encoder";
fn cpu_mark() -> String {
    format!("{} {}", crate::gpu::detect().label(), env!("CARGO_PKG_VERSION"))
}

/// File in the data folder: "<GPU label> yes|no|failed", whether OBS lists an
/// AV1 encoder for this card (HDR clips need one), read from OBS's own log.
/// "failed <version>": listed, but it didn't start with this Clipper version; a
/// new version tries again (a driver or Clipper may be fixed), like the CPU mark.
const AV1_FILE: &str = "av1-support";

/// Whether OBS's start-up log lists `encoder` under "Available Encoders"
/// (`<time>: \t- obs_nvenc_av1_tex (NVIDIA NVENC AV1)`). None: no such list.
pub fn av1_in_log(log: &str, encoder: &str) -> Option<bool> {
    let block = &log[log.find("Available Encoders:")?..];
    let block = &block[..block.find("Audio Encoders:").unwrap_or(block.len())];
    Some(block.lines().any(|l| l.split("- ").nth(1).and_then(|r| r.split_whitespace().next()) == Some(encoder)))
}

/// The name Clipper's OBS runs under (Windows): a copy of `obs64.exe` next to it,
/// so it can't be mistaken for a normal OBS. Tools that act on "obs64.exe" (a
/// Stream Deck mute button) leave it alone, Windows remembers its volume apart
/// from OBS's, and Task Manager's Details show it as Clipper's. Only the file
/// name differs: the exe itself is untouched, so OBS's signature stays valid
/// (anti-cheat and antivirus trust it as before). The volume mixer gets the
/// name "Clipper" from `mixer.rs`.
pub const RECORDER: &str = "clipper-recorder.exe";

/// The exe to start: the recorder copy, made or refreshed (after an OBS update)
/// from `obs64.exe`; `obs64.exe` itself when the copy can't be made.
fn recorder_exe(obs: &std::path::Path) -> PathBuf {
    if !cfg!(windows) {
        return obs.to_path_buf();
    }
    refresh_copy(obs, &obs.with_file_name(RECORDER))
}

fn refresh_copy(obs: &std::path::Path, copy: &std::path::Path) -> PathBuf {
    let same = |a: &std::path::Path, b: &std::path::Path| -> Option<bool> {
        let (a, b) = (std::fs::metadata(a).ok()?, std::fs::metadata(b).ok()?);
        Some(a.len() == b.len() && a.modified().ok()? == b.modified().ok()?)
    };
    if same(obs, copy) == Some(true) {
        return copy.to_path_buf();
    }
    match std::fs::copy(obs, copy) {
        Ok(_) => {
            // Same modified time as OBS's (CopyFile keeps it; set it anyway), so the next start sees it as the same.
            if let Ok(t) = std::fs::metadata(obs).and_then(|m| m.modified()) {
                let _ = std::fs::File::options().write(true).open(copy).and_then(|f| f.set_modified(t));
            }
            crate::clog!("recorder: copied OBS to {RECORDER}");
            copy.to_path_buf()
        }
        Err(e) => {
            crate::clog!("ERROR recorder copy failed ({e}); starting obs64.exe");
            obs.to_path_buf()
        }
    }
}

impl ObsManager {
    /// Process id of the running OBS (None while it is not running).
    pub fn pid(&self) -> Option<u32> {
        *self.pid.lock().unwrap()
    }

    pub fn new(data_dir: PathBuf, mut settings: Settings) -> Result<Arc<Self>> {
        let incoming = data_dir.join("incoming");
        std::fs::create_dir_all(&incoming)?;
        // The GPU encoder failed before on this PC with this Clipper version:
        // start on the CPU right away instead of failing the first game again.
        // A new version tries the GPU again (driver or Clipper may be fixed).
        if std::fs::read_to_string(data_dir.join(CPU_MARK)).is_ok_and(|m| m.trim() == cpu_mark()) {
            crate::clog!("GPU encoder failed before ({}): starting on the CPU", cpu_mark());
            settings.force_cpu = true;
        }
        Ok(Arc::new(Self {
            client: ObsClient::new(),
            paths: ObsPaths::resolve(&data_dir),
            password: config::ws_password(&data_dir)?,
            data_dir,
            incoming: Mutex::new(incoming),
            settings: Mutex::new(settings),
            pid: Mutex::new(None),
            quitting: AtomicBool::new(false),
            restarting: AtomicBool::new(false),
            cpu_mark_pending: AtomicBool::new(false),
            vc_install_tried: AtomicBool::new(false),
            retry: tokio::sync::Notify::new(),
            backing_off: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            #[cfg(not(windows))]
            gsr: crate::gsr::Gsr::new(),
            #[cfg(not(windows))]
            target: Mutex::new(linux::Target::Screen("primary".into())),
        }))
    }

    /// Editor mode: the recorder stops and stays off; `false` starts it again. (On Linux it
    /// uses nothing while no buffer runs.)
    pub fn set_paused(&self, on: bool) {
        self.paused.store(on, Ordering::SeqCst);
        if on && cfg!(windows) {
            self.restart();
        }
    }

    #[cfg(windows)]
    /// Supervisor loop; `report` receives short state strings for the UI.
    pub async fn run(self: Arc<Self>, report: impl Fn(String) + Send + Sync + 'static) {
        let mut failures = 0u32;
        while !self.quitting.load(Ordering::SeqCst) {
            if self.paused.load(Ordering::SeqCst) {
                report("stopped".into());
                while self.paused.load(Ordering::SeqCst) && !self.quitting.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
                failures = 0;
                continue;
            }
            if session_end::ending() {
                self.wait_for_session(Duration::ZERO).await;
                continue;
            }
            let started = Instant::now();
            match self.run_once(&report).await {
                Ok(()) => report("restarting".into()),
                Err(e) => {
                    // A restart() during start-up ended here: the flag must not make a
                    // later real crash look like an intended restart.
                    self.restarting.store(false, Ordering::SeqCst);
                    if session_end::ending() || e.is::<session_end::Closed>() {
                        crate::clog!("{e:#}: Windows is shutting down or signing out, not starting it again");
                        report("stopped".into());
                        // Its exit code can be ahead of Windows' other signs.
                        self.wait_for_session(Duration::from_secs(10)).await;
                        failures = 0;
                        continue;
                    }
                    report(format!("error: {e:#}"))
                }
            }
            if self.quitting.load(Ordering::SeqCst) {
                break;
            }
            // Back off if OBS keeps dying right away.
            failures = if started.elapsed() > Duration::from_secs(60) { 0 } else { failures + 1 };
            // "Restart recorder" in the page cuts the wait short.
            let woken = self.retry.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();   // registered before the flag: a click right now isn't lost
            self.backing_off.store(true, Ordering::SeqCst);
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs((3 * failures as u64).clamp(3, 60))) => {}
                _ = woken => failures = 0,
            }
            self.backing_off.store(false, Ordering::SeqCst);
        }
    }

    /// Wait while the Windows session ends, and at least `at_least`. Clipper is normally
    /// closed in here; it returns when the shutdown was cancelled.
    #[cfg(windows)]
    async fn wait_for_session(&self, at_least: Duration) {
        let t0 = Instant::now();
        while !self.quitting.load(Ordering::SeqCst) && (session_end::ending() || session_end::secure_screen() || t0.elapsed() < at_least) {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }

    /// OBS exits with its own dialog when the Visual C++ runtime is too old
    /// (see vcruntime.rs). Install it (once per session, one admin prompt); if that
    /// fails, say so once and wait until it is there instead of starting OBS again
    /// and again (every start added a dialog on the user's screen).
    #[cfg(windows)]
    async fn ensure_vcruntime(&self, report: &impl Fn(String)) {
        loop {
        let have = vcruntime::installed();
        if !vcruntime::too_old(have) {
            return;
        }
        crate::clog!("Visual C++ runtime {} is too old for OBS (needs 14.{} or newer)", vcruntime::show(have), vcruntime::MIN_MINOR);
        let mut why = None;
        if !self.vc_install_tried.swap(true, Ordering::SeqCst) {
            report("installing the Visual C++ runtime".into());
            let result = vcruntime::install(&self.data_dir).await;
            crate::clog!("Visual C++ runtime install: {result:?}");
            why = match result {
                Ok(vcruntime::Outcome::Installed) => None,
                Ok(vcruntime::Outcome::NeedsRestart) => Some(crate::i18n::t("Restart Windows to finish installing it.")),
                Ok(vcruntime::Outcome::Failed(r)) => Some(crate::i18n::tf("Clipper could not install it: {error}.", &[("error", &r)])),
                Err(e) => Some(crate::i18n::tf("Clipper could not install it: {error}.", &[("error", &format!("{e:#}"))])),
            };
            let now = vcruntime::installed();
            if !vcruntime::too_old(now) {
                crate::clog!("Visual C++ runtime is now {}", vcruntime::show(now));
                return;
            }
        }
        report(format!("error: {}", crate::i18n::tf(
            "OBS needs a newer Microsoft Visual C++ Runtime (this PC has {version}). {why}Install it from {url} and Clipper goes on by itself.",
            &[("version", &vcruntime::show(have)), ("why", &why.map(|w| w + " ").unwrap_or_default()), ("url", &vcruntime::URL)],
        )));
        while vcruntime::too_old(vcruntime::installed()) {
            if self.quitting.load(Ordering::SeqCst) {
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(10)) => {}
                _ = self.retry.notified() => break, // "Restart recorder": try the install again
            }
        }
        }
    }

    #[cfg(windows)]
    async fn run_once(&self, report: &impl Fn(String)) -> Result<()> {
        // Before an install too: a leftover OBS running from <data>/obs keeps its
        // files locked, and the install could never replace them.
        self.kill_orphans().await;
        #[cfg(windows)]
        {
            let root = self.data_dir.join("obs");
            if !download::installed(&root) {
                report("downloading OBS 0%".into());
                download::install(&root, |p| report(format!("downloading OBS {p}%"))).await?;
            }
        }
        #[cfg(windows)]
        self.ensure_vcruntime(report).await;
        if self.quitting.load(Ordering::SeqCst) || session_end::ending() {
            return Ok(());
        }
        let settings = self.settings.lock().unwrap().clone();
        let incoming = self.incoming.lock().unwrap().clone();
        std::fs::create_dir_all(&incoming)?;
        config::write_all(&self.paths, &settings, &incoming, &self.password)?;
        #[cfg(not(windows))]
        setup::ensure_dev_media(&self.data_dir)?;

        let mut cmd = Command::new(recorder_exe(&self.paths.exe));
        cmd.current_dir(&self.paths.cwd)
            .args(&self.paths.extra_args)
            .args([
                "--minimize-to-tray",
                "--multi",
                "--disable-shutdown-check",
                "--disable-updater",
                "--disable-missing-files-check",
                "--profile",
                PROFILE,
                "--collection",
                COLLECTION,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(false);
        if let Some(x) = &self.paths.xdg_config_home {
            cmd.env("XDG_CONFIG_HOME", x);
        }
        report("starting".into());
        let mut child = cmd.spawn()?;
        // Cleared on every way out of here (errors too): a stale PID could be
        // reused by Windows, and restart()/shutdown() would kill that program.
        let _pid = PidGuard::set(&self.pid, child.id());
        // Tells the tray-icon task this OBS is gone (its PID may be reused).
        let alive = Arc::new(AtomicBool::new(true));
        let _alive = AliveGuard(alive.clone());
        #[cfg(windows)]
        if let Some(pid) = child.id() {
            tie_to_clipper(pid);
        }

        let t0 = Instant::now();
        loop {
            if self.client.connect(WS_PORT, &self.password).await.is_ok() {
                break;
            }
            if let Some(st) = child.try_wait()? {
                // restart() (a quality change) during start-up: intended, no error.
                if self.restarting.swap(false, Ordering::SeqCst) {
                    return Ok(());
                }
                return Err(exited("OBS exited while starting", st));
            }
            if t0.elapsed() > Duration::from_secs(45) {
                let _ = child.start_kill();
                bail!("could not connect to OBS");
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        // The websocket opens before OBS has finished loading ("not ready",
        // code 207): keep trying. If it never works, restart OBS rather than
        // leaving a half-set-up one running.
        let specs = setup::specs(&self.data_dir, &settings.audio);
        let t0 = Instant::now();
        loop {
            let r = async {
                setup::ensure_scene(&self.client, &specs, settings.width, settings.height).await?;
                // Always come up in game mode (OBS may remember the Screen scene):
                // part of the retried setup, never "ready" while still on Screen.
                self.client.call("SetCurrentProgramScene", serde_json::json!({ "sceneName": config::SCENE })).await?;
                anyhow::Ok(())
            }
            .await;
            match r {
                Ok(()) => {
                    let _ = setup::set_track_names(&self.client, &settings.audio).await;
                    self.check_av1();
                    break;
                }
                Err(e) if t0.elapsed() < Duration::from_secs(60) => {
                    crate::clog!("scene setup not done yet: {e:#}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if let Some(st) = child.try_wait()? {
                        if self.restarting.swap(false, Ordering::SeqCst) {
                            return Ok(());
                        }
                        return Err(exited("OBS exited while starting", st));
                    }
                    // The socket may have belonged to an OBS that was still shutting down.
                    if !self.client.is_connected().await {
                        let _ = self.client.connect(WS_PORT, &self.password).await;
                    }
                }
                Err(e) => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    bail!("scene setup failed: {e:#}");
                }
            }
        }
        report("ready".into());

        // OBS needs its tray icon to start hidden, but Clipper is the only app the
        // user should see: remove OBS's icon (again after an Explorer restart).
        #[cfg(windows)]
        if let Some(pid) = child.id() {
            let alive = alive.clone();
            tokio::spawn(async move {
                let mut logged = false;
                while alive.load(Ordering::SeqCst) {
                    let n = tokio::task::spawn_blocking(move || hide_tray_icon(pid)).await.unwrap_or(-1);
                    if n < 0 {
                        break; // OBS is gone
                    }
                    if n > 0 && !logged {
                        crate::clog!("hid the OBS tray icon");
                        logged = true;
                    }
                    tokio::time::sleep(Duration::from_secs(if logged { 15 } else { 1 })).await;
                }
            });
        }

        // The socket can drop while OBS keeps running (an OBS-side hiccup):
        // reconnect, and tell the app to read the outputs' state again. When
        // that keeps failing, restart OBS (a running buffer or recording can't
        // be reached any more anyway).
        let status = tokio::select! {
            st = child.wait() => st?,
            () = self.keep_connected(&report) => {
                crate::clog!("OBS websocket stays down: restarting OBS");
                self.restarting.store(true, Ordering::SeqCst);
                let _ = child.start_kill();
                child.wait().await?
            }
        };
        drop(_pid);
        if self.restarting.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        if !self.quitting.load(Ordering::SeqCst) {
            return Err(exited("OBS exited", status));
        }
        Ok(())
    }

    #[cfg(windows)]
    /// Returns only when the websocket dropped and 5 reconnects failed.
    async fn keep_connected(&self, report: &impl Fn(String)) {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.client.is_connected().await || self.restarting.load(Ordering::SeqCst) || self.quitting.load(Ordering::SeqCst) {
                continue;
            }
            crate::clog!("OBS websocket dropped while OBS runs: reconnecting");
            let mut back = false;
            for _ in 0..5 {
                if self.client.connect(WS_PORT, &self.password).await.is_ok() {
                    back = true;
                    break;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            if !back {
                return;
            }
            crate::clog!("OBS websocket reconnected");
            report("reconnected".into());
        }
    }

    #[cfg(windows)]
    /// Re-apply the audio part of the scene (after a settings change).
    pub async fn apply_audio(&self) -> Result<()> {
        let s = self.settings.lock().unwrap().clone();
        let specs = setup::specs(&self.data_dir, &s.audio);
        setup::ensure_scene(&self.client, &specs, s.width, s.height).await?;
        // New or recreated audio inputs are only in the game scene: put them in
        // the Screen scene too, or screen clips miss them.
        if let Err(e) = crate::screen::mirror_audio(&self.client).await {
            crate::clog!("ERROR screen scene audio: {e:#}");
        }
        setup::set_track_names(&self.client, &s.audio).await
    }

    #[cfg(windows)]
    /// An OBS left over from an earlier Clipper (crash, killed in Task Manager)
    /// would fight the new one for the websocket port and the game-capture hook
    /// (black clips). Only OBS processes started from Clipper's own copy are hit.
    async fn kill_orphans(&self) {
        if !cfg!(windows) {
            return;
        }
        // Both names: OBS ran as obs64.exe before 0.8.3, and still does when the copy failed.
        let exes = [self.paths.exe.clone(), self.paths.exe.with_file_name(RECORDER)]
            .map(|e| e.to_string_lossy().to_lowercase());
        let killed = tokio::task::spawn_blocking(move || {
            let mut sys = sysinfo::System::new();
            sys.refresh_processes_specifics(
                sysinfo::ProcessesToUpdate::All,
                true,
                sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::OnlyIfNotSet),
            );
            let mut n = 0;
            // Not sysinfo's kill(): that starts taskkill.exe.
            for p in sys.processes().values() {
                if p.exe().is_some_and(|e| exes.contains(&e.to_string_lossy().to_lowercase())) && terminate(p.pid().as_u32()) {
                    n += 1;
                }
            }
            n
        })
        .await
        .unwrap_or(0);
        if killed > 0 {
            crate::clog!("closed {killed} leftover OBS process(es)");
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// Whether this graphics card records AV1 (HDR clips): None until OBS has
    /// started once on it.
    pub fn av1_support(&self) -> Option<bool> {
        let v = std::fs::read_to_string(self.data_dir.join(AV1_FILE)).ok()?;
        if v.trim() == self.av1_failed_line() {
            return Some(false);
        }
        let (gpu, answer) = v.trim().rsplit_once(' ')?;
        (gpu == crate::gpu::detect().label()).then_some(answer == "yes")
    }

    fn av1_failed_line(&self) -> String {
        format!("{} failed {}", crate::gpu::detect().label(), env!("CARGO_PKG_VERSION"))
    }

    fn av1_failed(&self) -> bool {
        std::fs::read_to_string(self.data_dir.join(AV1_FILE)).is_ok_and(|v| v.trim() == self.av1_failed_line())
    }

    fn set_av1_support(&self, answer: &str) {
        let _ = std::fs::write(self.data_dir.join(AV1_FILE), format!("{} {answer}", crate::gpu::detect().label()));
    }

    #[cfg(windows)]
    /// OBS is up: read from its log whether it has an AV1 encoder for this card.
    /// HDR on without one (another card now) turns HDR off and restarts OBS.
    fn check_av1(&self) {
        let Some(encoder) = crate::gpu::detect().obs_av1_encoder() else {
            self.set_av1_support("no");
            return;
        };
        // Listed but failed to start before: the log can't overrule that.
        if self.av1_failed() {
            return;
        }
        let newest = std::fs::read_dir(self.paths.config.join("logs")).ok().and_then(|d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
                .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        });
        let Some(found) = newest.and_then(|e| std::fs::read_to_string(e.path()).ok()).and_then(|t| av1_in_log(&t, encoder)) else { return };
        if self.av1_support() != Some(found) {
            crate::clog!("AV1 for HDR clips: {}", if found { "available" } else { "this graphics card has no AV1 encoder" });
            self.set_av1_support(if found { "yes" } else { "no" });
        }
        // The recorder follows the user's choice as far as the card allows (their
        // choice itself is kept: the switch shows it off while AV1 isn't there).
        let change = {
            let mut s = self.settings.lock().unwrap();
            let want = s.hdr_wanted && found && !s.force_cpu;
            (s.hdr != want).then(|| { s.hdr = want; want })
        };
        if let Some(on) = change {
            crate::clog!("{}", if on { "AV1 confirmed: HDR clips on" } else { "HDR clips on without an AV1 encoder: recording normally" });
            self.restart();
        }
    }

    /// The AV1 encoder didn't start (HDR clips): record normally (H.264) from now
    /// on and remember that this card can't. False when HDR wasn't in use.
    pub fn fall_back_to_sdr(&self) -> bool {
        {
            let mut s = self.settings.lock().unwrap();
            if config::hdr_encoder(&s).is_none() {
                return false;
            }
            s.hdr = false;
        }
        crate::clog!("AV1 encoder failed: HDR clips off, recording H.264");
        self.set_av1_support(&format!("failed {}", env!("CARGO_PKG_VERSION")));
        self.restart();
        true
    }

    /// The GPU encoder could not start: switch to x264 once and restart OBS.
    /// Returns false if that already happened.
    pub fn fall_back_to_cpu(&self) -> bool {
        {
            let mut s = self.settings.lock().unwrap();
            if s.force_cpu {
                return false;
            }
            s.force_cpu = true;
        }
        crate::clog!("GPU encoder failed: switching to CPU encoding (x264)");
        // The mark (CPU at every start of this version) only once x264 works where
        // the GPU didn't: a start that fails for another reason must not stick.
        self.cpu_mark_pending.store(true, Ordering::SeqCst);
        self.restart();
        true
    }

    /// A buffer started: if that is on x264 after the GPU failed, remember it.
    pub fn buffer_started(&self) {
        if self.cpu_mark_pending.swap(false, Ordering::SeqCst) {
            crate::clog!("buffer runs on the CPU encoder: GPU encoder stays off for this version");
            let _ = std::fs::write(self.data_dir.join(CPU_MARK), cpu_mark());
        }
    }

    /// OBS refuses to start the buffer when its folder is gone (deleted in
    /// Explorer while Clipper runs, or a drive that is unplugged). Recreates it
    /// if it can, so the caller retries before blaming the GPU encoder.
    pub fn ensure_incoming(&self) -> Incoming {
        let dir = self.incoming.lock().unwrap().clone();
        if dir.is_dir() {
            return Incoming::There;
        }
        match std::fs::create_dir_all(&dir) {
            Ok(()) => {
                crate::clog!("record folder was missing: recreated {}", dir.display());
                Incoming::Recreated
            }
            Err(e) => {
                crate::clog!("ERROR record folder {} is missing and can't be made: {e}", dir.display());
                Incoming::Unavailable
            }
        }
    }

    /// Read on the next OBS start; a running OBS also needs SetRecordDirectory.
    pub fn set_incoming(&self, dir: PathBuf) {
        let _ = std::fs::create_dir_all(&dir);
        *self.incoming.lock().unwrap() = dir;
    }

    #[cfg(windows)]
    /// Restart OBS so it picks up new encoder settings (only while it's idle).
    pub fn restart(&self) {
        let Some(pid) = *self.pid.lock().unwrap() else { return };
        self.restarting.store(true, Ordering::SeqCst);
        terminate(pid);
    }

    #[cfg(windows)]
    /// The user asked for a restart: OBS running (hung or not) is closed and started
    /// again; OBS waiting after a failure starts at once.
    pub fn restart_now(&self) {
        if self.pid.lock().unwrap().is_some() {
            self.restart();
        } else {
            // An admin prompt that was declined may be shown again.
            self.vc_install_tried.store(false, Ordering::SeqCst);
            // notify_waiters keeps no permit: only the wait that is running now ends.
            self.retry.notify_waiters();
        }
    }

    #[cfg(windows)]
    /// Stop OBS for good (app is quitting). Gentle first, forced after a few seconds.
    pub fn shutdown(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let Some(pid) = self.pid.lock().unwrap().take() else { return };
        ask_to_close(pid);
        for _ in 0..30 {
            if !process_alive(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        terminate(pid);
    }
}

/// OBS ended by itself; an end of the Windows session is told apart from a crash.
#[cfg(windows)]
fn exited(what: &str, status: std::process::ExitStatus) -> anyhow::Error {
    let text = format!("{what} ({status})");
    if session_end::closed_by_windows(status.code()) {
        session_end::Closed(text).into()
    } else {
        anyhow::anyhow!(text)
    }
}

/// End a process at once. No taskkill.exe: while Windows shuts down a new program can't
/// start any more and shows an error (0xc0000142).
#[cfg(windows)]
fn terminate(pid: u32) -> bool {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE},
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
        let done = TerminateProcess(h, 1);
        let _ = CloseHandle(h);
        done.is_ok()
    }
}

/// Ask a program to close by itself: WM_CLOSE to its windows, as taskkill without /F does.
#[cfg(windows)]
fn ask_to_close(pid: u32) {
    use windows::{
        core::BOOL,
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
        },
    };
    unsafe extern "system" fn each(hwnd: HWND, pid: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner == pid.0 as u32 {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        true.into()
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(pid as isize));
    }
}

/// Holds the running OBS's PID in `ObsManager::pid` and clears it when dropped.
struct PidGuard<'a>(&'a Mutex<Option<u32>>);

impl<'a> PidGuard<'a> {
    fn set(slot: &'a Mutex<Option<u32>>, pid: Option<u32>) -> Self {
        *slot.lock().unwrap() = pid;
        Self(slot)
    }
}

impl Drop for PidGuard<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap() = None;
    }
}

struct AliveGuard(Arc<AtomicBool>);

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The process still runs (an exited process can still be opened while handles
/// to it exist, so wait on it instead of only opening it).
#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, WAIT_TIMEOUT},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        let _ = CloseHandle(h);
        running
    }
}

/// Put OBS in a job object that is killed when Clipper's last handle closes:
/// if Clipper crashes or is ended in Task Manager, Windows closes OBS too.
#[cfg(windows)]
fn tie_to_clipper(pid: u32) {
    use std::sync::OnceLock;
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{CloseHandle, HANDLE},
            System::{
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                },
                Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE},
            },
        },
    };
    // One job for the app's lifetime; its handle is deliberately never closed.
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(job.0 as isize)
    });
    let Some(job) = *job else {
        crate::clog!("ERROR could not create the OBS job object");
        return;
    };
    unsafe {
        match OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
            Ok(h) => {
                if let Err(e) = AssignProcessToJobObject(HANDLE(job as *mut _), h) {
                    crate::clog!("ERROR could not tie OBS to Clipper: {e}");
                }
                let _ = CloseHandle(h);
            }
            Err(e) => crate::clog!("ERROR could not open OBS process: {e}"),
        }
    }
}

/// Remove the tray icon of OBS (Qt keeps it in a message-only window of class
/// QTrayIconMessageWindowClass, icon id 0). Returns how many were removed,
/// or -1 once the process is gone.
#[cfg(windows)]
fn hide_tray_icon(pid: u32) -> i32 {
    use windows::{
        core::w,
        Win32::{
            Foundation::HWND,
            System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            UI::{
                Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW},
                WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE},
            },
        },
    };
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => { let _ = windows::Win32::Foundation::CloseHandle(h); }
            Err(_) => return -1,
        }
        let mut n = 0;
        for parent in [Some(HWND_MESSAGE), None] {
            let mut prev: Option<HWND> = None;
            while let Ok(hwnd) = FindWindowExW(parent, prev, w!("QTrayIconMessageWindowClass"), None) {
                if hwnd.is_invalid() {
                    break;
                }
                prev = Some(hwnd);
                let mut owner = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut owner));
                if owner != pid {
                    continue;
                }
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: 0,
                    ..Default::default()
                };
                if Shell_NotifyIconW(NIM_DELETE, &nid).as_bool() {
                    n += 1;
                }
            }
        }
        n
    }
}

#[cfg(test)]
mod recorder_tests {
    #[test]
    fn av1_is_read_from_the_log() {
        let log = "16:18:36.088: Available Encoders:\n16:18:36.088:   Video Encoders:\n\
                   16:18:36.088: \t- obs_nvenc_h264_tex (NVIDIA NVENC H.264)\n16:18:36.088: \t- obs_nvenc_av1_tex (NVIDIA NVENC AV1)\n\
                   16:18:36.088:   Audio Encoders:\n16:18:36.088: \t- ffmpeg_aac (FFmpeg AAC)\n";
        assert_eq!(super::av1_in_log(log, "obs_nvenc_av1_tex"), Some(true));
        assert_eq!(super::av1_in_log(log, "av1_texture_amf"), Some(false));
        assert_eq!(super::av1_in_log(log, "ffmpeg_aac"), Some(false), "audio encoders don't count");
        assert_eq!(super::av1_in_log("no list yet", "obs_nvenc_av1_tex"), None);
    }

    #[test]
    fn copy_is_made_and_refreshed() {
        let d = crate::testutil::TempDir::new("recorder");
        let obs = d.join("obs64.exe");
        let copy = d.join(super::RECORDER);
        std::fs::write(&obs, b"v1").unwrap();
        assert_eq!(super::refresh_copy(&obs, &copy), copy);
        assert_eq!(std::fs::read(&copy).unwrap(), b"v1");
        // A new OBS version (different size): copied again.
        std::fs::write(&obs, b"v2-longer").unwrap();
        super::refresh_copy(&obs, &copy);
        assert_eq!(std::fs::read(&copy).unwrap(), b"v2-longer");
        // The copy can't be made: OBS itself.
        assert_eq!(super::refresh_copy(&d.join("missing.exe"), &d.join("x").join("y.exe")), d.join("missing.exe"));
    }
}
