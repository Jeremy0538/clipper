//! Game mode vs screen mode, and recording.
//!
//! Game mode: the "Clipper" scene (game capture). Screen mode: the "Screen"
//! scene (chosen monitor(s) or window). Both use the same canvas (the game
//! canvas, since 0.5.12), so switching is only a scene change and a running
//! clip buffer or recording keeps going through it.

#[cfg(windows)]
use crate::{obs::config::SCENE, screen};
use crate::{clog, set_status, settings::ClipMode, AppState};
use std::sync::atomic::Ordering;
#[cfg(windows)]
use std::time::Duration;
use tauri::{AppHandle, Manager};

#[cfg(windows)]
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
#[cfg(windows)]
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

#[cfg(windows)]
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

/// Linux: gsr records one screen. The choice counts when the buffer starts; a
/// buffer that runs stays on the screen it is on.
#[cfg(not(windows))]
pub async fn enter_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let s = st.status.lock().await.clone();
    let choice = st.user.lock().await.screen_monitor.clone();
    st.obs.set_target(crate::obs::linux::Target::Screen(choice.clone()));
    if !st.screen.swap(true, Ordering::SeqCst) {
        clog!("screen mode ({choice}{})", if s.buffer || s.recording { ", same recording" } else { "" });
        set_status(app, |s| s.screen = true).await;
    }
    Ok(())
}

/// Another screen chosen while the screen is clipped: the buffer starts again there.
#[cfg(not(windows))]
pub async fn refresh_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if !st.screen.load(Ordering::SeqCst) {
        return Ok(());
    }
    let choice = st.user.lock().await.screen_monitor.clone();
    st.obs.set_target(crate::obs::linux::Target::Screen(choice));
    st.obs.gsr_setup().map_err(|e| format!("{e:#}"))?; // the screen is there
    move_to_target(app).await;
    Ok(())
}

#[cfg(not(windows))]
pub async fn leave_screen(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if st.screen.swap(false, Ordering::SeqCst) {
        st.obs_session.fetch_add(1, Ordering::SeqCst); // the detector points at the game again
        clog!("game mode");
        set_status(app, |s| s.screen = false).await;
    }
    Ok(())
}

/// Follow the active window to another screen while the screen is clipped or
/// recorded ("Screen I'm using"). Runs for the whole session.
pub fn spawn_follow(app: AppHandle) {
    #[cfg(not(windows))]
    let _ = app;
    #[cfg(windows)]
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
    let (enabled, mode) = { let u = st.user.lock().await; (u.clipping_on(), u.mode()) };
    if !enabled {
        return Err(crate::i18n::t("Clipping is turned off. Turn it on first."));
    }
    st.user_stopped.store(false, Ordering::SeqCst);
    st.game_skipped.store(false, Ordering::SeqCst);
    if mode == ClipMode::Screen || st.status.lock().await.game.is_none() {
        enter_screen(app).await?;
    }
    start_replay_buffer(app).await
}

/// StartReplayBuffer, with the same GPU → CPU fallback as a game start: a
/// refused start is usually the GPU encoder (old driver, unsupported card).
/// After the fallback OBS restarts on x264 and the caller's mode starts the
/// buffer again (the automatic modes by themselves, Manual by Start clipping).
pub async fn start_replay_buffer(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let Err(e) = crate::recorder::start_buffer(&st.obs).await else {
        st.obs.buffer_started();
        return Ok(());
    };
    let msg = format!("{e:#}");
    if retry_later(&msg) {
        return Err(msg);
    }
    let running = crate::recorder::buffer_active(&st.obs).await.unwrap_or(false);
    if running {
        return Ok(()); // started at the same moment elsewhere ("already active")
    }
    clog!("buffer start failed: {msg}");
    // A deleted clips folder is not a broken GPU encoder: fix it and try again.
    match st.obs.ensure_incoming() {
        crate::obs::Incoming::Recreated => {
            if crate::recorder::start_buffer(&st.obs).await.is_ok() {
                st.obs.buffer_started();
                return Ok(());
            }
        }
        crate::obs::Incoming::Unavailable => {
            return Err(crate::i18n::t("Clipper can't reach the clips folder (an unplugged drive?). Check it in Settings → Storage."));
        }
        crate::obs::Incoming::There => {}
    }
    // HDR first: an AV1 encoder that won't start falls back to normal clips, not to the CPU.
    if st.obs.fall_back_to_sdr() {
        crate::notify::info(app, crate::i18n::k("HDR clips are off"), crate::i18n::t("Your graphics card couldn't record AV1, so clips are recorded normally"));
        return Err(HDR_FALLBACK.into());
    }
    // gsr says what is wrong: only a failing encoder is a reason for the CPU.
    let encoder = cfg!(windows) || { let m = msg.to_lowercase(); m.contains("encod") || m.contains("codec") };
    if encoder && st.obs.fall_back_to_cpu() {
        crate::notify::info(app, crate::i18n::k("Using CPU encoding"), crate::i18n::t("GPU encoder didn't start"));
        return Err(CPU_FALLBACK.into());
    }
    Err(msg)
}

