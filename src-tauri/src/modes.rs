//! Game mode vs screen mode, and recording.
//!
//! Game mode: the "Clipper" scene (game capture), canvas = primary monitor.
//! Screen mode: the "Screen" scene (chosen monitor(s)), canvas = their size.
//! The canvas can only change while nothing is being written, so mode switches
//! wait for clipping/recording to stop first.

use crate::{clog, obs::config::SCENE, screen, set_status, settings::ClipMode, AppState};
use serde_json::json;
use std::{sync::atomic::Ordering, time::Duration};
use tauri::{AppHandle, Manager};

async fn outputs_idle(app: &AppHandle) -> bool {
    let obs = &app.state::<AppState>().obs.client;
    for _ in 0..50 {
        // No answer is not "idle": only OBS saying outputActive: false counts.
        let rb = obs.call("GetReplayBufferStatus", json!({})).await.map(|v| v["outputActive"] != false).unwrap_or(true);
        let rec = obs.call("GetRecordStatus", json!({})).await.map(|v| v["outputActive"] != false).unwrap_or(true);
        if !rb && !rec {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

pub async fn enter_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if st.screen.load(Ordering::SeqCst) {
        // Prepared earlier but no output uses it (a start that OBS refused):
        // build it again, the active window or screen may have changed.
        let s = st.status.lock().await.clone();
        if s.buffer || s.recording {
            return Ok(());
        }
    }
    let obs = &st.obs.client;
    let choice = st.user.lock().await.screen_monitor.clone();
    if !outputs_idle(app).await {
        return Err("Stop clipping first".into());
    }
    let audio = screen::audio_inputs(obs).await.map_err(|e| format!("{e:#}"))?;
    let audio: Vec<&str> = audio.iter().map(String::as_str).collect();
    // prepare() changes the canvas first: on any failure put it and the game
    // scene back, or game clips would come out at the screen's size.
    let restore = || async {
        let (gw, gh) = {
            let s = st.obs.settings.lock().unwrap();
            (s.width, s.height)
        };
        let _ = screen::set_canvas(obs, gw, gh).await;
        if let Err(e) = st.obs.apply_audio().await {
            clog!("refit game scene: {e:#}");
        }
    };
    let (w, h) = match screen::prepare(obs, &choice, &audio).await {
        Ok(v) => v,
        Err(e) => {
            restore().await;
            return Err(format!("{e:#}"));
        }
    };
    if let Err(e) = screen::use_scene(obs, screen::SCREEN_SCENE).await {
        restore().await;
        return Err(format!("{e:#}"));
    }
    st.screen.store(true, Ordering::SeqCst);
    clog!("screen mode ({choice}, {w}x{h})");
    set_status(app, |s| s.screen = true).await;
    Ok(())
}

pub async fn leave_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if !st.screen.load(Ordering::SeqCst) {
        return Ok(());
    }
    let obs = &st.obs.client;
    if !outputs_idle(app).await {
        return Err("Still writing a clip or recording".into());
    }
    let (w, h) = {
        let s = st.obs.settings.lock().unwrap();
        (s.width, s.height)
    };
    screen::set_canvas(obs, w, h).await.map_err(|e| format!("{e:#}"))?;
    // The canvas changes rescaled the game scene too: put it back in place.
    if let Err(e) = st.obs.apply_audio().await {
        clog!("refit game scene: {e:#}");
    }
    // Let the game detector retarget the captures (cheap, and safe after a canvas change).
    st.obs_session.fetch_add(1, Ordering::SeqCst);
    screen::use_scene(obs, SCENE).await.map_err(|e| format!("{e:#}"))?;
    st.screen.store(false, Ordering::SeqCst);
    clog!("game mode");
    set_status(app, |s| s.screen = false).await;
    Ok(())
}

/// "Start clipping" by hand: with a game running that's the game (unless the
/// mode is "Always screen"), otherwise the screen.
pub async fn start_clipping(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let (enabled, mode) = { let u = st.user.lock().await; (u.clipping_enabled, u.mode()) };
    if !enabled {
        return Err("Clipping is turned off. Turn it on first.".into());
    }
    st.user_stopped.store(false, Ordering::SeqCst);
    if mode == ClipMode::Screen || st.status.lock().await.game.is_none() {
        enter_screen(app).await?;
    }
    st.obs.client.call("StartReplayBuffer", json!({})).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// "Stop clipping" by hand: stays stopped until Start clipping, the next game
/// (in the game modes), the main switch or a mode change.
pub async fn stop_clipping(app: &AppHandle) -> Result<(), String> {
    app.state::<AppState>().user_stopped.store(true, Ordering::SeqCst);
    stop_buffer(app).await
}

/// Stop the buffer and go back to game mode (the canvas of the game scene).
pub async fn stop_buffer(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    // Back to game mode even when the stop fails (the buffer had already
    // stopped): otherwise OBS stays in screen mode with a screen-sized canvas.
    let r = st.obs.client.call("StopReplayBuffer", json!({})).await.map_err(|e| e.to_string());
    if !st.status.lock().await.recording {
        let _ = leave_screen(app).await;
    }
    r.map(|_| ())
}

/// The modes that clip the screen by themselves start it here.
pub async fn start_screen_buffer(app: &AppHandle) -> Result<(), String> {
    enter_screen(app).await?;
    app.state::<AppState>().obs.client.call("StartReplayBuffer", json!({})).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// The main switch. Off stops the buffer and keeps it from starting (by hand,
/// by key or by itself); on lets the mode decide again.
pub async fn set_clipping_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    let st = app.state::<AppState>();
    {
        let mut u = st.user.lock().await;
        u.clipping_enabled = on;
        u.save(&st.settings_file).map_err(|e| e.to_string())?;
    }
    st.user_stopped.store(false, Ordering::SeqCst);
    set_status(app, |s| s.clipping_enabled = on).await;
    clog!("clipping {}", if on { "turned on" } else { "turned off" });
    crate::notify::info(app, if on { "Clipping turned on" } else { "Clipping turned off" },
        if on { "" } else { "Nothing is recorded until you turn it on again" });
    if !on && st.status.lock().await.buffer {
        stop_buffer(app).await?;
    }
    Ok(())
}

/// A new mode: a running buffer that the new mode wouldn't run stops; the
/// detector starts whatever the new mode wants on its next scan.
pub async fn set_clip_mode(app: &AppHandle, mode: ClipMode) -> Result<(), String> {
    let st = app.state::<AppState>();
    {
        let mut u = st.user.lock().await;
        u.clip_mode = Some(mode);
        u.save(&st.settings_file).map_err(|e| e.to_string())?;
    }
    st.user_stopped.store(false, Ordering::SeqCst);
    clog!("clip mode: {mode:?}");
    let (buffer, screen, game) = { let s = st.status.lock().await; (s.buffer, st.screen.load(Ordering::SeqCst), s.game.is_some()) };
    let wrong = match mode {
        ClipMode::Screen => buffer && !screen,            // a game buffer: the screen takes over
        ClipMode::Games => buffer && screen && !game,     // games only: no screen clipping
        ClipMode::GamesScreen | ClipMode::Manual => false,
    };
    if wrong {
        stop_buffer(app).await?;
    }
    Ok(())
}

/// Start or stop a normal recording: of the game when one runs, else the screen.
pub async fn toggle_recording(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let obs = &st.obs.client;
    if st.status.lock().await.recording {
        obs.call("StopRecord", json!({})).await.map_err(|e| e.to_string())?;
        return Ok(());
    }
    if st.status.lock().await.game.is_none() {
        let clipping = st.status.lock().await.buffer;
        if clipping && !st.screen.load(Ordering::SeqCst) {
            return Err("Stop clipping first".into());
        }
        enter_screen(app).await?;
    } else if st.screen.load(Ordering::SeqCst) {
        // A game runs but OBS still shows the screen: back to the game first,
        // or the recording would be of the screen, filed under the game.
        if st.status.lock().await.buffer {
            return Err("Stop clipping first".into());
        }
        leave_screen(app).await?;
    }
    obs.call("StartRecord", json!({})).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// The game closed while clipping that the user turned on (auto-clipping off):
/// clipping stays on and goes on with the screen.
pub async fn game_closed_keep_clipping(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let obs = &st.obs.client;
    obs.call("StopReplayBuffer", json!({})).await.map_err(|e| e.to_string())?;
    enter_screen(app).await?; // waits until the buffer has stopped
    obs.call("StartReplayBuffer", json!({})).await.map_err(|e| e.to_string())?;
    clog!("game closed: clipping goes on with the screen (auto-clipping is off)");
    Ok(())
}

/// A game started: hand OBS back to the game unless a recording is running.
/// Returns false when the game buffer must not start now.
pub async fn game_started(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    if !st.screen.load(Ordering::SeqCst) {
        return true;
    }
    if st.status.lock().await.recording {
        return false; // don't cut a screen recording short
    }
    if st.status.lock().await.buffer {
        let _ = st.obs.client.call("StopReplayBuffer", json!({})).await;
    }
    leave_screen(app).await.is_ok()
}
