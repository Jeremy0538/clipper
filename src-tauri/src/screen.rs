//! Screen mode: a second OBS scene that shows one monitor or all of them.
//! Used for plain screen recordings and for a clip buffer without a game.
//!
//! Since 0.5.12 the canvas never changes: the screen is fitted into the game
//! canvas (black bars when the shape differs). Switching between game and
//! screen is only a scene change, so a running clip buffer keeps going.
//! "Screen I'm using" has a capture per monitor and shows the one with the
//! active window (`follow`).
#![cfg_attr(not(windows), allow(dead_code))] // OBS and Windows only

use crate::obs::{setup, ws::ObsClient};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::json;

// English here (they are compared); `modes::shown` translates them.
pub const SCREEN_GONE: &str = crate::i18n::k("The screen chosen in Settings is not connected; choose another one");
pub const NO_MONITORS: &str = crate::i18n::k("No monitors found");

pub const SCREEN_SCENE: &str = "Screen";
pub const ALL: &str = "all";
pub const PRIMARY: &str = "primary";
/// The screen the active window is on, picked when recording/clipping starts.
pub const FOCUSED: &str = "focused";
/// Only the active window (window capture); follows the window in use (`follow`).
pub const WINDOW: &str = "window";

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
    #[cfg(not(windows))]
    {
        let _ = obs;
        let all = tokio::task::spawn_blocking(crate::hypr::screens).await?;
        let main = crate::hypr::pick(&all, PRIMARY);
        return Ok(all.into_iter().map(|s| Monitor {
            primary: main.as_ref() == Some(&s.name),
            name: format!("{} ({}): {}x{} @ {},{}", s.about, s.name, s.w, s.h, s.x, s.y),
            id: s.name, x: s.x, y: s.y, w: s.w, h: s.h,
        }).collect());
    }
    #[cfg(windows)]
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

/// Monitors shown by "Screen I'm using": scene item id + geometry per monitor,
/// the one shown now, and a switch waiting to be sure (no flicker on a quick Alt+Tab).
struct Follow {
    items: Vec<(i64, (i32, i32, u32, u32))>,
    shown: usize,
    pending: Option<(usize, std::time::Instant)>,
}
static FOLLOW: std::sync::Mutex<Option<Follow>> = std::sync::Mutex::new(None);
/// "Active window only": the window captured now ("" = none yet) and a switch
/// waiting to be sure. The automatic modes build the scene at any moment
/// (Clipper start, a game closing), so the capture follows the window in use.
struct WinFollow {
    window: String,
    pending: Option<(String, std::time::Instant)>,
}
static WIN_FOLLOW: std::sync::Mutex<Option<WinFollow>> = std::sync::Mutex::new(None);
const WINDOW_INPUT: &str = "Screen window";
/// How long the active window must stay on another screen before the capture follows.
const FOLLOW_AFTER: std::time::Duration = std::time::Duration::from_millis(900);

/// Fit a `w`×`h` picture into the canvas, centred: (scale, x, y).
fn fit_into(w: u32, h: u32, cw: u32, ch: u32) -> (f64, f64, f64) {
    let scale = (cw as f64 / w as f64).min(ch as f64 / h as f64);
    (scale, (cw as f64 - w as f64 * scale) / 2.0, (ch as f64 - h as f64 * scale) / 2.0)
}

/// Build the Screen scene for `choice`, fitted into the current canvas
/// `cw`×`ch` (the game canvas; it is never changed here).
pub async fn prepare(obs: &ObsClient, choice: &str, audio_inputs: &[&str], (cw, ch): (u32, u32)) -> Result<()> {
    if choice == WINDOW {
        return prepare_window(obs, audio_inputs, (cw, ch)).await;
    }
    let monitors = list_monitors(obs).await?;
    if choice == FOCUSED && !monitors.is_empty() {
        return prepare_follow(obs, &monitors, audio_inputs, (cw, ch)).await;
    }
    let mut chosen = pick(&monitors, choice, None);
    if chosen.is_empty() {
        // A screen picked by hand that is gone: never record another one instead.
        anyhow::ensure!(choice == ALL || choice == PRIMARY || choice == FOCUSED,
            SCREEN_GONE);
        chosen = monitors.iter().take(1).collect();
    }
    anyhow::ensure!(!chosen.is_empty(), NO_MONITORS);
    let min_x = chosen.iter().map(|m| m.x).min().unwrap();
    let min_y = chosen.iter().map(|m| m.y).min().unwrap();
    let full_w = chosen.iter().map(|m| (m.x - min_x) as u32 + m.w).max().unwrap();
    let full_h = chosen.iter().map(|m| (m.y - min_y) as u32 + m.h).max().unwrap();
    // All screens together are scaled down into the canvas as one picture.
    let (scale, ox, oy) = fit_into(full_w, full_h, cw, ch);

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
                "positionX": ox + (m.x - min_x) as f64 * scale, "positionY": oy + (m.y - min_y) as f64 * scale,
                "scaleX": scale, "scaleY": scale, "alignment": 5,
            },
        }))
        .await?;
    }
    add_audio(obs, audio_inputs).await?;
    crate::clog!("screen: {} screen(s) in {cw}x{ch}", chosen.len());
    Ok(())
}