/// The error of a start that switched to CPU encoding (OBS restarts): not a
/// failure to report, the start is tried again once OBS is back.
pub const CPU_FALLBACK: &str = crate::i18n::k("The GPU encoder didn't start, so Clipper switched to CPU encoding. Start clipping again in a moment.");
/// The same for HDR clips: the AV1 encoder didn't start, OBS restarts with H.264.
pub const HDR_FALLBACK: &str = crate::i18n::k("Your graphics card couldn't record HDR (AV1), so Clipper turned HDR clips off. Start clipping again in a moment.");
/// A start that failed only because Clipper switched encoders (OBS restarts and the start is tried again).
pub fn is_fallback(e: &str) -> bool {
    e == CPU_FALLBACK || e == HDR_FALLBACK
}

/// OBS isn't ready to answer (still starting, code 207 = "not ready") or is gone: nothing is wrong
/// with the encoder, and the same start works a moment later.
pub fn retry_later(e: &str) -> bool {
    ["not connected", "did not answer", "connection closed", "(code 207)"].iter().any(|s| e.contains(s))
}

/// A failed start or recording as the user reads it: in their language, without OBS's own words
/// for "not ready yet".
pub fn shown(e: &str) -> String {
    if retry_later(e) && e != crate::screen::SCREEN_GONE {
        clog!("shown as not ready: {e}");
        return crate::i18n::t("The recorder isn't ready yet. Try again in a moment.");
    }
    crate::i18n::t(e)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_recorder_that_is_not_ready_is_tried_again() {
        // A tester's log, 2026-11-13: this turned clipping off and the GPU encoder too.
        assert!(super::retry_later("StartReplayBuffer failed (code 207): OBS is not ready to perform the request."));
        assert!(super::retry_later("OBS is not connected") && super::retry_later("StartReplayBuffer: OBS did not answer"));
        assert!(!super::retry_later("StartReplayBuffer failed (code 702): "));
        assert!(!super::retry_later(super::CPU_FALLBACK));
        assert_eq!(super::shown(crate::screen::SCREEN_GONE), crate::screen::SCREEN_GONE);
    }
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
    let r = crate::recorder::stop_buffer(&st.obs).await.map_err(|e| e.to_string());
    if !st.status.lock().await.recording {
        let _ = leave_screen(app).await;
    }
    r.map(|_| ())
}

/// The recorder was told to stop the buffer and isn't done yet.
pub static STOPPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The modes that clip the screen by themselves start it here.
pub async fn start_screen_buffer(app: &AppHandle) -> Result<(), String> {
    enter_screen(app).await?;
    start_replay_buffer(app).await
}

