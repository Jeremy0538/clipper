//! "Everything except my music": OBS can't leave one app out of a device's
//! sound, so every program that has a Windows audio session gets its own
//! application-audio input ("Sound: <exe>", Mix + track 2), except music
//! players and the apps that already have a source (Discord, extra apps).

use crate::{clog, obs::config::SCENE, settings::{AudioSettings, GameAudioMode}, AppState};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const PREFIX: &str = "Sound: ";
const TICK: Duration = Duration::from_secs(3);
/// More programs than this with sound at once is unusual; keeps OBS light.
const MAX_INPUTS: usize = 16;
/// Scans a program may be missing (no session, no window for a moment)
/// before its source is removed.
const GONE_AFTER: u32 = 3;

/// Music players left out by default (exe names, case ignored).
pub fn default_music_apps() -> Vec<String> {
    ["Spotify.exe", "AppleMusic.exe", "iTunes.exe", "TIDAL.exe", "Deezer.exe", "Amazon Music.exe",
     "YouTube Music Desktop App.exe", "Microsoft.Media.Player.exe", "foobar2000.exe", "MusicBee.exe", "AIMP.exe", "winamp.exe"]
        .map(String::from)
        .to_vec()
}

/// "chrome", "Chrome.exe" and "chrome.exe" are the same program.
fn same_exe(listed: &str, exe: &str) -> bool {
    let n = |s: &str| { let s = s.trim().to_lowercase(); s.strip_suffix(".exe").map(str::to_string).unwrap_or(s) };
    n(listed) == n(exe)
}

/// Programs to give a source: (exe, OBS window string). Left out: Clipper,
/// music players, Discord and the extra apps (they have their own track).
fn wanted(found: Vec<(String, String)>, a: &AudioSettings) -> Vec<(String, String)> {
    let skip = |exe: &str| {
        let exe = exe.to_lowercase();
        // After an update the running Clipper is "clipper.exe.old" (updater.rs): its chime
        // must not be recorded either.
        exe == "discord.exe" || exe.starts_with("clipper.exe") || exe == "obs64.exe"
            || a.music_apps.iter().any(|m| same_exe(m, &exe))
            || a.apps.iter().any(|app| app.exe.to_lowercase() == exe)
    };
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|(exe, _)| !skip(exe) && seen.insert(exe.to_lowercase())).take(MAX_INPUTS).collect()
}

pub async fn run(app: AppHandle) {
    // Per "Sound:" input: scans in a row its program wasn't wanted.
    let mut missing = std::collections::HashMap::new();
    let mut check = CaptureCheck::default();
    let data_dir = app.state::<AppState>().obs.data_dir.clone();
    if mark_valid(&data_dir) {
        APP_AUDIO_SILENT.store(true, Ordering::SeqCst);
        *SILENT_EXES.lock().unwrap() = mark_exes(&data_dir);
        clog!("app sound was silent before: recording everything you hear (output device)");
    }
    let mut session = u64::MAX;
    loop {
        tokio::time::sleep(TICK).await;
        let st = app.state::<AppState>();
        if st.status.lock().await.obs != "ready" {
            continue;
        }
        // A new OBS: forget what it kept, and set its sources up for the fallback state.
        let now = st.obs_session.load(Ordering::SeqCst);
        if now != session {
            session = now;
            STUCK.lock().unwrap().clear();
            check = CaptureCheck::default();
            if APP_AUDIO_SILENT.load(Ordering::SeqCst) {
                if let Err(e) = st.obs.apply_audio().await { clog!("app sound fallback: {e:#}"); }
            }
        }
        let audio = st.obs.settings.lock().unwrap().audio.clone();
        if let Err(e) = sync(&app, &effective(&audio), &mut missing).await {
            clog!("sound sources: {e:#}");
        }
        if let Some(silent) = check.tick(&st.obs.client, &audio).await {
            let exes = std::mem::take(&mut check.missed_exes);
            switch_fallback(&app, silent, exes).await;
        }
        // Every audio source also belongs in the Screen scene, or it is silent there.
        if let Err(e) = crate::screen::mirror_audio(&st.obs.client).await {
            clog!("screen sound sources: {e:#}");
        }
    }
}