/// "Screen I'm using": one capture per monitor, each fitted into the canvas;
/// only the one with the active window is visible. `follow` switches later.
async fn prepare_follow(obs: &ObsClient, monitors: &[Monitor], audio_inputs: &[&str], (cw, ch): (u32, u32)) -> Result<()> {
    reset_scene(obs).await?;
    let active = crate::games::active_window().map(|a| a.monitor);
    let shown = monitors.iter().position(|m| Some((m.x, m.y, m.w, m.h)) == active)
        .or_else(|| monitors.iter().position(|m| m.primary))
        .unwrap_or(0);
    let mut items = vec![];
    for (k, m) in monitors.iter().enumerate() {
        let settings = if cfg!(windows) {
            json!({ "monitor_id": m.id, "capture_cursor": true })
        } else {
            json!({ "width": m.w, "height": m.h, "color": if k == 0 { 4281545523u32 } else { 4283215696u32 } })
        };
        let id = obs
            .call("CreateInput", json!({
                "sceneName": SCREEN_SCENE, "inputName": format!("Screen {}", k + 1), "inputKind": capture_kind(),
                "inputSettings": settings, "sceneItemEnabled": k == shown,
            }))
            .await
            .with_context(|| format!("could not capture {}", m.name))?["sceneItemId"]
            .as_i64()
            .context("OBS gave no scene item id")?;
        let (scale, x, y) = fit_into(m.w, m.h, cw, ch);
        obs.call("SetSceneItemTransform", json!({
            "sceneName": SCREEN_SCENE, "sceneItemId": id,
            "sceneItemTransform": { "positionX": x, "positionY": y, "scaleX": scale, "scaleY": scale, "alignment": 5 },
        }))
        .await?;
        items.push((id, (m.x, m.y, m.w, m.h)));
    }
    add_audio(obs, audio_inputs).await?;
    crate::clog!("screen: follows the active window ({} screens, showing {})", items.len(), shown + 1);
    *FOLLOW.lock().unwrap() = Some(Follow { items, shown, pending: None });
    Ok(())
}

/// Show the screen with the active window, once it has stayed there for
/// FOLLOW_AFTER. Called often while in screen mode; does nothing for the
/// other screen choices.
pub async fn follow(obs: &ObsClient) -> Result<()> {
    follow_window(obs).await?;
    let Some(active) = crate::games::active_window().map(|a| a.monitor) else { return Ok(()) };
    let switch = {
        let mut f = FOLLOW.lock().unwrap();
        let Some(f) = f.as_mut() else { return Ok(()) };
        let Some(want) = f.items.iter().position(|(_, g)| *g == active) else { return Ok(()) };
        if want == f.shown {
            f.pending = None;
            None
        } else {
            match f.pending {
                Some((p, since)) if p == want && since.elapsed() >= FOLLOW_AFTER => {
                    let old = f.shown;
                    f.shown = want;
                    f.pending = None;
                    Some((f.items[want].0, f.items[old].0, want, old, since))
                }
                Some((p, _)) if p == want => None,
                _ => {
                    f.pending = Some((want, std::time::Instant::now()));
                    None
                }
            }
        }
    };
    if let Some((on, off, idx, old, since)) = switch {
        // New one on first: never a black frame in between.
        let r = async {
            obs.call("SetSceneItemEnabled", json!({ "sceneName": SCREEN_SCENE, "sceneItemId": on, "sceneItemEnabled": true })).await?;
            obs.call("SetSceneItemEnabled", json!({ "sceneName": SCREEN_SCENE, "sceneItemId": off, "sceneItemEnabled": false })).await
        }.await;
        if let Err(e) = r {
            // Not switched (or only half): the next tick tries both calls again.
            // The old timer stays, so that is right away, not after FOLLOW_AFTER again.
            if let Some(f) = FOLLOW.lock().unwrap().as_mut() {
                if f.shown == idx {
                    f.shown = old;
                    f.pending = Some((idx, since));
                }
            }
            return Err(e);
        }
        crate::clog!("screen: now showing screen {}", idx + 1);
    }
    Ok(())
}

