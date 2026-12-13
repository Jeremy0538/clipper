//! Screen mode: a second OBS scene that shows one monitor or all of them.
//! Used for plain screen recordings and for a clip buffer without a game.

use crate::obs::{setup, ws::ObsClient};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;

pub const SCREEN_SCENE: &str = "Screen";
pub const ALL: &str = "all";
pub const PRIMARY: &str = "primary";
/// The screen the active window is on, picked when recording/clipping starts.
pub const FOCUSED: &str = "focused";
/// Only the active window (window capture), picked when recording/clipping starts.
pub const WINDOW: &str = "window";
const MAX_SIDE: f64 = 4096.0;

#[derive(Serialize, Clone, Debug)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub primary: bool,
}

/// OBS names monitors like "DELL U3419W: 3440x1440 @ 0,0 (Primary Monitor)".
fn parse_geometry(name: &str) -> Option<(i32, i32, u32, u32)> {
    let (size, pos) = name.rsplit_once(" @ ")?;
    let size = size.rsplit(' ').next()?;
    let (w, h) = size.split_once('x')?;
    let pos = pos.split(' ').next()?;
    let (x, y) = pos.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?, w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn capture_kind() -> &'static str {
    if cfg!(windows) { "monitor_capture" } else { "color_source_v3" }
}

/// Monitors as OBS sees them (a probe input lists them; it is never shown).
pub async fn list_monitors(obs: &ObsClient) -> Result<Vec<Monitor>> {
    if !cfg!(windows) {
        // Development stand-in: two fake screens side by side.
        return Ok(vec![
            Monitor { id: "dev-a".into(), name: "Dev screen A: 3440x1440 @ 0,0 (Primary Monitor)".into(), x: 0, y: 0, w: 3440, h: 1440, primary: true },
            Monitor { id: "dev-b".into(), name: "Dev screen B: 2560x1440 @ 3440,0".into(), x: 3440, y: 0, w: 2560, h: 1440, primary: false },
        ]);
    }
    Ok(crate::obs::setup::probe_items(obs, "monitor_capture", "monitor_id")
        .await?
        .iter()
        .filter_map(|i| {
            let id = i["itemValue"].as_str()?.to_string();
            let name = i["itemName"].as_str()?.to_string();
            let (x, y, w, h) = parse_geometry(&name)?;
            // The main screen always sits at 0,0 (OBS's "Primary" label is translated).
            Some(Monitor { primary: (x == 0 && y == 0) || name.contains("Primary"), id, name, x, y, w, h })
        })
        .collect())
}

fn pick<'a>(monitors: &'a [Monitor], choice: &str, active: Option<(i32, i32, u32, u32)>) -> Vec<&'a Monitor> {
    match choice {
        ALL => monitors.iter().collect(),
        PRIMARY => monitors.iter().filter(|m| m.primary).take(1).collect(),
        FOCUSED => {
            let hit: Vec<_> = monitors.iter().filter(|m| Some((m.x, m.y, m.w, m.h)) == active).take(1).collect();
            if hit.is_empty() {
                crate::clog!("screen with the active window not found ({active:?}); using the main screen");
                monitors.iter().filter(|m| m.primary).take(1).collect()
            } else {
                hit
            }
        }
        id => monitors.iter().filter(|m| m.id == id).collect(),
    }
}

/// Build the Screen scene for `choice` and switch to it. Returns the canvas size
/// it needs; the caller changes the video settings (only allowed while no
/// output runs).
pub async fn prepare(obs: &ObsClient, choice: &str, audio_inputs: &[&str]) -> Result<(u32, u32)> {
    if choice == WINDOW {
        return prepare_window(obs, audio_inputs).await;
    }
    let monitors = list_monitors(obs).await?;
    let active = if choice == FOCUSED { crate::games::active_window().map(|a| a.monitor) } else { None };
    let mut chosen = pick(&monitors, choice, active);
    if chosen.is_empty() {
        // A screen picked by hand that is gone: never record another one instead.
        anyhow::ensure!(choice == ALL || choice == PRIMARY || choice == FOCUSED,
            "The screen chosen in Settings is not connected; choose another one");
        chosen = monitors.iter().take(1).collect();
    }
    anyhow::ensure!(!chosen.is_empty(), "No monitors found");
    let min_x = chosen.iter().map(|m| m.x).min().unwrap();
    let min_y = chosen.iter().map(|m| m.y).min().unwrap();
    let full_w = chosen.iter().map(|m| (m.x - min_x) as u32 + m.w).max().unwrap();
    let full_h = chosen.iter().map(|m| (m.y - min_y) as u32 + m.h).max().unwrap();
    // OBS (and H.264) allow at most 4096 px per side: shrink a wide desk to fit.
    let scale = (MAX_SIDE / full_w as f64).min(MAX_SIDE / full_h as f64).min(1.0);
    let (w, h) = fit_canvas(full_w, full_h);
    // Canvas FIRST: OBS rescales every scene item when the canvas changes, so
    // items placed before it would end up zoomed and shifted.
    set_canvas(obs, w, h).await?;

    reset_scene(obs).await?;

    for (k, m) in chosen.iter().enumerate() {
        let name = format!("Screen {}", k + 1);
        let settings = if cfg!(windows) {
            json!({ "monitor_id": m.id, "capture_cursor": true })
        } else {
            json!({ "width": m.w, "height": m.h, "color": if k == 0 { 4281545523u32 } else { 4283215696u32 } })
        };
        let id = obs
            .call("CreateInput", json!({
                "sceneName": SCREEN_SCENE, "inputName": name, "inputKind": capture_kind(),
                "inputSettings": settings, "sceneItemEnabled": true,
            }))
            .await
            .with_context(|| format!("could not capture {}", m.name))?["sceneItemId"]
            .clone();
        obs.call("SetSceneItemTransform", json!({
            "sceneName": SCREEN_SCENE, "sceneItemId": id,
            "sceneItemTransform": {
                "positionX": (m.x - min_x) as f64 * scale, "positionY": (m.y - min_y) as f64 * scale,
                "scaleX": scale, "scaleY": scale, "alignment": 5,
            },
        }))
        .await?;
    }
    add_audio(obs, audio_inputs).await?;
    Ok((w, h))
}