async fn sync(app: &AppHandle, a: &AudioSettings, missing: &mut std::collections::HashMap<String, u32>) -> anyhow::Result<()> {
    let obs = &app.state::<AppState>().obs.client;
    let list = obs.call("GetInputList", json!({})).await?;
    let have: Vec<String> = list["inputs"].as_array().into_iter().flatten()
        .filter_map(|i| i["inputName"].as_str())
        .filter(|n| n.starts_with(PREFIX))
        .map(String::from)
        .collect();
    if a.game_mode != GameAudioMode::ExceptMusic {
        for n in &have {
            if !is_stuck(n) { remove_input(obs, n).await; }
        }
        return Ok(());
    }
    let found = tokio::task::spawn_blocking(sessions).await.unwrap_or_default();
    let want = wanted(found, a);
    let mut have = have;
    for (n, gone) in stale(&have, &want, a, missing) {
        if is_stuck(&n) { continue; }
        missing.remove(&n);
        if remove_input(obs, &n).await {
            have.retain(|h| *h != n);
            clog!("sound source removed: {} ({gone})", n.trim_start_matches(PREFIX));
        }
    }
    for (exe, window) in want {
        let name = format!("{PREFIX}{exe}");
        if have.iter().any(|h| h.eq_ignore_ascii_case(&name)) {
            continue;
        }
        if have.len() >= MAX_INPUTS {
            break;
        }
        have.push(name.clone());
        // priority 2: any window of the same exe (titles change).
        obs.call("CreateInput", json!({
            "sceneName": SCENE, "inputName": name, "inputKind": "wasapi_process_output_capture",
            "inputSettings": { "window": window, "priority": 2 }, "sceneItemEnabled": true,
        }))
        .await?;
        let tracks: serde_json::Map<String, serde_json::Value> = (1..=6u8).map(|t| (t.to_string(), (t <= 2).into())).collect();
        obs.call("SetInputAudioTracks", json!({ "inputName": name, "inputAudioTracks": tracks })).await?;
        obs.call("SetInputVolume", json!({ "inputName": name, "inputVolumeMul": a.game_volume.clamp(0.0, 20.0) })).await?;
        clog!("sound source added: {exe}");
    }
    Ok(())
}

/// "Sound:" inputs to remove, with why: a program that is now a music app,
/// Discord or an extra app (its own source; kept, it was in the Mix twice) at
/// once; a program that has closed or lost its audio session after GONE_AFTER
/// scans, so the slots free up for the next game. Counts misses in `missing`.
fn stale(have: &[String], want: &[(String, String)], a: &AudioSettings, missing: &mut std::collections::HashMap<String, u32>) -> Vec<(String, &'static str)> {
    let mut out = vec![];
    missing.retain(|n, _| have.contains(n));
    for n in have {
        let exe = n.trim_start_matches(PREFIX).to_lowercase();
        if want.iter().any(|(w, _)| w.to_lowercase() == exe) {
            missing.remove(n);
            continue;
        }
        let own_source = exe == "discord.exe"
            || a.music_apps.iter().any(|m| same_exe(m, &exe))
            || a.apps.iter().any(|app| app.exe.to_lowercase() == exe);
        let k = missing.entry(n.clone()).or_insert(0);
        *k += 1;
        if own_source {
            out.push((n.clone(), "left out now"));
        } else if *k >= GONE_AFTER {
            out.push((n.clone(), "no sound session any more"));
        }
    }
    out
}

/// Volume of all "Sound:" inputs follows the game volume slider.
pub async fn set_volume(obs: &crate::obs::ws::ObsClient, volume: f64) {
    let Ok(list) = obs.call("GetInputList", json!({})).await else { return };
    for n in list["inputs"].as_array().into_iter().flatten().filter_map(|i| i["inputName"].as_str()).filter(|n| n.starts_with(PREFIX)) {
        let _ = obs.call("SetInputVolume", json!({ "inputName": n, "inputVolumeMul": volume.clamp(0.0, 20.0) })).await;
    }
}

