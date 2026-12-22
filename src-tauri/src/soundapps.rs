//! "Everything except my music": OBS can't leave one app out of a device's
//! sound, so every program that has a Windows audio session gets its own
//! application-audio input ("Sound: <exe>", Mix + track 2), except music
//! players and the apps that already have a source (Discord, extra apps).

use crate::{clog, obs::config::SCENE, settings::{AudioSettings, GameAudioMode}, AppState};
use serde_json::json;
use std::sync::atomic::Ordering;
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
        exe == "discord.exe" || exe.starts_with("clipper.exe") || exe == "obs64.exe" || exe == crate::obs::RECORDER
            || a.music_apps.iter().any(|m| same_exe(m, &exe))
            || a.apps.iter().any(|app| app.exe.to_lowercase() == exe)
    };
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|(exe, _)| !skip(exe) && seen.insert(exe.to_lowercase())).take(MAX_INPUTS).collect()
}

pub async fn run(app: AppHandle) {
    if !cfg!(windows) {
        return; // gsr picks the programs itself (gsr::sources)
    }
    // Per "Sound:" input: scans in a row its program wasn't wanted.
    let mut missing = std::collections::HashMap::new();
    // 0.6.13-0.7.0 switched game sound to the output device when app sound seemed
    // silent; that fallback is gone (owner, 2026-12-17). Its mark file is left over.
    let _ = std::fs::remove_file(app.state::<AppState>().obs.data_dir.join("app-sound-silent"));
    let mut session = u64::MAX;
    loop {
        tokio::time::sleep(TICK).await;
        let st = app.state::<AppState>();
        if st.status.lock().await.obs != "ready" {
            continue;
        }
        // A new OBS: forget what the old one kept.
        let now = st.obs_session.load(Ordering::SeqCst);
        if now != session {
            session = now;
            STUCK.lock().unwrap().clear();
        }
        let audio = st.obs.settings.lock().unwrap().audio.clone();
        // Errors once per kind (OBS not answering would otherwise repeat every scan).
        match sync(&app, &audio, &mut missing).await {
            Err(e) => crate::log::once("sound sources", &format!("sound sources: {e:#}")),
            Ok(_) => crate::log::clear("sound sources"),
        }
        // Every audio source also belongs in the Screen scene, or it is silent there.
        match crate::screen::mirror_audio(&st.obs.client).await {
            Err(e) => crate::log::once("screen sound sources", &format!("screen sound sources: {e:#}")),
            Ok(_) => crate::log::clear("screen sound sources"),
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
        // Unknown (the list didn't come): not "stuck", the next sync looks again.
        // Marking it stuck would hide a new source of the same program later.
        Err(e) => {
            clog!("sound source {}: could not check its removal ({e:#}); checked again later", name.trim_start_matches(PREFIX));
            return false;
        }
    };
    if !gone {
        STUCK.lock().unwrap().push(name.to_string());
        clog!("sound source {} stays in OBS after removing it: left alone until OBS restarts", name.trim_start_matches(PREFIX));
    }
    gone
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
    fn shells_are_never_a_sound_source() {
        assert!(super::is_shell("Explorer.EXE") && super::is_shell("steam.exe"));
        assert!(!super::is_shell("chrome.exe"));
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
