//! "Everything except my music": OBS can't leave one app out of a device's
//! sound, so every program that has a Windows audio session gets its own
//! application-audio input ("Sound: <exe>", Mix + track 2), except music
//! players and the apps that already have a source (Discord, extra apps).

use crate::{clog, obs::config::SCENE, settings::{AudioSettings, GameAudioMode}, AppState};
use serde_json::json;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const PREFIX: &str = "Sound: ";
const TICK: Duration = Duration::from_secs(3);
/// More programs than this with sound at once is unusual; keeps OBS light.
const MAX_INPUTS: usize = 16;

/// Music players left out by default (exe names, case ignored).
pub fn default_music_apps() -> Vec<String> {
    ["Spotify.exe", "AppleMusic.exe", "iTunes.exe", "TIDAL.exe", "Deezer.exe", "Amazon Music.exe",
     "YouTube Music Desktop App.exe", "Microsoft.Media.Player.exe", "foobar2000.exe", "MusicBee.exe", "AIMP.exe", "winamp.exe"]
        .map(String::from)
        .to_vec()
}

/// Programs to give a source: (exe, OBS window string). Left out: Clipper,
/// music players, Discord and the extra apps (they have their own track).
fn wanted(found: Vec<(String, String)>, a: &AudioSettings) -> Vec<(String, String)> {
    let skip = |exe: &str| {
        let exe = exe.to_lowercase();
        exe == "discord.exe" || exe == "clipper.exe" || exe == "obs64.exe"
            || a.music_apps.iter().any(|m| m.trim().to_lowercase() == exe)
            || a.apps.iter().any(|app| app.exe.to_lowercase() == exe)
    };
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|(exe, _)| !skip(exe) && seen.insert(exe.to_lowercase())).take(MAX_INPUTS).collect()
}

pub async fn run(app: AppHandle) {
    loop {
        tokio::time::sleep(TICK).await;
        let st = app.state::<AppState>();
        if st.status.lock().await.obs != "ready" {
            continue;
        }
        let audio = st.obs.settings.lock().unwrap().audio.clone();
        if let Err(e) = sync(&app, &audio).await {
            clog!("sound sources: {e:#}");
        }
    }
}

async fn sync(app: &AppHandle, a: &AudioSettings) -> anyhow::Result<()> {
    let obs = &app.state::<AppState>().obs.client;
    let list = obs.call("GetInputList", json!({})).await?;
    let have: Vec<String> = list["inputs"].as_array().into_iter().flatten()
        .filter_map(|i| i["inputName"].as_str())
        .filter(|n| n.starts_with(PREFIX))
        .map(String::from)
        .collect();
    if a.game_mode != GameAudioMode::ExceptMusic {
        for n in &have {
            obs.call("RemoveInput", json!({ "inputName": n })).await?;
        }
        return Ok(());
    }
    let found = tokio::task::spawn_blocking(sessions).await.unwrap_or_default();
    let want = wanted(found, a);
    // A program that became a music app (list changed) loses its source.
    for n in &have {
        if !want.iter().any(|(exe, _)| format!("{PREFIX}{exe}") == *n) && is_music(n, a) {
            obs.call("RemoveInput", json!({ "inputName": n })).await?;
        }
    }
    let mut added = false;
    for (exe, window) in want {
        let name = format!("{PREFIX}{exe}");
        if have.contains(&name) {
            continue;
        }
        if have.len() >= MAX_INPUTS {
            break;
        }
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
        added = true;
    }
    if added {
        crate::screen::mirror_audio(obs).await?;
    }
    Ok(())
}

fn is_music(input: &str, a: &AudioSettings) -> bool {
    let exe = input.trim_start_matches(PREFIX).to_lowercase();
    a.music_apps.iter().any(|m| m.trim().to_lowercase() == exe)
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
    pids.into_iter()
        .filter_map(|pid| crate::games::window_of(pid).map(|w| (w.1, w.0)))
        .collect()
}

#[cfg(not(windows))]
fn sessions() -> Vec<(String, String)> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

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
        ];
        let names: Vec<_> = wanted(found, &a).into_iter().map(|w| w.0).collect();
        assert_eq!(names, ["Game.exe", "firefox.exe"]);
    }
}