/// "Active window only": point the capture at the window in use once it has
/// been in front for FOLLOW_AFTER (Clipper itself is never picked).
async fn follow_window(obs: &ObsClient) -> Result<()> {
    if WIN_FOLLOW.lock().unwrap().is_none() {
        return Ok(());
    }
    let Some(active) = crate::games::active_window().map(|a| a.window) else { return Ok(()) };
    let switch = {
        let mut f = WIN_FOLLOW.lock().unwrap();
        let Some(f) = f.as_mut() else { return Ok(()) };
        if active == f.window {
            f.pending = None;
            None
        } else {
            match &f.pending {
                Some((p, since)) if *p == active && (since.elapsed() >= FOLLOW_AFTER || f.window.is_empty()) => {
                    let since = *since;
                    f.pending = None;
                    Some(since)
                }
                Some((p, _)) if *p == active => None,
                _ => {
                    f.pending = Some((active.clone(), std::time::Instant::now()));
                    None
                }
            }
        }
    };
    if let Some(since) = switch {
        if cfg!(windows) {
            let r = obs.call("SetInputSettings", json!({ "inputName": WINDOW_INPUT, "inputSettings": { "window": active } })).await;
            if let Err(e) = r {
                // The old timer stays, so the next tick tries again right away.
                if let Some(f) = WIN_FOLLOW.lock().unwrap().as_mut() {
                    f.pending = Some((active.clone(), since));
                }
                return Err(e);
            }
        }
        // Only once OBS took it: a failed call is tried again on the next tick.
        if let Some(f) = WIN_FOLLOW.lock().unwrap().as_mut() {
            f.window = active.clone();
        }
        // No title in the log (reports).
        crate::clog!("screen: now capturing another window");
    }
    Ok(())
}

/// An empty Screen scene without the capture inputs of an earlier start
/// (the monitor layout or the window may have changed).
async fn reset_scene(obs: &ObsClient) -> Result<()> {
    *FOLLOW.lock().unwrap() = None;
    *WIN_FOLLOW.lock().unwrap() = None;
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

/// The same audio sources as in the game scene. A source that went away in the
/// meantime ("Sound: <exe>" sources come and go) is skipped: before 0.6.7 it stopped
/// the whole list, so the screen scene had no Discord or app sound at all (silent in
/// clips, empty level bars).
async fn add_audio(obs: &ObsClient, audio_inputs: &[&str]) -> Result<()> {
    for a in audio_inputs {
        add_to_screen(obs, a).await;
    }
    Ok(())
}

async fn add_to_screen(obs: &ObsClient, a: &str) {
    if let Err(e) = obs.call("CreateSceneItem", json!({ "sceneName": SCREEN_SCENE, "sourceName": a })).await {
        crate::clog!("screen: could not add {a}: {e:#}");
    }
}

/// Screen scene with only the active window (window capture, WGC), fitted
/// into the canvas. `follow` moves the capture to another window once that
/// one is in use; with no window in front yet (Clipper starting at login)
/// the capture starts empty and follow fills it in.
async fn prepare_window(obs: &ObsClient, audio_inputs: &[&str], (w, h): (u32, u32)) -> Result<()> {
    let a = crate::games::active_window();
    reset_scene(obs).await?;
    let window = a.as_ref().map(|a| a.window.clone()).unwrap_or_default();
    let settings = if cfg!(windows) {
        // priority 2 (same exe, closest title): browsers change their title with
        // every tab, and OBS matches Chrome-type windows by exact title otherwise.
        json!({ "method": 2, "window": window, "priority": 2, "cursor": true, "client_area": true, "capture_audio": false })
    } else {
        json!({ "width": w, "height": h, "color": 4281545523u32 })
    };
    let kind = if cfg!(windows) { "window_capture" } else { "color_source_v3" };
    let id = obs
        .call("CreateInput", json!({
            "sceneName": SCREEN_SCENE, "inputName": WINDOW_INPUT, "inputKind": kind,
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
    match &a {
        Some(a) => crate::clog!("screen: active window ({}x{} in {w}x{h})", a.size.0, a.size.1),
        None => crate::clog!("screen: active window (none in front yet; follows the next one)"),
    }
    *WIN_FOLLOW.lock().unwrap() = Some(WinFollow { window, pending: None });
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
            add_to_screen(obs, &a).await;
        }
    }
    Ok(())
}

/// Audio inputs that currently exist (to mirror them into the Screen scene), except
/// ones OBS kept after removing them.
pub async fn audio_inputs(obs: &ObsClient) -> Result<Vec<String>> {
    let names = [setup::GAME_AUDIO, setup::DISCORD, setup::MIC, setup::APP_INPUTS[0], setup::APP_INPUTS[1]];
    let list = obs.call("GetInputList", json!({})).await.context("could not list the audio sources")?;
    Ok(list["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["inputName"].as_str())
        .filter(|n| names.contains(n) || n.starts_with(crate::soundapps::PREFIX))
        // A source OBS kept after removing it must not come back into a scene.
        .filter(|n| !crate::soundapps::is_stuck(n))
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
    fn screens_fit_into_the_game_canvas() {
        // Same shape: fills it.
        assert_eq!(super::fit_into(2560, 1440, 1920, 1080), (0.75, 0.0, 0.0));
        // Ultrawide in 16:9: bars above and below.
        let (s, x, y) = super::fit_into(3440, 1440, 1920, 1080);
        assert!((s - 1920.0 / 3440.0).abs() < 1e-9 && x == 0.0 && (y - (1080.0 - 1440.0 * s) / 2.0).abs() < 1e-9);
        // Two screens side by side: bars too, centred.
        let (s, x, y) = super::fit_into(6000, 1440, 1920, 1080);
        assert!(s == 0.32 && x == 0.0 && y > 300.0);
    }
}
