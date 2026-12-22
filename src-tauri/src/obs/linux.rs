//! `ObsManager` on Linux: no OBS, but gpu-screen-recorder (`gsr.rs`). The process
//! only runs while something is buffered or recorded, so "ready" means that it is
//! installed; settings are read when it starts.

use super::ObsManager;
use crate::{gsr, hypr};
use anyhow::{bail, Context, Result};
use std::{path::{Path, PathBuf}, sync::{atomic::Ordering, Arc}, time::Duration};

/// What to record: a screen as chosen in Settings, or the one a game is on.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Screen(String),
    Game(u32),
}

/// The bitrates of the quality levels (constant: the buffer sits in memory).
fn kbps(quality: &str) -> u32 {
    match quality {
        "high" => 60_000,
        "small" => 15_000,
        _ => 30_000,
    }
}

impl ObsManager {
    pub async fn run(self: Arc<Self>, report: impl Fn(String) + Send + Sync + 'static) {
        let _ = tokio::task::spawn_blocking(gsr::end_orphans).await;
        while !self.quitting.load(Ordering::SeqCst) {
            report("starting".into());
            let found = tokio::process::Command::new(gsr::EXE).arg("--version").output().await;
            match found {
                Ok(o) if o.status.success() => {
                    crate::clog!("gpu-screen-recorder {}", String::from_utf8_lossy(&o.stdout).trim());
                    self.set_ready(true);
                    report("ready".into());
                    self.retry.notified().await;
                    // New settings, or "Restart recorder".
                    self.set_ready(false);
                    let was = self.gsr.buffer_active() || self.gsr.recording();
                    if self.gsr.recording() {
                        let _ = self.gsr.stop_record().await;
                    }
                    // `Disconnected`: the app starts the buffer again once this is ready.
                    self.gsr.close().await;
                    if was {
                        report("restarting".into());
                    }
                }
                _ => {
                    report("error: Clipper needs gpu-screen-recorder to record. Install it and Clipper goes on by itself.".into());
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(10)) => {}
                        _ = self.retry.notified() => {}
                    }
                }
            }
        }
    }

    fn set_ready(&self, on: bool) {
        self.backing_off.store(!on, Ordering::SeqCst);
    }

    pub fn is_ready(&self) -> bool {
        !self.backing_off.load(Ordering::SeqCst)
    }

    pub fn restart(&self) {
        self.retry.notify_one();
    }

    pub fn restart_now(&self) {
        self.restart();
    }

    /// Quitting: end the process now (the buffer is dropped, a recording never runs then).
    pub fn shutdown(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        tauri::async_runtime::block_on(self.gsr.quit());
    }

    /// Volumes and microphone filters are read when a clip is saved, so only a
    /// different set of sources needs a new process (`sources_differ`).
    pub async fn apply_audio(&self) -> Result<()> {
        Ok(())
    }

    pub fn set_target(&self, t: Target) {
        *self.target.lock().unwrap() = t;
    }

    pub fn on_screen(&self) -> bool {
        matches!(*self.target.lock().unwrap(), Target::Screen(_))
    }

    fn monitor(&self) -> Result<String> {
        let screens = hypr::screens();
        let target = self.target.lock().unwrap().clone();
        match &target {
            Target::Game(pid) => hypr::screen_of(&[*pid]).or_else(|| hypr::pick(&screens, "primary")),
            Target::Screen(choice) => hypr::pick(&screens, choice),
        }
        .with_context(|| if screens.is_empty() { "No monitors found" } else { "The screen chosen in Settings is not connected; choose another one" })
    }

    pub fn gsr_setup(&self) -> Result<gsr::Setup> {
        let monitor = self.monitor()?;
        let dir = self.incoming.lock().unwrap().clone();
        let s = self.settings.lock().unwrap().clone();
        let mut audio = gsr::sources(&s.audio);
        let target = self.target.lock().unwrap().clone();
        if let Target::Game(pid) = target {
            gsr::keep_sound_of(&mut audio, &crate::games::sound_names(pid));
        }
        // Programs play under other names than their process ("chrome" is "Google Chrome").
        let apps: Vec<&str> = s.audio.apps.iter().map(|a| a.exe.as_str()).chain(s.audio.music_apps.iter().map(|m| m.trim_end_matches(".exe"))).collect();
        gsr::also_known(&mut audio, &crate::games::sound_names_of(&apps));
        if let Some(mic) = audio.iter_mut().find(|(_, src)| src == "default_input") {
            mic.1 = own_name(&mic.1);
        }
        // gsr doesn't start with a device that is unplugged: clip without it (watch_mic warns).
        audio.retain(|(name, src)| {
            let there = src.strip_prefix("device:").is_none_or(crate::mixer::input_present);
            if !there {
                crate::log::once(&format!("no device {name}"), &format!("{name}: {src} is not there, recording without it"));
            }
            there
        });
        Ok(gsr::Setup { monitor, buffer_secs: s.buffer_secs, fps: s.fps, kbps: kbps(&s.quality), cpu: s.force_cpu, dir, audio })
    }

    /// What the running buffer has wrong by now, if anything.
    pub fn changed_since(&self, have: &gsr::Setup) -> Option<&'static str> {
        if have.dir != *self.incoming.lock().unwrap() {
            return Some("clips folder");
        }
        // Only a game's window is followed, and only while it has one.
        let target = self.target.lock().unwrap().clone();
        if let Target::Game(pid) = target {
            if hypr::screen_of(&[pid]).is_some_and(|m| m != have.monitor) {
                return Some("game's screen");
            }
        }
        let audio = self.settings.lock().unwrap().audio.clone();
        let want = gsr::sources(&audio).into_iter().find(|(n, _)| n == "Mic").map(|(_, src)| own_name(&src));
        gsr::mic_changed(have, want.as_deref(), crate::mixer::input_present).then_some("microphone")
    }

    /// The noise suppression model for ffmpeg, written to the data folder when needed.
    /// "beguiling-drafter" of github.com/GregorR/rnnoise-models (not under copyright, says its author).
    pub fn noise_model(&self) -> Option<PathBuf> {
        const MODEL: &[u8] = include_bytes!("../rnnoise-bd.rnnn");
        let p = self.data_dir.join("rnnoise.rnnn");
        if std::fs::metadata(&p).is_ok_and(|m| m.len() == MODEL.len() as u64) || std::fs::write(&p, MODEL).is_ok() { Some(p) } else { None }
    }

    pub async fn gsr_screenshot(&self, file: &Path) -> Result<()> {
        let monitor = self.monitor()?;
        let out = tokio::process::Command::new(gsr::EXE).args(["-w", &monitor, "-cursor", "no", "-o"]).arg(file).output().await?;
        if !out.status.success() || !file.is_file() {
            bail!("{}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("no picture"));
        }
        Ok(())
    }
}

/// `default_input` is silent with some pro-audio cards; the device's own name isn't.
fn own_name(src: &str) -> String {
    match default_source() {
        Some(name) if src == "default_input" => format!("device:{name}"),
        _ => src.to_string(),
    }
}

fn default_source() -> Option<String> {
    let out = std::process::Command::new("pactl").arg("get-default-source").output().ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !name.is_empty() && !name.ends_with(".monitor")).then_some(name)
}
