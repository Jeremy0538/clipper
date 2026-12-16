//! Builds the scene over the websocket: one capture + one audio source per track.
//! Track layout in every clip: 1 Mix, 2 Game, 3 Discord, 4 Mic.
//! Re-run whenever the audio settings change; it adds, updates and removes inputs.

use super::{config::SCENE, ws::ObsClient};
use crate::settings::{AudioSettings, GameAudioMode};
use anyhow::Result;
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

pub const GAME_CAPTURE: &str = "Game Capture";
/// For apps the user added: Game Capture only hooks real (DirectX/OpenGL) games.
pub const WINDOW_CAPTURE: &str = "Window Capture";
pub const GAME_AUDIO: &str = "Game Audio";
pub const DISCORD: &str = "Discord";
pub const MIC: &str = "Mic";
/// Read by the OBS script from `config::MONO_SCRIPT`: OBS's "Downmix to mono"
/// is a source flag the websocket can't set, so the wish travels in the Mic
/// input's own settings and the script applies it.
pub const MONO_KEY: &str = "clipper_mono";
pub const APP_INPUTS: [&str; 2] = ["App 1", "App 2"];
/// The webcam overlay was removed in 0.3.1 (OBS held the camera, so Discord
/// couldn't use it). Still removed here so an older install lets go of it.
const OLD_WEBCAM: &str = "Webcam";
/// Inputs we own that come and go with the settings: removed when switched off.
const MANAGED_AUDIO: [&str; 6] = [GAME_AUDIO, DISCORD, MIC, APP_INPUTS[0], APP_INPUTS[1], OLD_WEBCAM];
const NOISE_FILTER: &str = "Noise Suppression";
const BOOST_FILTER: &str = "Boost";
const LIMITER_FILTER: &str = "Limiter";
/// Filters we own: removed from a source when no longer wanted.
const MANAGED_FILTERS: [&str; 3] = [NOISE_FILTER, BOOST_FILTER, LIMITER_FILTER];

pub struct InputSpec {
    pub name: &'static str,
    pub kind: &'static str,
    pub settings: Value,
    /// Audio tracks 1..=6 this input is mixed into (empty = video only).
    pub tracks: &'static [u8],
    /// Scale to fill the canvas.
    pub fit: bool,
    pub volume: f64,
    pub filters: Vec<(&'static str, &'static str, Value)>,
}

fn rnnoise() -> (&'static str, &'static str, Value) {
    (NOISE_FILTER, "noise_suppress_filter_v2", json!({ "method": "rnnoise" }))
}

/// Mic chain: noise suppression → boost → limiter (so a big boost can't clip).
fn mic_filters(a: &AudioSettings) -> Vec<(&'static str, &'static str, Value)> {
    let mut f = vec![];
    if a.mic_noise_suppression {
        f.push(rnnoise());
    }
    if a.mic_boost_db > 0.05 {
        f.push((BOOST_FILTER, "gain_filter", json!({ "db": a.mic_boost_db.clamp(0.0, 30.0) })));
    }
    f.push((LIMITER_FILTER, "limiter_filter", json!({ "threshold": -1.0, "release_time": 60 })));
    f
}

/// Track numbers: every source goes into the Mix plus its own track.
/// (Discord/apps are NOT assumed to be part of "everything I hear": they often
/// play on another device, e.g. a headset, and would vanish from the Mix.)
fn tracks(own: u8) -> &'static [u8] {
    match own {
        3 => &[1, 3],
        5 => &[1, 5],
        6 => &[1, 6],
        _ => &[],
    }
}

/// Names written into each clip's audio tracks (the editor shows them).
pub fn track_names(a: &AudioSettings) -> Vec<(u8, String)> {
    let mut v = vec![
        (1, "Mix".to_string()),
        (2, match a.game_mode {
            GameAudioMode::Desktop => "Desktop",
            GameAudioMode::ExceptMusic => "Game & apps",
            _ => "Game",
        }.to_string()),
        (3, "Discord".to_string()),
        (4, "Mic".to_string()),
    ];
    for (i, app) in a.apps.iter().take(2).enumerate() {
        v.push((5 + i as u8, app.name.clone()));
    }
    v
}

pub fn input_device_kind() -> &'static str {
    if cfg!(windows) { "wasapi_input_capture" } else { "pulse_input_capture" }
}
pub fn output_device_kind() -> &'static str {
    if cfg!(windows) { "wasapi_output_capture" } else { "pulse_output_capture" }
}