/// The main switch. Off stops the buffer and keeps it from starting (by hand,
/// by key or by itself); on lets the mode decide again.
pub async fn set_clipping_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    if crate::editor_mode::on() {
        return Ok(()); // a tray menu or key from before the switch
    }
    let st = app.state::<AppState>();
    {
        let mut u = st.user.lock().await;
        u.clipping_enabled = on;
        u.save(&st.settings_file).map_err(|e| e.to_string())?;
    }
    st.user_stopped.store(false, Ordering::SeqCst);
    st.game_skipped.store(false, Ordering::SeqCst);
    set_status(app, |s| s.clipping_enabled = on).await;
    clog!("clipping {}", if on { "turned on" } else { "turned off" });
    // One message that says what happens now; the buffer's own toast is skipped after it.
    let (mode, key) = { let u = st.user.lock().await; (u.mode(), u.hotkey.clone()) };
    let saves = if key.is_none() { String::new() } else { format!(" · {}", crate::i18n::tf("{key} saves", &[("key", &key.label())])) };
    let (game, buffer) = { let s = st.status.lock().await; (s.game.clone(), s.buffer) };
    // Only when the buffer is about to start or stop: its own toast is then skipped.
    let follows = if on { mode != ClipMode::Manual && (mode != ClipMode::Games || game.is_some()) } else { buffer };
    let detail = if on {
        match (mode, game) {
            (ClipMode::Manual, _) => crate::i18n::t("Press Start clipping"),
            (ClipMode::Screen, _) | (ClipMode::GamesScreen, None) => crate::i18n::t("Clipping desktop") + &saves,
            (_, Some(g)) => crate::i18n::tf("Clipping {game}", &[("game", &g)]) + &saves,
            (ClipMode::Games, None) => crate::i18n::t("Waiting for a game"),
        }
    } else {
        String::new()
    };
    if follows {
        crate::notify::mark_lead();
    }
    crate::notify::info(app, if on { crate::i18n::k("Clipper on") } else { crate::i18n::k("Clipper off") }, detail);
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
    st.game_skipped.store(false, Ordering::SeqCst);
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
    // OBS reports a recording that is starting or stopping as not active: a
    // second press then would start another one (an error, and the buffer lead
    // turned into a clip). Wait for it instead.
    if st.rec_busy.load(Ordering::SeqCst) {
        clog!("Record pressed while the recording is starting/stopping: ignored");
        crate::notify::info(app, crate::i18n::k("One moment"), crate::i18n::t("The recording is still starting or stopping"));
        return Ok(());
    }
    if st.status.lock().await.recording {
        crate::recorder::stop_record(&st.obs).await.map_err(|e| e.to_string())?;
        return Ok(());
    }
    // Same canvas for both scenes: switching never needs clipping to stop.
    // "Always the screen" records the screen also while a game runs (the game
    // capture isn't pointed at the game in that mode).
    let mode = st.user.lock().await.mode();
    if mode == ClipMode::Screen || st.status.lock().await.game.is_none() {
        enter_screen(app).await?;
    } else if st.screen.load(Ordering::SeqCst) {
        // A game runs but OBS still shows the screen: back to the game first,
        // or the recording would be of the screen, filed under the game.
        leave_screen(app).await?;
    }
    // Clipping: the buffer up to now goes in front of the recording.
    let buffer = st.status.lock().await.buffer;
    if buffer {
        *st.rec_lead.lock().unwrap() = crate::RecLead::Waiting(std::time::Instant::now());
        if let Err(e) = crate::recorder::save_buffer(&st.obs).await {
            clog!("recording: could not save the buffer first: {e}");
            *st.rec_lead.lock().unwrap() = crate::RecLead::None;
        }
    }
    if let Err(e) = crate::recorder::start_record(&st.obs).await {
        // A buffer already on its way becomes a normal clip; one already saved too.
        {
            let mut lead = st.rec_lead.lock().unwrap();
            if let crate::RecLead::Waiting(_) = *lead {
                *lead = crate::RecLead::None;
            }
        }
        crate::release_rec_lead(app).await;
        return Err(e.to_string());
    }
    Ok(())
}

/// The game closed while the mode keeps clipping (Games + screen, Manual):
/// the buffer goes on with the screen without stopping, so a clip saved just
/// after still has the end of the game.
pub async fn game_closed_keep_clipping(app: &AppHandle) -> Result<(), String> {
    enter_screen(app).await?;
    #[cfg(not(windows))]
    if move_to_target(app).await {
        return Ok(());
    }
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

/// Linux: gsr can't change its microphone, screen or folder while it runs. When one of them changed
/// (a mic plugged back in, another default mic, the game moved to another screen, a new clips folder)
/// the buffer starts again with it; the raw buffer until then is lost, but clips are right from there on.
#[cfg(not(windows))]
pub async fn follow_devices(app: AppHandle) {
    let mut seen: Option<&str> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        let st = app.state::<AppState>();
        let s = st.status.lock().await.clone();
        // A setting that waits for the game to close keeps waiting; a clip being saved goes first.
        let busy = s.recording || st.rec_busy.load(Ordering::SeqCst) || st.restart_pending.load(Ordering::SeqCst)
            || st.buffer_changing.load(Ordering::SeqCst) || crate::clips_busy();
        let have = if s.buffer && !busy { st.obs.gsr.running().await } else { None };
        let Some(have) = have else { seen = None; continue };
        let obs = st.obs.clone();
        let now = tokio::task::spawn_blocking(move || obs.changed_since(&have)).await.ok().flatten();
        // Twice in a row: a headset that is connecting changes the default a few times.
        if now.is_some() && now == seen {
            clog!("the {} changed: the buffer starts again with it", now.unwrap_or_default());
            seen = None;
            st.obs.restart();
        } else {
            seen = now;
        }
    }
}

/// Linux: the running buffer is on another screen than the target (the game opened
/// on a second monitor, or closed): start it again there. gsr can't switch.
#[cfg(not(windows))]
pub async fn move_to_target(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    if st.status.lock().await.recording {
        return false;
    }
    let (Some(have), Ok(want)) = (st.obs.gsr.running().await, st.obs.gsr_setup()) else { return false };
    if have.monitor == want.monitor {
        return false;
    }
    clog!("the buffer moves from {} to {}", have.monitor, want.monitor);
    st.obs.restart();
    true
}
