//! Game mode vs screen mode, and recording.
//!
//! Game mode: the "Clipper" scene (game capture). Screen mode: the "Screen"
//! scene (chosen monitor(s) or window). Both use the same canvas (the game
//! canvas, since 0.5.12), so switching is only a scene change and a running
//! clip buffer or recording keeps going through it.

use crate::{clog, obs::config::SCENE, screen, set_status, settings::ClipMode, AppState};
use serde_json::json;
use std::{sync::atomic::Ordering, time::Duration};
use tauri::{AppHandle, Manager};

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
    let canvas = {
        let s = st.obs.settings.lock().unwrap();
        (s.width, s.height)
    };
    let audio = screen::audio_inputs(obs).await.map_err(|e| format!("{e:#}"))?;
    let audio: Vec<&str> = audio.iter().map(String::as_str).collect();
    screen::prepare(obs, &choice, &audio, canvas).await.map_err(|e| format!("{e:#}"))?;
    screen::use_scene(obs, screen::SCREEN_SCENE).await.map_err(|e| format!("{e:#}"))?;
    st.screen.store(true, Ordering::SeqCst);
    clog!("screen mode ({choice})");
    set_status(app, |s| s.screen = true).await;
    Ok(())
}

/// Build the Screen scene again with the current choice (Settings changed
/// while the screen is shown). A running buffer keeps going.
pub async fn refresh_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if !st.screen.load(Ordering::SeqCst) {
        return Ok(());
    }
    let choice = st.user.lock().await.screen_monitor.clone();
    let canvas = {
        let s = st.obs.settings.lock().unwrap();
        (s.width, s.height)
    };
    let obs = &st.obs.client;
    let audio = screen::audio_inputs(obs).await.map_err(|e| format!("{e:#}"))?;
    let audio: Vec<&str> = audio.iter().map(String::as_str).collect();
    screen::prepare(obs, &choice, &audio, canvas).await.map_err(|e| format!("{e:#}"))
}

pub async fn leave_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if !st.screen.load(Ordering::SeqCst) {
        return Ok(());
    }
    let obs = &st.obs.client;
    // Let the game detector retarget the captures.
    st.obs_session.fetch_add(1, Ordering::SeqCst);
    screen::use_scene(obs, SCENE).await.map_err(|e| format!("{e:#}"))?;
    st.screen.store(false, Ordering::SeqCst);
    clog!("game mode");
    set_status(app, |s| s.screen = false).await;
    Ok(())
}

/// Follow the active window to another screen while the screen is clipped or
/// recorded ("Screen I'm using"). Runs for the whole session.
pub fn spawn_follow(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let st = app.state::<AppState>();
            if !st.screen.load(Ordering::SeqCst) {
                continue;
            }
            if let Err(e) = screen::follow(&st.obs.client).await {
                clog!("screen follow: {e:#}");
            }
        }
    });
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
    // One message that says what happens now; the buffer's own toast is skipped after it.
    let (mode, key) = { let u = st.user.lock().await; (u.mode(), u.hotkey.label()) };
    let (game, buffer) = { let s = st.status.lock().await; (s.game.clone(), s.buffer) };
    // Only when the buffer is about to start or stop: its own toast is then skipped.
    let follows = if on { mode != ClipMode::Manual && (mode != ClipMode::Games || game.is_some()) } else { buffer };
    let detail = if on {
        match (mode, game) {
            (ClipMode::Manual, _) => "Press Start clipping".to_string(),
            (ClipMode::Screen, _) | (ClipMode::GamesScreen, None) => format!("Clipping desktop · {key} saves"),
            (_, Some(g)) => format!("Clipping {g} · {key} saves"),
            (ClipMode::Games, None) => "Waiting for a game".to_string(),
        }
    } else {
        String::new()
    };
    if follows {
        crate::notify::mark_lead();
    }
    crate::notify::info(app, if on { "Clipper on" } else { "Clipper off" }, detail);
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
    // Same canvas for both scenes: switching never needs clipping to stop.
    if st.status.lock().await.game.is_none() {
        enter_screen(app).await?;
    } else if st.screen.load(Ordering::SeqCst) {
        // A game runs but OBS still shows the screen: back to the game first,
        // or the recording would be of the screen, filed under the game.
        leave_screen(app).await?;
    }
    // Clipping: the buffer up to now goes in front of the recording.
    let buffer = st.status.lock().await.buffer;
    if buffer {
        *st.rec_lead.lock().unwrap() = crate::RecLead::Waiting;
        if let Err(e) = obs.call("SaveReplayBuffer", json!({})).await {
            clog!("recording: could not save the buffer first: {e}");
            *st.rec_lead.lock().unwrap() = crate::RecLead::None;
        }
    }
    if let Err(e) = obs.call("StartRecord", json!({})).await {
        // A buffer already on its way becomes a normal clip.
        let mut lead = st.rec_lead.lock().unwrap();
        if let crate::RecLead::Waiting = *lead {
            *lead = crate::RecLead::None;
        }
        return Err(e.to_string());
    }
    Ok(())
}

/// The game closed while the mode keeps clipping (Games + screen, Manual):
/// the buffer goes on with the screen without stopping, so a clip saved just
/// after still has the end of the game.
pub async fn game_closed_keep_clipping(app: &AppHandle) -> Result<(), String> {
    enter_screen(app).await?;
    clog!("game closed: clipping goes on with the screen (buffer kept)");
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
    // A running screen buffer simply goes on with the game.
    leave_screen(app).await.is_ok()
}