/// The real Windows setup. Game Audio in "game" mode starts untargeted; the
/// game detector points it (and Game Capture) at the game's window.
#[cfg(windows)]
pub fn specs(_dev_dir: &Path, a: &AudioSettings) -> Vec<InputSpec> {
    // While app sound is silent (soundapps.rs), game sound comes from the output device.
    let a = &crate::soundapps::effective(a);
    let mut v = vec![InputSpec {
        name: GAME_CAPTURE,
        kind: "game_capture",
        settings: json!({ "capture_mode": "window", "window": "", "priority": 2,
                          "capture_cursor": true, "capture_audio": false }),
        tracks: &[],
        fit: true,
        volume: 1.0,
        filters: vec![],
    }, InputSpec {
        // Added apps (Discord, Chrome…): Game Capture can't hook them. WGC
        // (method 2) also captures windows that are covered. The game detector
        // enables either this or Game Capture and points it at the window.
        name: WINDOW_CAPTURE,
        kind: "window_capture",
        settings: json!({ "method": 2, "window": "", "priority": 2, "cursor": true,
                          "client_area": true, "capture_audio": false }),
        tracks: &[],
        fit: true,
        volume: 1.0,
        filters: vec![],
    }];
    match a.game_mode {
        GameAudioMode::Game => v.push(InputSpec {
            name: GAME_AUDIO,
            kind: "wasapi_process_output_capture",
            settings: json!({ "priority": 2 }),
            tracks: &[1, 2],
            fit: false,
            volume: a.game_volume,
            filters: vec![],
        }),
        GameAudioMode::Desktop => v.push(InputSpec {
            name: GAME_AUDIO,
            kind: "wasapi_output_capture",
            settings: json!({ "device_id": a.desktop_device }),
            tracks: &[1, 2],
            fit: false,
            volume: a.game_volume,
            filters: vec![],
        }),
        // One source per program, made and kept up to date by soundapps.rs.
        GameAudioMode::ExceptMusic | GameAudioMode::Off => {}
    }
    if a.discord_enabled {
        v.push(InputSpec {
            name: DISCORD,
            kind: "wasapi_process_output_capture",
            settings: json!({ "window": "Discord:Chrome_WidgetWin_1:Discord.exe", "priority": 2 }),
            tracks: tracks(3),
            fit: false,
            volume: a.discord_volume,
            filters: vec![],
        });
    }
    if a.mic_enabled {
        v.push(InputSpec {
            name: MIC,
            kind: "wasapi_input_capture",
            settings: json!({ "device_id": a.mic_device, MONO_KEY: a.mic_mono }),
            tracks: &[1, 4],
            fit: false,
            volume: a.mic_volume,
            filters: mic_filters(a),
        });
    }
    for (i, app) in a.apps.iter().take(2).enumerate() {
        v.push(InputSpec {
            name: APP_INPUTS[i],
            kind: "wasapi_process_output_capture",
            settings: json!({ "window": app.window, "priority": 2 }),
            tracks: tracks(5 + i as u8),
            fit: false,
            volume: app_volume(a, i),
            filters: vec![],
        });
    }
    v
}

#[cfg_attr(not(windows), allow(dead_code))]
fn app_volume(a: &AudioSettings, i: usize) -> f64 {
    a.app_volumes.get(i).copied().unwrap_or(1.0)
}

/// Bitmask of the tracks in use (OBS only reads it when it starts).
pub fn track_mask(a: &AudioSettings) -> u32 {
    track_names(a).iter().map(|(n, _)| 1u32 << (n - 1)).sum()
}

/// Track names live in the profile; OBS writes them into every clip.
pub async fn set_track_names(obs: &ObsClient, a: &AudioSettings) -> Result<()> {
    for (n, name) in track_names(a) {
        obs.call("SetProfileParameter", json!({
            "parameterCategory": "AdvOut", "parameterName": format!("Track{n}Name"), "parameterValue": name,
        }))
        .await?;
    }
    Ok(())
}