/// Programs with an audio session on any active output device, with a window
/// OBS can target: (exe, window string).
/// Takes a "Sound:" input out of both scenes, removes it and checks that it is gone.
/// OBS 32 answered RemoveInput with success yet kept some of them (0.6.0-0.6.12 then
/// "removed" the same inputs every 9 s, 3500 times in two days): one that stays is
/// logged once and left alone until OBS restarts. True when it is gone.
/// Inputs OBS kept after a RemoveInput (until OBS restarts): not tried again, and never
/// put back into a scene (`screen::mirror_audio`), so they stay silent in clips.
static STUCK: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn is_stuck(name: &str) -> bool {
    STUCK.lock().unwrap().iter().any(|n| n == name)
}

async fn remove_input(obs: &crate::obs::ws::ObsClient, name: &str) -> bool {
    for scene in [SCENE, crate::screen::SCREEN_SCENE] {
        if let Ok(id) = obs.call("GetSceneItemId", json!({ "sceneName": scene, "sourceName": name })).await {
            let _ = obs.call("RemoveSceneItem", json!({ "sceneName": scene, "sceneItemId": id["sceneItemId"] })).await;
        }
    }
    let _ = obs.call("RemoveInput", json!({ "inputName": name })).await;
    let gone = match obs.call("GetInputList", json!({})).await {
        Ok(list) => !list["inputs"].as_array().into_iter().flatten().any(|i| i["inputName"] == name),
        Err(_) => false,
    };
    if !gone {
        STUCK.lock().unwrap().push(name.to_string());
        clog!("sound source {} stays in OBS after removing it: left alone until OBS restarts", name.trim_start_matches(PREFIX));
    }
    gone
}

// ---------- app sound fallback ----------
//
// OBS captures one program's sound through Windows' process loopback. On a tester's PC
// (Windows 26H2, December 2026) that started to give only silence for every program
// while the speakers ("Everything I hear") still worked. When a program plays sound
// (Windows' own meter for its audio session) but its OBS source stays silent, Clipper
// records the output device instead, and says so. It switches back as soon as an app
// source (Discord's) hears sound again, or after MARK_DAYS (to try again).

pub static APP_AUDIO_SILENT: AtomicBool = AtomicBool::new(false);
const MARK: &str = "app-sound-silent";
const MARK_DAYS: u64 = 3;
/// Scans in a row (3 s each) a playing program stays silent in OBS before switching.
const SILENT_SCANS: u32 = 5;

/// The audio settings OBS gets: game sound from the output device while app sound is silent.
pub fn effective(a: &AudioSettings) -> AudioSettings {
    let mut a = a.clone();
    if APP_AUDIO_SILENT.load(Ordering::SeqCst) && matches!(a.game_mode, GameAudioMode::Game | GameAudioMode::ExceptMusic) {
        a.game_mode = GameAudioMode::Desktop;
    }
    a
}

/// The programs (exe, lower case) that were silent in OBS when the fallback went on:
/// only one of them hearing sound again switches back. Empty: any program does (a mark
/// from 0.6.13, which kept no names). Without this, a working Discord switched back
/// while the game stayed silent, and the fallback flipped on and off all session.
static SILENT_EXES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The mark: the time it was written, then one silent program per line.
fn mark_valid(data_dir: &std::path::Path) -> bool {
    let Ok(t) = std::fs::read_to_string(data_dir.join(MARK)) else { return false };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    t.lines().next().unwrap_or("").trim().parse::<u64>().is_ok_and(|at| now.saturating_sub(at) < MARK_DAYS * 86_400)
}

fn mark_exes(data_dir: &std::path::Path) -> Vec<String> {
    let t = std::fs::read_to_string(data_dir.join(MARK)).unwrap_or_default();
    t.lines().skip(1).map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect()
}

/// Whether a program hearing sound in OBS switches the fallback back off.
fn counts_as_working(exe: &str, silent_exes: &[String]) -> bool {
    silent_exes.is_empty() || silent_exes.iter().any(|e| e.eq_ignore_ascii_case(exe))
}

#[derive(Default)]
struct CaptureCheck {
    silent_scans: u32,
    /// The programs that were silent at the last scan (for SILENT_EXES).
    missed_exes: Vec<String>,
}

