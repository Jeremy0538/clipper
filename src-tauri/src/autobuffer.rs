//! Starts and stops the replay buffer as the clip mode says (with games, with
//! games and the screen, always the screen, or never by itself), and (on
//! Windows) points OBS's game capture + game audio at the game's window.

use crate::{clog, games::Detector, notify, report_error, set_status, settings::ClipMode, AppState};
use serde_json::json;
use std::{sync::atomic::Ordering, time::Duration};
use tauri::{AppHandle, Manager};

const TICK: Duration = Duration::from_secs(2);
/// Consecutive empty scans before a game counts as closed (loading screens,
/// launcher → game handoff).
const GONE_AFTER: u32 = 3;

pub async fn run(app: AppHandle) {
    let mut det = Some(Detector::new());
    let mut current: Option<crate::games::Game> = None;
    let mut misses = 0u32;
    let mut targeted: Option<(u32, u64, String)> = None; // (pid, OBS session, window)
    let mut auto_started = false;
    // A stop after the game closed that OBS refused: tried again on later scans.
    let mut pending_stop = false;
    // The target that last failed, so a failure that repeats every scan is reported once.
    let mut failed_target: Option<(u32, u64, String)> = None;

    loop {
        tokio::time::sleep(TICK).await;
        let d = det.take().unwrap();
        let (disabled, custom) = {
            let u = app.state::<AppState>();
            let u = u.user.lock().await;
            (u.disabled_games.clone(), u.custom_games.clone())
        };
        let Ok((d, found)) = tokio::task::spawn_blocking(move || {
            let mut d = d;
            let g = d.detect(&disabled, &custom);
            (d, g)
        })
        .await
        else {
            det = Some(Detector::new());
            continue;
        };
        det = Some(d);

        let st = app.state::<AppState>();
        match found {
            Some(g) => {
                misses = 0;
                pending_stop = false;
                if current.as_ref().is_some_and(|c| c.name == g.name && c.pid != g.pid) {
                    // Same game, other process (launcher → game window): follow it
                    // without treating it as a new game (that would undo a stop by
                    // hand and repeat "Game detected").
                    clog!("{}: now pid {} (window \"{}\")", g.name, g.pid, g.obs_window);
                    current = Some(g);
                } else if current.as_ref().map(|c| c.pid) != Some(g.pid) {
                    clog!("game detected: {} (pid {}, window \"{}\")", g.name, g.pid, g.obs_window);
                    let (enabled, mode) = { let u = st.user.lock().await; (u.clipping_enabled, u.mode()) };
                    // A new game undoes Stop clipping only in the game modes: in
                    // "Always the screen" or Manual a stop stays a stop.
                    if matches!(mode, ClipMode::Games | ClipMode::GamesScreen) {
                        st.user_stopped.store(false, Ordering::SeqCst);
                    }
                    if enabled && matches!(mode, ClipMode::Games | ClipMode::GamesScreen) {
                        // Clipping starts for it: offer to skip it right there.
                        notify::game_detected(&app, &g.name);
                    } else {
                        notify::info(&app, "Game detected", g.name.clone());
                    }
                    let name = g.name.clone();
                    *st.last_game.lock().unwrap() = Some(name.clone());
                    // Kept in <data>/icons too: the library shows it next to the game's clips.
                    let png = crate::games::icon_for(&g.name, g.pid);
                    if let Some(png) = &png {
                        let dir = st.obs.data_dir.join("icons");
                        let file = dir.join(format!("{}.png", crate::clips::sanitize(&name)));
                        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, png)) {
                            clog!("could not keep the icon of {name}: {e}");
                        }
                    }
                    let icon = png.map(|p| crate::games::data_url(&p, "image/png"));
                    set_status(&app, |s| {
                        s.game = Some(name);
                        s.game_icon = icon;
                    })
                    .await;
                    current = Some(g);
                } else if let Some(c) = current.as_mut() {
                    // Same game; remember its window once it has one (late window,
                    // or restored from minimized) so OBS can be pointed at it.
                    if !g.obs_window.is_empty() && g.obs_window != c.obs_window {
                        c.obs_window = g.obs_window;
                    }
                }
            }
            None => {
                misses += 1;
                if misses >= GONE_AFTER && current.is_some() {
                    clog!("game closed: {}", current.take().unwrap().name);
                    set_status(&app, |s| {
                        s.game = None;
                        s.game_icon = None;
                    })
                    .await;
                    targeted = None;
                    let mode = st.user.lock().await.mode();
                    if matches!(mode, ClipMode::Games | ClipMode::GamesScreen) {
                        st.user_stopped.store(false, Ordering::SeqCst);
                    }
                    // Also a buffer started by hand during the game: in game mode
                    // it would go on recording an empty capture.
                    let screen = st.screen.load(Ordering::SeqCst);
                    let (buffer, recording) = { let s = st.status.lock().await; (s.buffer, s.recording) };
                    if mode != ClipMode::Games && buffer && !screen && !recording {
                        // Games + screen, or Manual (clipping turned on by hand): it goes on with the screen.
                        st.buffer_changing.store(true, Ordering::SeqCst);
                        let r = crate::modes::game_closed_keep_clipping(&app).await;
                        st.buffer_changing.store(false, Ordering::SeqCst);
                        if let Err(e) = r {
                            report_error(&app, format!("Could not go on clipping the screen: {e}"));
                            // Never go on with the empty game capture: stop instead.
                            if let Err(e) = crate::modes::stop_buffer(&app).await {
                                clog!("ERROR could not stop the buffer: {e}");
                                pending_stop = true;
                            }
                        }
                    } else if ((auto_started && mode != ClipMode::Screen) || !screen) && buffer {
                        // (A screen buffer that "Always the screen" runs is never the game's to stop.)
                        if let Err(e) = st.obs.client.call("StopReplayBuffer", json!({})).await {
                            report_error(&app, format!("Could not stop the buffer: {e:#}"));
                            pending_stop = true;
                        }
                    }
                    auto_started = false;
                } else if pending_stop && current.is_none() {
                    // Only while it is still the game buffer: a screen buffer started
                    // since (or an OBS restart) takes over.
                    if st.screen.load(Ordering::SeqCst) || !st.status.lock().await.buffer {
                        pending_stop = false;
                    } else if !st.buffer_changing.load(Ordering::SeqCst)
                        && st.obs.client.call("StopReplayBuffer", json!({})).await.is_ok()
                    {
                        clog!("buffer stopped (retry after the game closed)");
                        pending_stop = false;
                    }
                }
            }
        }

        // The modes that clip the screen by themselves: start it when nothing runs.
        let (enabled, mode) = { let u = st.user.lock().await; (u.clipping_enabled, u.mode()) };
        let wants_screen = enabled && (mode == ClipMode::Screen || (mode == ClipMode::GamesScreen && current.is_none()));
        if wants_screen && !st.user_stopped.load(Ordering::SeqCst) && !st.buffer_changing.load(Ordering::SeqCst) {
            let s = st.status.lock().await.clone();
            if s.obs == "ready" && !s.buffer && !s.recording {
                match crate::modes::start_screen_buffer(&app).await {
                    Ok(()) => {
                        // This buffer is the screen's: a game closing later doesn't stop it.
                        auto_started = false;
                        clog!("buffer started for the screen ({mode:?})");
                    }
                    // OBS restarts on the CPU encoder; the next tick tries again.
                    Err(e) if e == crate::modes::CPU_FALLBACK => {}
                    Err(e) if e.contains("not connected") || e.contains("did not answer") || e.contains("connection closed") => {}
                    Err(e) => {
                        report_error(&app, format!("Could not start clipping the screen: {e}"));
                        // Not again every 2 s; Start clipping or a mode change tries again.
                        st.user_stopped.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
        if mode == ClipMode::Screen {
            continue; // the screen also during games: nothing to point at the game
        }

        let Some(game) = &current else { continue };
        let (ready, buffer) = {
            let s = st.status.lock().await;
            (s.obs == "ready", s.buffer)
        };
        if !ready {
            continue;
        }

        let session = st.obs_session.load(Ordering::SeqCst);
        let want = (game.pid, session, game.obs_window.clone());
        // Only retarget when we know a window; never point OBS at "" mid-game.
        if targeted.as_ref() != Some(&want) && !(cfg!(windows) && game.obs_window.is_empty()) {
            let mut ok = true;
            if cfg!(windows) {
                let audio = st.obs.settings.lock().unwrap().audio.clone();
                let app_audio = audio.game_mode == crate::settings::GameAudioMode::Game;
                use crate::obs::setup::{GAME_AUDIO, GAME_CAPTURE, WINDOW_CAPTURE};
                // Games are hooked (Game Capture); added apps are captured as a window.
                let (video, other) = if game.custom { (WINDOW_CAPTURE, GAME_CAPTURE) } else { (GAME_CAPTURE, WINDOW_CAPTURE) };
                for (input, on) in [(video, true), (other, false)] {
                    let r = match st.obs.client.call("GetSceneItemId",
                        json!({ "sceneName": crate::obs::config::SCENE, "sourceName": input })).await
                    {
                        Ok(v) => st.obs.client.call("SetSceneItemEnabled", json!({
                            "sceneName": crate::obs::config::SCENE, "sceneItemId": v["sceneItemId"], "sceneItemEnabled": on,
                        })).await.map(|_| ()),
                        Err(e) => Err(e),
                    };
                    if let Err(e) = r {
                        clog!("ERROR {} {input}: {e:#}", if on { "show" } else { "hide" });
                        ok = false;
                    }
                }
                let inputs: &[&str] = if app_audio { &[video, GAME_AUDIO] } else { &[video] };
                for &input in inputs {
                    let window = if input == GAME_AUDIO { game_audio_target(&game.obs_window, &audio) } else { &game.obs_window };
                    let r = st.obs.client.call("SetInputSettings", json!({
                        "inputName": input,
                        "inputSettings": { "window": window },
                        "overlay": true,
                    }))
                    .await;
                    match r {
                        Ok(_) if window.is_empty() => clog!("{input} → nothing ({} already has its own audio source)", game.name),
                        Ok(_) => clog!("{input} → {window}"),
                        Err(e) => {
                            ok = false;
                            if failed_target.as_ref() != Some(&want) {
                                report_error(&app, format!("Could not target {}: {e:#}", game.name));
                            } else {
                                clog!("ERROR could not target {} (again): {e:#}", game.name);
                            }
                        }
                    }
                }
            }
            // Only a target OBS took is remembered; a failed one is tried again next scan.
            if ok {
                targeted = Some(want);
                failed_target = None;
            } else {
                failed_target = Some(want);
            }
        }
        // Windows: not before the capture points at this game in this OBS session
        // (a game seen before its window has nothing to capture yet). A pid change
        // (launcher → game) keeps clipping with the target it had.
        if cfg!(windows) && !targeted.as_ref().is_some_and(|t| t.1 == session) {
            continue;
        }

        // A screen buffer started before the game: hand over to the game
        // (game_started keeps a running screen recording).
        let screen = st.screen.load(Ordering::SeqCst);
        // Games / Games + screen: start for the game. Manual: never by itself,
        // only hand a running screen buffer over to the game. Off: nothing.
        let auto = matches!(mode, ClipMode::Games | ClipMode::GamesScreen);
        if enabled && (if auto { !buffer || screen } else { buffer && screen })
            && !st.user_stopped.load(Ordering::SeqCst) && !st.buffer_changing.load(Ordering::SeqCst) {
            if !crate::modes::game_started(&app).await {
                continue; // a screen recording is running: leave it alone
            }
            // A screen buffer that was running goes on with the game (same canvas).
            let running = st.obs.client.call("GetReplayBufferStatus", json!({})).await
                .map(|v| v["outputActive"] == true).unwrap_or(false);
            if running {
                auto_started = true;
                clog!("buffer handed over to {} (kept running)", game.name);
                continue;
            }
            match st.obs.client.call("StartReplayBuffer", json!({})).await {
                Ok(_) => {
                    auto_started = true;
                    clog!("buffer auto-started for {}", game.name);
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    let running = st.obs.client.call("GetReplayBufferStatus", json!({})).await
                        .map(|v| v["outputActive"] == true).unwrap_or(false);
                    if running {
                        // Started at the same moment by hand ("already active"): fine.
                        auto_started = true;
                        continue;
                    }
                    if msg.contains("not connected") || msg.contains("did not answer") || msg.contains("connection closed") {
                        continue; // OBS went away: the supervisor restarts it, try again then
                    }
                    clog!("buffer start failed: {msg}");
                    // Usually the GPU encoder (old driver, unsupported card): retry on the CPU.
                    if st.obs.fall_back_to_cpu() {
                        crate::notify::info(&app, "Using CPU encoding", "GPU encoder didn't start");
                    } else {
                        report_error(&app, format!("Could not start clipping: {e:#}"));
                        // Don't retry (and report) every 2 s; the next game or Start clipping tries again.
                        st.user_stopped.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
    }
}

/// Where Game Audio listens while `window` (OBS "title:class:exe") is clipped.
/// Discord and the extra audio apps already have their own source: pointing
/// Game Audio at them too put every voice in the clip twice. Then: nothing.
fn game_audio_target<'a>(window: &'a str, a: &crate::settings::AudioSettings) -> &'a str {
    let exe = |w: &str| w.rsplit(':').next().unwrap_or("").to_ascii_lowercase();
    let game = exe(window);
    let discord = a.discord_enabled && game == "discord.exe";
    let app = !game.is_empty() && a.apps.iter().take(2).any(|x| x.exe.to_ascii_lowercase() == game);
    if discord || app { "" } else { window }
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_double_audio() {
        let mut a = crate::settings::AudioSettings::default();
        let d = "@Friend - Discord:Chrome_WidgetWin_1:Discord.exe";
        assert_eq!(super::game_audio_target(d, &a), "");
        assert_eq!(super::game_audio_target("RL:LaunchUnrealUWindowsClient:RocketLeague.exe", &a),
                   "RL:LaunchUnrealUWindowsClient:RocketLeague.exe");
        a.discord_enabled = false;
        assert_eq!(super::game_audio_target(d, &a), d);
    }
}