/// Linux development stand-ins: looping test files instead of real capture,
/// so nothing on the developer's screen or microphone gets recorded. Device
/// choices are ignored here; on/off, volume and noise suppression apply.
#[cfg(not(windows))]
pub fn specs(dev_dir: &Path, a: &AudioSettings) -> Vec<InputSpec> {
    let file = |n: &str| dev_dir.join(n).to_string_lossy().into_owned();
    let media = |f: String| json!({ "local_file": f, "is_local_file": true, "looping": true,
                                    "restart_on_activate": false, "close_when_inactive": false });
    let mut v = vec![InputSpec {
        name: GAME_CAPTURE,
        kind: "ffmpeg_source",
        settings: media(file("dev-game.mp4")),
        tracks: if a.game_mode == GameAudioMode::Off { &[] } else { &[1, 2] },
        fit: true,
        volume: a.game_volume,
        filters: vec![],
    }];
    if a.discord_enabled {
        v.push(InputSpec {
            name: DISCORD,
            kind: "ffmpeg_source",
            settings: media(file("dev-discord.m4a")),
            tracks: tracks(3),
            fit: false,
            volume: a.discord_volume,
            filters: vec![],
        });
    }
    if a.mic_enabled {
        v.push(InputSpec {
            name: MIC,
            kind: "ffmpeg_source",
            settings: { let mut m = media(file("dev-mic.m4a")); m[MONO_KEY] = a.mic_mono.into(); m },
            tracks: &[1, 4],
            fit: false,
            volume: a.mic_volume,
            filters: mic_filters(a),
        });
    }
    v
}

/// Generate the Linux stand-in media once (needs ffmpeg).
#[cfg(not(windows))]
pub fn ensure_dev_media(dev_dir: &Path) -> Result<()> {
    use std::process::Command;
    let jobs: [(&str, &[&str]); 3] = [
        ("dev-game.mp4", &["-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=60:d=20",
                           "-f", "lavfi", "-i", "sine=f=330:d=20", "-c:v", "libx264", "-g", "60",
                           "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"]),
        ("dev-discord.m4a", &["-f", "lavfi", "-i", "sine=f=550:d=20:beep_factor=4", "-c:a", "aac"]),
        ("dev-mic.m4a", &["-f", "lavfi", "-i", "anoisesrc=d=20:a=0.05", "-c:a", "aac"]),
    ];
    for (name, args) in jobs {
        let out = dev_dir.join(name);
        if out.exists() {
            continue;
        }
        let ok = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y"])
            .args(args)
            .arg(&out)
            .status()?
            .success();
        anyhow::ensure!(ok, "ffmpeg failed for {name}");
    }
    Ok(())
}