impl CaptureCheck {
    /// Some(true): app sound is silent (switch to the output device); Some(false): it works
    /// again (switch back); None: nothing to change.
    async fn tick(&mut self, obs: &crate::obs::ws::ObsClient, a: &AudioSettings) -> Option<bool> {
        if !cfg!(windows) || !matches!(a.game_mode, GameAudioMode::Game | GameAudioMode::ExceptMusic) {
            self.silent_scans = 0;
            return None;
        }
        let silent_now = APP_AUDIO_SILENT.load(Ordering::SeqCst);
        let inputs = process_inputs(obs).await;
        if inputs.is_empty() { return None; }
        let playing = tokio::task::spawn_blocking(session_peaks).await.unwrap_or_default();
        let silent_exes = SILENT_EXES.lock().unwrap().clone();
        let (mut heard, mut missed) = (false, vec![]);
        self.missed_exes.clear();
        for (input, exe) in &inputs {
            let Some((db, age)) = crate::obs_level(input) else { continue };
            // The level is the loudest of the last ~10 s; it only ages past that when OBS
            // stops metering the input (not in the shown scene).
            if db > -60.0 && age < Duration::from_secs(11) && (!silent_now || counts_as_working(exe, &silent_exes)) {
                heard = true;
            }
            if age > Duration::from_secs(3) { continue; }
            let peak = playing.get(&exe.to_lowercase()).copied().unwrap_or(0.0);
            if db <= -80.0 && peak > 0.05 {
                missed.push(format!("{exe} {:.0} dB", 20.0 * peak.log10()));
                self.missed_exes.push(exe.to_lowercase());
            }
        }
        if heard {
            self.silent_scans = 0;
            return silent_now.then_some(false);
        }
        if missed.is_empty() || silent_now { return None; }
        self.silent_scans += 1;
        if self.silent_scans == 1 || self.silent_scans == SILENT_SCANS {
            clog!("app sound check: Windows plays {} but OBS hears nothing ({}/{SILENT_SCANS})", missed.join(", "), self.silent_scans);
        }
        (self.silent_scans >= SILENT_SCANS).then_some(true)
    }
}

/// OBS's per-program sound inputs and the exe each one follows.
async fn process_inputs(obs: &crate::obs::ws::ObsClient) -> Vec<(String, String)> {
    let Ok(list) = obs.call("GetInputList", json!({ "inputKind": "wasapi_process_output_capture" })).await else { return vec![] };
    let mut out = vec![];
    for i in list["inputs"].as_array().into_iter().flatten() {
        let Some(name) = i["inputName"].as_str() else { continue };
        // OBS meters after volume and mute: a source the user muted or set to 0 % is
        // silent on purpose, not a sign that app sound is broken.
        let muted = obs.call("GetInputMute", json!({ "inputName": name })).await
            .map(|v| v["inputMuted"] == true).unwrap_or(false);
        let quiet = obs.call("GetInputVolume", json!({ "inputName": name })).await
            .ok().and_then(|v| v["inputVolumeMul"].as_f64()).is_some_and(|m| m < 0.01);
        if muted || quiet { continue; }
        let Ok(s) = obs.call("GetInputSettings", json!({ "inputName": name })).await else { continue };
        let exe = s["inputSettings"]["window"].as_str().and_then(|w| w.rsplit(':').next()).unwrap_or("").to_string();
        if !exe.is_empty() { out.push((name.to_string(), exe)); }
    }
    out
}

async fn switch_fallback(app: &AppHandle, silent: bool, silent_exes: Vec<String>) {
    let st = app.state::<AppState>();
    APP_AUDIO_SILENT.store(silent, Ordering::SeqCst);
    let mark = st.obs.data_dir.join(MARK);
    if silent {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = std::fs::write(&mark, std::iter::once(now.to_string()).chain(silent_exes.iter().cloned()).collect::<Vec<_>>().join("\n"));
        *SILENT_EXES.lock().unwrap() = silent_exes;
        clog!("app sound is silent in OBS: recording everything you hear (output device) instead");
        crate::notify::toast(app, false, "Recording everything you hear",
            "Windows gives Clipper no sound from games and apps right now, so clips use the sound of your speakers (music included).");
    } else {
        let _ = std::fs::remove_file(&mark);
        SILENT_EXES.lock().unwrap().clear();
        clog!("app sound works again: back to the sound source in Settings");
    }
    if let Err(e) = st.obs.apply_audio().await {
        clog!("app sound fallback: {e:#}");
    }
    // Game mode: point Game Audio at the game again.
    st.obs_session.fetch_add(1, Ordering::SeqCst);
}

