//! Settings per game (0.9.0, part 4): a game can have its own clip length,
//! quality and game sound; everything else follows the general settings.
//! The game detector (autobuffer) calls `apply` when the game in view changes
//! (or its settings do), before it starts that game's buffer. A different
//! quality or set of audio tracks needs an OBS restart: never during a
//! recording, and not while that game's buffer already runs (then it applies
//! the next time the game starts).

use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager};

static ACTIVE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The game whose settings are in use (None = the general settings).
pub fn active() -> Option<String> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A game's settings changed: the detector applies them again.
pub fn changed() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

pub enum Applied {
    Done,
    /// OBS restarts for it: start the buffer on a later tick.
    Restarting,
    /// Can't now (recording, or the game's buffer runs): try again later.
    Later,
}

/// Make OBS use the settings of `game` (None = the general ones).
pub async fn apply(app: &AppHandle, game: Option<&str>) -> Applied {
    let st = app.state::<crate::AppState>();
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = game.map(String::from);
    let (quality, audio) = {
        let u = st.user.lock().await;
        (u.quality_for(game), u.audio_for(game))
    };
    let done = match crate::apply_buffer_len(app, &st).await {
        Ok(()) => { crate::log::clear("clip length"); Applied::Done }
        Err(e) => {
            crate::log::once("clip length", &format!("ERROR clip length for {}: {e}", game.unwrap_or("no game")));
            Applied::Later
        }
    };
    let (quality_differs, tracks_differ, mode_differs) = {
        let o = st.obs.settings.lock().unwrap();
        (o.quality != quality, crate::recorder::sources_differ(&o.audio, &audio),
         o.audio.game_mode != audio.game_mode)
    };
    if !quality_differs && !mode_differs {
        return done;
    }
    let who = game.unwrap_or("the general settings");
    if quality_differs || tracks_differ {
        let s = st.status.lock().await.clone();
        let game_buffer = s.buffer && game.is_some() && s.game.as_deref() == game && !st.screen.load(Ordering::SeqCst);
        if s.recording || st.rec_busy.load(Ordering::SeqCst) || game_buffer {
            return Applied::Later;
        }
        {
            let mut o = st.obs.settings.lock().unwrap();
            o.quality = quality.clone();
            o.audio.game_mode = audio.game_mode;
        }
        crate::clog!("settings of {who}: quality {quality}, game sound {:?}; restarting the recorder", audio.game_mode);
        st.obs.restart();
        return Applied::Restarting;
    }
    // Only the kind of game sound, same tracks: no restart.
    st.obs.settings.lock().unwrap().audio.game_mode = audio.game_mode;
    crate::clog!("settings of {who}: game sound {:?}", audio.game_mode);
    if crate::recorder::connected(&st.obs).await {
        if let Err(e) = st.obs.apply_audio().await {
            crate::clog!("ERROR game sound for {who}: {e:#}");
        }
        st.obs_session.fetch_add(1, Ordering::SeqCst);
    }
    done
}