/// OBS removes inputs asynchronously: creating one with the same name right
/// after fails with "already exists". Wait (at most 3 s) until it is gone.
async fn wait_removed(obs: &ObsClient, name: &str) {
    for _ in 0..30 {
        let list = obs.call("GetInputList", json!({})).await.unwrap_or_default();
        if !list["inputs"].as_array().into_iter().flatten().any(|i| i["inputName"] == name) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

pub async fn ensure_scene(obs: &ObsClient, specs: &[InputSpec], w: u32, h: u32) -> Result<()> {
    let list = obs.call("GetInputList", json!({})).await?;
    let existing: HashMap<String, String> = list["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i["inputName"].as_str()?.into(), i["inputKind"].as_str()?.into())))
        .collect();

    // Switched-off sources go away entirely (their track stays silent).
    for name in MANAGED_AUDIO {
        if existing.contains_key(name) && !specs.iter().any(|s| s.name == name) {
            obs.call("RemoveInput", json!({ "inputName": name })).await?;
        }
    }

    for spec in specs {
        match existing.get(spec.name) {
            Some(kind) if kind == spec.kind => {
                // Keep the window the game detector chose: "" would unhook the
                // running game (black frames, no sound) until the next retarget.
                // An app slot does take its window from the settings (removing
                // an app moves the next one into its slot), but only when it
                // changed: setting the same window again restarts the capture.
                let mut settings = spec.settings.clone();
                let changed = APP_INPUTS.contains(&spec.name) && {
                    let cur = obs.call("GetInputSettings", json!({ "inputName": spec.name })).await?;
                    cur["inputSettings"]["window"] != spec.settings["window"]
                };
                if !changed {
                    if let Some(m) = settings.as_object_mut() {
                        m.remove("window");
                    }
                }
                obs.call("SetInputSettings",
                    json!({ "inputName": spec.name, "inputSettings": settings, "overlay": true }))
                    .await?;
            }
            other => {
                if other.is_some() {
                    obs.call("RemoveInput", json!({ "inputName": spec.name })).await?;
                    wait_removed(obs, spec.name).await;
                }
                obs.call("CreateInput", json!({
                    "sceneName": SCENE, "inputName": spec.name, "inputKind": spec.kind,
                    "inputSettings": spec.settings, "sceneItemEnabled": true,
                }))
                .await?;
            }
        }

        // Media stand-ins carry audio even when no track is wanted: set all six.
        let tracks: serde_json::Map<String, Value> =
            (1..=6u8).map(|t| (t.to_string(), spec.tracks.contains(&t).into())).collect();
        if !spec.tracks.is_empty() || spec.kind == "ffmpeg_source" {
            obs.call("SetInputAudioTracks",
                json!({ "inputName": spec.name, "inputAudioTracks": tracks })).await?;
            obs.call("SetInputVolume",
                json!({ "inputName": spec.name, "inputVolumeMul": spec.volume.clamp(0.0, 20.0) })).await?;
        }

        if spec.fit {
            let id = obs
                .call("GetSceneItemId", json!({ "sceneName": SCENE, "sourceName": spec.name }))
                .await?["sceneItemId"]
                .clone();
            obs.call("SetSceneItemTransform", json!({
                "sceneName": SCENE, "sceneItemId": id,
                "sceneItemTransform": {
                    "positionX": 0, "positionY": 0, "alignment": 5,
                    "boundsType": "OBS_BOUNDS_SCALE_INNER", "boundsAlignment": 0,
                    "boundsWidth": w, "boundsHeight": h,
                },
            }))
            .await?;
        }

        let have: Vec<String> = obs
            .call("GetSourceFilterList", json!({ "sourceName": spec.name }))
            .await?["filters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["filterName"].as_str().map(String::from))
            .collect();
        for name in MANAGED_FILTERS {
            if have.iter().any(|n| n == name) && !spec.filters.iter().any(|f| f.0 == name) {
                obs.call("RemoveSourceFilter", json!({ "sourceName": spec.name, "filterName": name })).await?;
            }
        }
        for (k, (fname, fkind, fsettings)) in spec.filters.iter().enumerate() {
            if have.iter().any(|n| n == fname) {
                obs.call("SetSourceFilterSettings", json!({
                    "sourceName": spec.name, "filterName": fname, "filterSettings": fsettings, "overlay": true,
                }))
                .await?;
            } else {
                obs.call("CreateSourceFilter", json!({
                    "sourceName": spec.name, "filterName": fname,
                    "filterKind": fkind, "filterSettings": fsettings,
                }))
                .await?;
            }
            // Keep the chain order: noise → boost → limiter.
            let _ = obs.call("SetSourceFilterIndex",
                json!({ "sourceName": spec.name, "filterName": fname, "filterIndex": k })).await;
        }
    }
    Ok(())
}

#[derive(Serialize, Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// Audio devices as OBS sees them (ids are what OBS stores as `device_id`).
/// Uses a short-lived probe input that is never shown or mixed.
/// The choices OBS offers for `property` of an input `kind`: a hidden, muted
/// probe input is created, asked and always removed again.
pub async fn probe_items(obs: &ObsClient, kind: &str, property: &str) -> Result<Vec<serde_json::Value>> {
    // OBS removes inputs asynchronously: a unique name avoids clashing with
    // a probe from a moment ago.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let name = format!("_probe_{property}_{stamp}");
    obs.call("CreateInput", json!({
        "sceneName": SCENE, "inputName": name, "inputKind": kind,
        "inputSettings": {}, "sceneItemEnabled": false,
    }))
    .await?;
    let _ = obs.call("SetInputMute", json!({ "inputName": name, "inputMuted": true })).await;
    let items = obs
        .call("GetInputPropertiesListPropertyItems", json!({ "inputName": name, "propertyName": property }))
        .await;
    let _ = obs.call("RemoveInput", json!({ "inputName": name })).await;
    Ok(items?["propertyItems"].as_array().cloned().unwrap_or_default())
}

pub async fn list_devices(obs: &ObsClient, output: bool) -> Result<Vec<Device>> {
    let kind = if output { output_device_kind() } else { input_device_kind() };
    Ok(probe_items(obs, kind, "device_id")
        .await?
        .iter()
        .filter(|i| i["itemEnabled"].as_bool().unwrap_or(true))
        .filter_map(|i| Some(Device {
            id: i["itemValue"].as_str()?.to_string(),
            name: i["itemName"].as_str()?.to_string(),
        }))
        .collect())
}