/// Windows' peak level (0..1) per program that has an audio session, keyed by its exe in
/// lower case. A helper process without a window (Chrome, Electron) also counts for its
/// parents, since OBS captures a program's whole process tree.
#[cfg(windows)]
fn session_peaks() -> std::collections::HashMap<String, f32> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    let mut peaks: Vec<(u32, f32)> = vec![];
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = (|| -> windows::core::Result<()> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for d in 0..devices.GetCount()? {
                let Ok(dev) = devices.Item(d) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(c) = list.GetSession(i) else { continue };
                    if c.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) { continue; }
                    let Ok(pid) = c.cast::<IAudioSessionControl2>().and_then(|c2| c2.GetProcessId()) else { continue };
                    let Ok(peak) = c.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()) else { continue };
                    if pid != 0 && peak > 0.0 { peaks.push((pid, peak)); }
                }
            }
            Ok(())
        })();
        if com.is_ok() { CoUninitialize(); }
    }
    let mut out = std::collections::HashMap::new();
    if peaks.is_empty() { return out; }
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
    for (pid, peak) in peaks {
        let mut p = Some(sysinfo::Pid::from_u32(pid));
        for _ in 0..4 {
            let Some(proc_) = p.and_then(|p| sys.process(p)) else { break };
            let e = out.entry(proc_.name().to_string_lossy().to_lowercase()).or_insert(0.0f32);
            *e = e.max(peak);
            p = proc_.parent();
        }
    }
    out
}

#[cfg(not(windows))]
fn session_peaks() -> std::collections::HashMap<String, f32> {
    std::collections::HashMap::new()
}