/// An empty Screen scene without the capture inputs of an earlier start
/// (the monitor layout or the window may have changed).
async fn reset_scene(obs: &ObsClient) -> Result<()> {
    let scenes = obs.call("GetSceneList", json!({})).await?;
    let exists = scenes["scenes"].as_array().into_iter().flatten().any(|s| s["sceneName"] == SCREEN_SCENE);
    if exists {
        let items = obs.call("GetSceneItemList", json!({ "sceneName": SCREEN_SCENE })).await?;
        for it in items["sceneItems"].as_array().into_iter().flatten() {
            let _ = obs.call("RemoveSceneItem", json!({ "sceneName": SCREEN_SCENE, "sceneItemId": it["sceneItemId"] })).await;
        }
    } else {
        obs.call("CreateScene", json!({ "sceneName": SCREEN_SCENE })).await?;
    }

    // Old monitor inputs from an earlier layout.
    let inputs = obs.call("GetInputList", json!({})).await?;
    for i in inputs["inputs"].as_array().into_iter().flatten() {
        if let Some(n) = i["inputName"].as_str() {
            if n.starts_with("Screen ") {
                let _ = obs.call("RemoveInput", json!({ "inputName": n })).await;
            }
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await; // removal is async
    Ok(())
}

/// The same audio sources as in the game scene.
async fn add_audio(obs: &ObsClient, audio_inputs: &[&str]) -> Result<()> {
    for a in audio_inputs {
        obs.call("CreateSceneItem", json!({ "sceneName": SCREEN_SCENE, "sourceName": a }))
            .await
            .with_context(|| format!("could not add {a} to the screen scene"))?;
    }
    Ok(())
}

/// Even size that fits OBS's 4096 px limit, keeping the aspect ratio.
fn fit_canvas(w: u32, h: u32) -> (u32, u32) {
    let scale = (MAX_SIDE / w as f64).min(MAX_SIDE / h as f64).min(1.0);
    (((w as f64 * scale).round() as u32).max(2) & !1, ((h as f64 * scale).round() as u32).max(2) & !1)
}

/// Screen scene with only the active window (window capture, WGC), canvas =
/// its size. The window is chosen now; it doesn't follow focus later.
async fn prepare_window(obs: &ObsClient, audio_inputs: &[&str]) -> Result<(u32, u32)> {
    let a = crate::games::active_window()
        .context("No window to record: click the window you want, then press the key again")?;
    let (w, h) = fit_canvas(a.size.0, a.size.1);
    set_canvas(obs, w, h).await?;
    reset_scene(obs).await?;
    let settings = if cfg!(windows) {
        // priority 2 (same exe, closest title): browsers change their title with
        // every tab, and OBS matches Chrome-type windows by exact title otherwise.
        json!({ "method": 2, "window": a.window, "priority": 2, "cursor": true, "client_area": true, "capture_audio": false })
    } else {
        json!({ "width": w, "height": h, "color": 4281545523u32 })
    };
    let kind = if cfg!(windows) { "window_capture" } else { "color_source_v3" };
    let id = obs
        .call("CreateInput", json!({
            "sceneName": SCREEN_SCENE, "inputName": "Screen window", "inputKind": kind,
            "inputSettings": settings, "sceneItemEnabled": true,
        }))
        .await
        .context("could not capture the active window")?["sceneItemId"]
        .clone();
    // Bounds: a window that is resized while recording still fits the canvas.
    obs.call("SetSceneItemTransform", json!({
        "sceneName": SCREEN_SCENE, "sceneItemId": id,
        "sceneItemTransform": {
            "positionX": 0.0, "positionY": 0.0, "alignment": 5,
            "boundsType": "OBS_BOUNDS_SCALE_INNER", "boundsAlignment": 0,
            "boundsWidth": w as f64, "boundsHeight": h as f64,
        },
    }))
    .await?;
    add_audio(obs, audio_inputs).await?;
    // No title in the log: it can name tabs or documents, and logs go into reports.
    crate::clog!("screen: active window ({w}x{h})");
    Ok((w, h))
}

pub async fn set_canvas(obs: &ObsClient, w: u32, h: u32) -> Result<()> {
    let cur = obs.call("GetVideoSettings", json!({})).await?;
    if cur["baseWidth"] == w && cur["baseHeight"] == h {
        return Ok(());
    }
    // A video reset can take OBS a while (4K, hardware encoder): wait longer
    // than for other requests, and if it still doesn't answer, check whether
    // the new size arrived anyway before calling it a failure.
    let req = json!({ "baseWidth": w, "baseHeight": h, "outputWidth": w, "outputHeight": h });
    let started = std::time::Instant::now();
    if let Err(e) = obs.call_timeout("SetVideoSettings", req, std::time::Duration::from_secs(30)).await {
        if !format!("{e:#}").contains("did not answer") {
            return Err(e);
        }
        crate::clog!("WARN canvas {w}x{h}: OBS did not answer in 30 s, checking whether it applied");
        let mut applied = false;
        for _ in 0..10 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            if let Ok(cur) = obs.call("GetVideoSettings", json!({})).await {
                if cur["baseWidth"] == w && cur["baseHeight"] == h {
                    applied = true;
                    break;
                }
            }
        }
        anyhow::ensure!(applied, "OBS did not change the video size to {w}x{h} (no answer for 40 s)");
    }
    crate::clog!("canvas {w}x{h} ({} ms)", started.elapsed().as_millis());
    Ok(())
}

pub async fn use_scene(obs: &ObsClient, scene: &str) -> Result<()> {
    obs.call("SetCurrentProgramScene", json!({ "sceneName": scene })).await?;
    Ok(())
}

/// Add the audio inputs that the Screen scene (if any) doesn't have yet.
pub async fn mirror_audio(obs: &ObsClient) -> Result<()> {
    let scenes = obs.call("GetSceneList", json!({})).await?;
    if !scenes["scenes"].as_array().into_iter().flatten().any(|s| s["sceneName"] == SCREEN_SCENE) {
        return Ok(()); // no Screen scene yet: prepare() adds the audio when it makes one
    }
    let items = obs.call("GetSceneItemList", json!({ "sceneName": SCREEN_SCENE })).await?;
    let have: Vec<&str> = items["sceneItems"].as_array().into_iter().flatten().filter_map(|i| i["sourceName"].as_str()).collect();
    for a in audio_inputs(obs).await? {
        if !have.contains(&a.as_str()) {
            obs.call("CreateSceneItem", json!({ "sceneName": SCREEN_SCENE, "sourceName": a }))
                .await
                .with_context(|| format!("could not add {a} to the screen scene"))?;
        }
    }
    Ok(())
}

/// Audio inputs that currently exist (to mirror them into the Screen scene).
pub async fn audio_inputs(obs: &ObsClient) -> Result<Vec<String>> {
    let names = [setup::GAME_AUDIO, setup::DISCORD, setup::MIC, setup::APP_INPUTS[0], setup::APP_INPUTS[1]];
    let list = obs.call("GetInputList", json!({})).await.context("could not list the audio sources")?;
    Ok(list["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["inputName"].as_str())
        .filter(|n| names.contains(n) || n.starts_with(crate::soundapps::PREFIX))
        .map(String::from)
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn geometry() {
        assert_eq!(super::parse_geometry("DELL U3419W: 3440x1440 @ 0,0 (Primary Monitor)"), Some((0, 0, 3440, 1440)));
        assert_eq!(super::parse_geometry("Generic PnP Monitor: 1920x1080 @ -1920,180"), Some((-1920, 180, 1920, 1080)));
        assert_eq!(super::parse_geometry("weird"), None);
    }

    fn mon(id: &str, x: i32, w: u32, primary: bool) -> super::Monitor {
        super::Monitor { id: id.into(), name: id.into(), x, y: 0, w, h: 1440, primary }
    }

    #[test]
    fn focused_screen() {
        let ms = [mon("a", 0, 3440, true), mon("b", 3440, 2560, false)];
        let ids = |v: Vec<&super::Monitor>| v.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(super::pick(&ms, super::FOCUSED, Some((3440, 0, 2560, 1440)))), ["b"]);
        // Unknown screen or no active window: the main screen.
        assert_eq!(ids(super::pick(&ms, super::FOCUSED, Some((9, 9, 9, 9)))), ["a"]);
        assert_eq!(ids(super::pick(&ms, super::FOCUSED, None)), ["a"]);
    }

    #[test]
    fn canvas_fits_obs() {
        assert_eq!(super::fit_canvas(1601, 901), (1600, 900));
        assert_eq!(super::fit_canvas(8192, 1440), (4096, 720));
    }
}