#[cfg(windows)]
fn sessions() -> Vec<(String, String)> {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
        DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    let mut pids = vec![];
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = (|| -> windows::core::Result<()> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for d in 0..devices.GetCount()? {
                let Ok(dev) = devices.Item(d) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(c) = list.GetSession(i) else { continue };
                    if c.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                        continue;
                    }
                    if let Ok(pid) = c.cast::<IAudioSessionControl2>().and_then(|c2| c2.GetProcessId()) {
                        if pid != 0 && pid != std::process::id() && !pids.contains(&pid) {
                            pids.push(pid);
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            clog!("audio sessions: {e}");
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
    // Chrome, Edge and Electron apps play sound from a helper process without
    // a window: use the nearest parent (at most 3 up) that has one, but only a
    // parent of the same program (same exe). OBS's application audio capture takes
    // the whole process tree, so a shell or launcher parent (explorer.exe for a tray
    // app started at login) would record every program started from it.
    let mut sys = None;
    let mut out: Vec<(String, String)> = vec![];
    for pid in pids {
        let w = crate::games::window_of(pid).or_else(|| {
            let sys = sys.get_or_insert_with(|| {
                let mut s = sysinfo::System::new();
                s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
                s
            });
            let mut p = sysinfo::Pid::from_u32(pid);
            let own = sys.process(p)?.name().to_string_lossy().to_lowercase();
            for _ in 0..3 {
                p = sys.process(p)?.parent()?;
                if sys.process(p)?.name().to_string_lossy().to_lowercase() != own { return None; }
                if let Some(w) = crate::games::window_of(p.as_u32()) { return Some(w); }
            }
            None
        });
        if let Some((win, exe)) = w {
            if is_shell(&exe) { continue; }
            if !out.iter().any(|(e, _)| e.eq_ignore_ascii_case(&exe)) { out.push((exe, win)); }
        }
    }
    out
}

/// Programs whose process tree holds most other programs (games are started from
/// them): never a "Sound:" source.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_shell(exe: &str) -> bool {
    const SHELLS: [&str; 5] = ["explorer.exe", "steam.exe", "epicgameslauncher.exe", "svchost.exe", "sihost.exe"];
    SHELLS.iter().any(|s| s.eq_ignore_ascii_case(exe))
}

#[cfg(not(windows))]
fn sessions() -> Vec<(String, String)> {
    vec![]
}

#[cfg(test)]
mod tests {
    #[test]
    fn fallback_uses_the_output_device() {
        use super::*;
        let mut a = AudioSettings::default();
        a.game_mode = GameAudioMode::ExceptMusic;
        assert_eq!(effective(&a).game_mode, GameAudioMode::ExceptMusic);
        APP_AUDIO_SILENT.store(true, Ordering::SeqCst);
        assert_eq!(effective(&a).game_mode, GameAudioMode::Desktop);
        a.game_mode = GameAudioMode::Off;   // the user's choice to record no game sound stays
        assert_eq!(effective(&a).game_mode, GameAudioMode::Off);
        APP_AUDIO_SILENT.store(false, Ordering::SeqCst);
        let d = crate::testutil::TempDir::new("silent-mark");
        assert!(!mark_valid(&d));
        std::fs::write(d.join(MARK), "1").unwrap();   // 1970: expired
        assert!(!mark_valid(&d));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        std::fs::write(d.join(MARK), now.to_string()).unwrap();
        assert!(mark_valid(&d));
        assert!(mark_exes(&d).is_empty());
        std::fs::write(d.join(MARK), format!("{now}\nEldenRing.exe\n")).unwrap();
        assert!(mark_valid(&d));
        assert_eq!(mark_exes(&d), vec!["eldenring.exe".to_string()]);
        // Only a program that was silent switches back; an old mark (no names): any.
        assert!(counts_as_working("eldenring.exe", &mark_exes(&d)));
        assert!(!counts_as_working("Discord.exe", &mark_exes(&d)));
        assert!(counts_as_working("Discord.exe", &[]));
        assert!(is_shell("Explorer.EXE") && !is_shell("chrome.exe"));
    }

    use super::*;

    #[test]
    fn stale_sources_are_removed() {
        let mut a = AudioSettings::default();
        a.apps.push(crate::games::AppRef { name: "Chrome".into(), exe: "chrome.exe".into(), window: "x:y:chrome.exe".into() });
        let have: Vec<String> = ["Sound: Game.exe", "Sound: chrome.exe", "Sound: Spotify.exe", "Sound: old.exe"].map(String::from).to_vec();
        let want = vec![("game.exe".to_string(), "w".to_string())];
        let mut missing = std::collections::HashMap::new();
        let names = |v: Vec<(String, &str)>| v.into_iter().map(|x| x.0).collect::<Vec<_>>();
        // Now an extra app or a music app: at once. A closed program: after GONE_AFTER scans.
        assert_eq!(names(stale(&have, &want, &a, &mut missing)), ["Sound: chrome.exe", "Sound: Spotify.exe"]);
        let have: Vec<String> = ["Sound: Game.exe", "Sound: old.exe"].map(String::from).to_vec();
        assert!(stale(&have, &want, &a, &mut missing).is_empty());
        assert_eq!(names(stale(&have, &want, &a, &mut missing)), ["Sound: old.exe"]);
        // Back in time: the count starts over.
        let mut missing = std::collections::HashMap::new();
        stale(&have, &want, &a, &mut missing);
        stale(&have, &[("old.exe".into(), "w".into())], &a, &mut missing);
        stale(&have, &want, &a, &mut missing);
        assert!(stale(&have, &want, &a, &mut missing).is_empty());
    }

    #[test]
    fn music_discord_and_extra_apps_are_left_out() {
        let mut a = AudioSettings::default();
        a.apps.push(crate::games::AppRef { name: "Chrome".into(), exe: "chrome.exe".into(), window: "x:y:chrome.exe".into() });
        let found = vec![
            ("Game.exe".to_string(), "w1".to_string()),
            ("Spotify.exe".into(), "w2".into()),
            ("spotify.EXE".into(), "w2b".into()),
            ("Discord.exe".into(), "w3".into()),
            ("chrome.exe".into(), "w4".into()),
            ("firefox.exe".into(), "w5".into()),
            ("game.exe".into(), "w6".into()), // same program twice
            ("clipper.exe".into(), "w7".into()),
            ("Clipper.exe.old".into(), "w8".into()), // the running Clipper right after an update
        ];
        let names: Vec<_> = wanted(found, &a).into_iter().map(|w| w.0).collect();
        assert_eq!(names, ["Game.exe", "firefox.exe"]);
        // Listed without ".exe" counts too.
        a.music_apps.push(" Firefox ".into());
        let names: Vec<_> = wanted(vec![("firefox.exe".into(), "w5".into())], &a).into_iter().map(|w| w.0).collect();
        assert!(names.is_empty());
    }
}
