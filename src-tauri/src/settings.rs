//! User settings, stored as settings.json in the data folder.

use crate::{games::AppRef, hotkey::Hotkey};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MIN_BUFFER_SECS: u32 = 10;
pub const MAX_BUFFER_SECS: u32 = 300;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct UserSettings {
    pub hotkey: Hotkey,
    /// Start/stop a normal recording.
    pub record_hotkey: Hotkey,
    /// Save a screenshot of what is being captured.
    pub screenshot_hotkey: Hotkey,
    /// Delete the oldest clips above this size (GB, 0 = off). Starred ones stay.
    pub storage_limit_gb: f64,
    pub buffer_secs: u32,
    /// Chime when a clip is saved.
    pub sound: bool,
    /// Small corner pop-ups (clip saved, clipping on, game detected, errors).
    pub toast: bool,
    /// Kinds of pop-ups switched off one by one (notify::Kind names: saved,
    /// game, clipping, problems, other). Empty = all of them on.
    #[serde(default)]
    pub toast_off: Vec<String>,
    /// Before 0.5.11: the "Auto-clipping" switch. Only read to pick the
    /// first `clip_mode` (on = games, off = manual).
    pub auto_clip: bool,
    /// Main switch: off = no buffer at all, not even with Start clipping.
    pub clipping_enabled: bool,
    /// When the buffer runs (None in files from before 0.5.11: see `mode()`).
    pub clip_mode: Option<ClipMode>,
    /// Turn clipping on/off (the main switch). Empty code = no key.
    pub master_hotkey: Hotkey,
    /// Start/stop the buffer (mostly for Manual). Empty code = no key.
    pub buffer_hotkey: Hotkey,
    pub audio: AudioSettings,
    /// Games the user switched off: no buffer while they run.
    pub disabled_games: Vec<String>,
    /// Apps the user added as clip applications (treated like games).
    pub custom_games: Vec<AppRef>,
    /// Start Clipper when Windows starts.
    pub autostart: bool,
    /// With autostart: start hidden in the tray instead of opening the window.
    pub autostart_tray: bool,
    /// The window's close button keeps Clipper running in the tray (off: it quits).
    pub close_to_tray: bool,
    /// Linux: no title bar of Clipper's own (a tiling desktop closes and moves windows itself).
    #[serde(default)]
    pub hide_titlebar: bool,
    /// Offer test builds (pre-releases) as updates.
    pub test_builds: bool,
    /// Extra clip keys (0.9.0, part 3): a short and a long clip with their own
    /// length. No key = not used. The buffer runs as long as the longest one.
    pub short_hotkey: Hotkey,
    pub short_secs: u32,
    pub long_hotkey: Hotkey,
    pub long_secs: u32,
    /// Settings per game (0.9.0, part 4): only what differs from the general ones.
    pub per_game: std::collections::BTreeMap<String, GameOverride>,
    /// "system" | "light" | "dark" | "oled" | "clipper" (0.9.0: dark blue, the logo's colours)
    pub theme: String,
    /// Accent colour (0.9.0): "blue" (default), "neutral" (grey/white controls) or "custom"
    /// (`accent_color`, made lighter or darker per theme until it reads well; ui/accent.js).
    pub accent: String,
    /// The user's own accent colour, "#rrggbb"; kept while another accent is picked.
    pub accent_color: String,
    /// "en" | "nl" | "system" (Windows' display language; see i18n::resolve). New
    /// installs start on "system"; a settings.json from before 0.9.0 has no language
    /// and stays English (owner, 2026-12-20).
    #[serde(default = "english")]
    pub language: String,
    /// Settings opens in Simple (one short page) instead of Advanced (all pages).
    /// New installs start in Simple; a settings.json from before 0.9.0 has no such
    /// field and keeps the full view it knows (owner, 2026-12-21).
    #[serde(default)]
    pub simple_settings: bool,
    /// Size of the whole interface: 0 = 100 % (the default; before 0.6.2 it
    /// meant "automatic"), otherwise a fixed zoom (0.8 to 1.5).
    #[serde(default)]
    pub ui_scale: f64,
    /// What the Copy button makes of a clip: 0 = the original file, else
    /// fitted to this many MB (Discord 20 / 50 / 1000).
    #[serde(default)]
    pub share_mb: u32,
    /// Screen mode: "primary", "focused" (the screen with the active window),
    /// "window" (only the active window), "all" or an OBS monitor id.
    pub screen_monitor: String,
    /// "high" | "balanced" | "small"
    pub quality: String,
    /// HDR clips (AV1, 10-bit, Rec. 2100 PQ): only used when the graphics card
    /// records AV1 (owner, 2026-12-19: no HEVC; without AV1, H.264 as always).
    pub hdr: bool,
    /// The first-start setup guide was finished (or skipped).
    pub setup_done: bool,
    /// Clips folder chosen by the user ("" = Videos\Clipper).
    pub clips_dir: String,
    /// The version whose "What's new" was shown last.
    pub last_version: String,
    /// Earlier clips folders that may still hold clips (not moved, a move
    /// that could not finish). Their clips stay in the library.
    pub old_clips_dirs: Vec<String>,
    /// Since 0.5.23: a "Minecraft" switched off before Bedrock and Lunar Client
    /// got names of their own (0.5.10/0.5.11) has been carried over to them.
    /// Missing in older files (false); new installs have nothing to carry over.
    #[serde(default)]
    pub minecraft_split: bool,
    /// Editor mode (0.10, Windows): no buffer and no keys, the page shows Months.
    #[serde(default)]
    pub editor_mode: bool,
    /// This PC is the group's editor: friends can send clips here, also with editor mode off.
    #[serde(default)]
    pub receive_clips: bool,
    /// Where friends' clips go ("" until someone becomes the editor).
    #[serde(default)]
    pub inbox_dir: String,
    /// Where the editor's finished videos go ("" until there is an editor): stays the same
    /// when the clips folder changes.
    #[serde(default)]
    pub videos_dir: String,
    /// Your camera next to the clips while Discord shows it (0.10; `camera.rs`). Opt-in.
    #[serde(default)]
    pub clip_camera: bool,
    /// Where it sits over the clip unless a clip has its own place.
    #[serde(default)]
    pub camera_place: crate::camera::Place,
    /// Copy, drag and send take the camera along at once (owner, 2026-12-23: off by default).
    #[serde(default)]
    pub camera_share: bool,
    /// Windows: the chosen camera, as Windows' own id and its name. Empty: every camera.
    #[serde(default)]
    pub camera_id: String,
    #[serde(default)]
    pub camera_name: String,
    /// The question after the update that brought it was answered.
    #[serde(default)]
    pub camera_asked: bool,
    /// autostart, autostart_tray and close_to_tray from before editor mode.
    #[serde(default)]
    pub before_editor: Option<[bool; 3]>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum GameAudioMode {
    /// Only the detected game's own sound (application capture).
    #[default]
    Game,
    /// Everything the chosen output device plays.
    Desktop,
    /// Every program with sound except music players (one source per program).
    #[serde(rename = "except_music")]
    ExceptMusic,
    Off,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AudioSettings {
    pub game_mode: GameAudioMode,
    /// Output device for Desktop mode ("default" = Windows default).
    pub desktop_device: String,
    pub game_volume: f64,
    pub discord_enabled: bool,
    pub discord_volume: f64,
    pub mic_enabled: bool,
    /// Input device id ("default" = Windows default recording device).
    pub mic_device: String,
    pub mic_volume: f64,
    pub mic_noise_suppression: bool,
    /// Extra gain on the microphone in dB (0..=30), before a limiter.
    pub mic_boost_db: f64,
    /// Mix the microphone down to mono: for mics that only come out on the
    /// left (or right) side of a clip.
    pub mic_mono: bool,
    /// Up to two extra apps recorded on their own tracks (5 and 6).
    pub apps: Vec<AppRef>,
    /// Volume per entry in `apps` (1.0 = as played).
    pub app_volumes: Vec<f64>,
    /// Exe names left out by "Everything except my music".
    pub music_apps: Vec<String>,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            game_mode: GameAudioMode::Game,
            desktop_device: "default".into(),
            game_volume: 1.0,
            discord_enabled: true,
            discord_volume: 1.0,
            mic_enabled: true,
            mic_device: "default".into(),
            mic_volume: 1.0,
            mic_noise_suppression: true,
            mic_boost_db: 0.0,
            mic_mono: false,
            apps: vec![],
            app_volumes: vec![],
            music_apps: crate::soundapps::default_music_apps(),
        }
    }
}

impl UserSettings {
    /// Defaults for someone who already had Clipper (a settings file that can't be
    /// read): everything new, but the language stays English until they pick one.
    fn from_before_0_9() -> Self {
        Self { language: english(), simple_settings: false, ..Self::default() }
    }
}

fn english() -> String {
    "en".into()
}

impl Default for UserSettings {
    fn default() -> Self {
        Self { hotkey: Hotkey::default(), record_hotkey: Hotkey::default_record(), screenshot_hotkey: Hotkey::default_screenshot(), storage_limit_gb: 0.0, buffer_secs: 120, sound: true, toast: true, toast_off: vec![], auto_clip: true, clipping_enabled: true, clip_mode: None, master_hotkey: Hotkey::none(), buffer_hotkey: Hotkey::none(), audio: AudioSettings::default(), disabled_games: vec![], custom_games: vec![], autostart: true, autostart_tray: true, close_to_tray: true, hide_titlebar: false, test_builds: false, per_game: Default::default(), short_hotkey: Hotkey::none(), short_secs: 15, long_hotkey: Hotkey::none(), long_secs: 300, theme: "system".into(), accent: "blue".into(), accent_color: "#ff5fa2".into(), language: "system".into(), simple_settings: true, ui_scale: 0.0, share_mb: 0, screen_monitor: "primary".into(), quality: "balanced".into(), hdr: false, setup_done: false, clips_dir: String::new(), last_version: String::new(), old_clips_dirs: vec![], minecraft_split: true, editor_mode: false, receive_clips: false, inbox_dir: String::new(), videos_dir: String::new(), clip_camera: false, camera_place: Default::default(), camera_share: false, camera_id: String::new(), camera_name: String::new(), camera_asked: false, before_editor: None }
    }
}

/// When the replay buffer runs.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipMode {
    /// Starts with a game, stops when it closes.
    Games,
    /// Always: the game while one runs, otherwise the screen.
    GamesScreen,
    /// Always the screen, also during games.
    Screen,
    /// Only Start/Stop clipping (and its key).
    Manual,
}

/// What a game does differently from the general settings (None = the general one).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct GameOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buffer_secs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<GameAudioMode>,
}

impl GameOverride {
    pub fn is_empty(&self) -> bool {
        self.buffer_secs.is_none() && self.quality.is_none() && self.game_mode.is_none()
    }
}

impl UserSettings {

    /// A game's own settings (names compared without case), or none.
    pub fn game_override(&self, game: Option<&str>) -> GameOverride {
        game.and_then(|g| self.per_game.iter().find(|(k, _)| k.eq_ignore_ascii_case(g)).map(|(_, o)| o.clone()))
            .unwrap_or_default()
    }

    /// The clip length while `game` runs (its own, or the general one).
    pub fn clip_secs(&self, game: Option<&str>) -> u32 {
        self.game_override(game).buffer_secs.unwrap_or(self.buffer_secs).clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS)
    }

    /// The quality while `game` runs.
    pub fn quality_for(&self, game: Option<&str>) -> String {
        self.game_override(game).quality.unwrap_or_else(|| self.quality.clone())
    }

    /// The audio settings while `game` runs (only the game sound can differ).
    pub fn audio_for(&self, game: Option<&str>) -> AudioSettings {
        let mut a = self.audio.clone();
        if let Some(m) = self.game_override(game).game_mode {
            a.game_mode = m;
        }
        a
    }

    /// How long OBS's buffer runs: the clip length, or longer when a short/long
    /// clip key with a longer length is set (0.9.0, part 3); while a game with
    /// its own clip length runs, that length (crate::pergame::active).
    pub fn buffer_len(&self) -> u32 {
        let mut n = self.clip_secs(crate::pergame::active().as_deref());
        if !self.short_hotkey.is_none() {
            n = n.max(self.short_secs);
        }
        if !self.long_hotkey.is_none() {
            n = n.max(self.long_secs);
        }
        n.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS)
    }

    /// The main switch, which editor mode overrules.
    pub fn clipping_on(&self) -> bool {
        self.clipping_enabled && !(self.editor_mode && crate::editor_mode::possible())
    }

    pub fn mode(&self) -> ClipMode {
        self.clip_mode.unwrap_or(if self.auto_clip { ClipMode::Games } else { ClipMode::Manual })
    }

    pub fn load(file: &Path) -> Self {
        let mut s: Self = match read_retrying(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(), // first start
            Err(e) => {
                // Not a first start: the file is there but can't be read (held by a
                // virus scanner, no access). Keep a copy before a save replaces it.
                let _ = std::fs::copy(file, file.with_extension("broken.json"));
                crate::clog!("ERROR settings.json could not be read ({e}); using defaults, copy kept as settings.broken.json if possible");
                Self::from_before_0_9()
            }
            Ok(t) => match serde_json::from_str(&t) {
                Ok(s) => s,
                Err(e) => {
                    // Keep the damaged file for the log/report instead of losing it on the next save.
                    let _ = std::fs::copy(file, file.with_extension("broken.json"));
                    match lenient(&t) {
                        Some((s, dropped)) => {
                            crate::clog!("ERROR settings.json partly unreadable ({e}); kept the rest, reset: {}; copy kept as settings.broken.json", dropped.join(", "));
                            s
                        }
                        None => {
                            crate::clog!("ERROR settings.json unreadable ({e}); using defaults, copy kept as settings.broken.json");
                            Self::from_before_0_9()
                        }
                    }
                }
            },
        };
        // Only a key this build can't use goes back to the default; an empty one
        // was removed on purpose (right-click in Settings) and stays removed.
        if !s.hotkey.is_none() && s.hotkey.vk().is_none() {
            s.hotkey = Hotkey::default();
        }
        if !s.record_hotkey.is_none() && s.record_hotkey.vk().is_none() {
            s.record_hotkey = Hotkey::default_record();
        }
        if !s.screenshot_hotkey.is_none() && s.screenshot_hotkey.vk().is_none() {
            s.screenshot_hotkey = Hotkey::default_screenshot();
        }
        s.buffer_secs = s.buffer_secs.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS);
        s.split_minecraft();
        s
    }

    /// Bedrock and Lunar Client were detected as "Minecraft" before: someone
    /// who switched Minecraft off doesn't want them clipped either.
    fn split_minecraft(&mut self) {
        if self.minecraft_split {
            return;
        }
        self.minecraft_split = true;
        if self.disabled_games.iter().any(|d| d.eq_ignore_ascii_case("Minecraft")) {
            for n in ["Minecraft for Windows", "Lunar Client"] {
                if !self.disabled_games.iter().any(|d| d.eq_ignore_ascii_case(n)) {
                    self.disabled_games.push(n.to_string());
                }
            }
        }
    }

    /// Write to a temp file and rename it over the old one, so a crash or power
    /// loss mid-write never leaves a half settings.json.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, file)
    }
}

/// Read settings.json, retrying a moment when another program holds it (a
/// virus scanner or indexer at login): a missing file is answered at once.
fn read_retrying(file: &Path) -> std::io::Result<String> {
    let mut tries = 0;
    loop {
        match std::fs::read_to_string(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 5 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            r => return r,
        }
    }
}

/// A settings.json that doesn't parse as a whole (one field with a value this
/// build doesn't know, e.g. after going back from a newer test build): keep
/// every field that still fits, one level into nested settings (`audio`), and
/// reset only the others. Returns the settings and the reset field names.
fn lenient(text: &str) -> Option<(UserSettings, Vec<String>)> {
    use serde_json::Value;
    let Value::Object(file) = serde_json::from_str::<Value>(text).ok()? else { return None };
    let mut cur = serde_json::to_value(UserSettings::default()).ok()?;
    cur["language"] = english().into();   // like a file read whole: no language = from before 0.9.0
    cur["simple_settings"] = false.into();
    let fits = |v: &Value| serde_json::from_value::<UserSettings>(v.clone()).is_ok();
    let mut dropped = vec![];
    for (k, v) in file {
        let mut next = cur.clone();
        next[&k] = v.clone();
        if fits(&next) {
            cur = next;
            continue;
        }
        let Value::Object(inner) = v else { dropped.push(k); continue };
        if !cur[&k].is_object() {
            dropped.push(k);
            continue;
        }
        for (ik, iv) in inner {
            let mut next = cur.clone();
            next[&k][&ik] = iv;
            if fits(&next) { cur = next } else { dropped.push(format!("{k}.{ik}")) }
        }
    }
    Some((serde_json::from_value(cur).ok()?, dropped))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_game_keeps_only_what_differs() {
        let mut u = super::UserSettings { buffer_secs: 45, quality: "balanced".into(), ..Default::default() };
        u.per_game.insert("Cyberpunk 2077".into(), super::GameOverride { buffer_secs: Some(300), quality: Some("high".into()), ..Default::default() });
        assert_eq!(u.clip_secs(Some("cyberpunk 2077")), 300);
        assert_eq!(u.quality_for(Some("Cyberpunk 2077")), "high");
        assert_eq!(u.audio_for(Some("Cyberpunk 2077")).game_mode, u.audio.game_mode);
        assert_eq!(u.clip_secs(Some("Other")), 45);
        assert_eq!(u.quality_for(None), "balanced");
        let json = serde_json::to_string(&u.per_game).unwrap();
        assert!(!json.contains("game_mode"), "unset choices aren't stored: {json}");
    }

    #[test]
    fn buffer_runs_for_the_longest_clip_key() {
        let mut u = super::UserSettings { buffer_secs: 45, ..Default::default() };
        assert_eq!(u.buffer_len(), 45, "no extra keys");
        u.long_secs = 300;
        assert_eq!(u.buffer_len(), 45, "a length without a key does nothing");
        u.long_hotkey = crate::hotkey::Hotkey { code: "F8".into(), shift: true, ctrl: false, alt: false };
        assert_eq!(u.buffer_len(), 300);
        u.short_hotkey = crate::hotkey::Hotkey { code: "F7".into(), shift: false, ctrl: false, alt: false };
        u.short_secs = 15;
        assert_eq!(u.buffer_len(), 300);
        u.long_secs = 100_000;
        assert_eq!(u.buffer_len(), super::MAX_BUFFER_SECS);
    }

    use super::*;

    fn dir(name: &str) -> crate::testutil::TempDir {
        crate::testutil::TempDir::new(&format!("settings-{name}"))
    }

    #[test]
    fn minecraft_off_carries_over_once() {
        let d = dir("mcsplit");
        let f = d.join("settings.json");
        std::fs::write(&f, r#"{"disabled_games":["minecraft"]}"#).unwrap();
        let mut s = UserSettings::load(&f);
        assert_eq!(s.disabled_games, ["minecraft", "Minecraft for Windows", "Lunar Client"]);
        // Bedrock switched back on stays on.
        s.disabled_games.retain(|g| g != "Minecraft for Windows");
        s.save(&f).unwrap();
        assert_eq!(UserSettings::load(&f).disabled_games, ["minecraft", "Lunar Client"]);
        // New installs and files without Minecraft off: nothing added.
        std::fs::write(&f, r#"{"disabled_games":["Portal 2"]}"#).unwrap();
        assert_eq!(UserSettings::load(&f).disabled_games, ["Portal 2"]);
        assert!(UserSettings::default().minecraft_split);
    }

    #[test]
    fn first_start_gives_defaults() {
        let d = dir("first");
        let s = UserSettings::load(&d.join("settings.json"));
        assert_eq!(s.buffer_secs, 120);
        assert_eq!(s.hotkey.code, "F8");
        assert_eq!(s.record_hotkey.code, "F9");
        assert_eq!(s.screenshot_hotkey.code, "F10");
        assert!(s.sound && s.toast && !s.test_builds && !s.setup_done);
        assert!(s.autostart && s.autostart_tray && s.close_to_tray);
        assert_eq!(s.audio, AudioSettings::default());
    }

    #[test]
    fn simple_settings_only_for_new_installs() {
        let d = dir("simple");
        let f = d.join("settings.json");
        assert!(UserSettings::load(&f).simple_settings);
        std::fs::write(&f, r#"{"buffer_secs": 60}"#).unwrap();
        assert!(!UserSettings::load(&f).simple_settings);
        std::fs::write(&f, r#"{"buffer_secs": 60, "theme": 7}"#).unwrap();
        assert!(!UserSettings::load(&f).simple_settings);
        std::fs::write(&f, r#"{"buffer_secs": 60, "simple_settings": true}"#).unwrap();
        assert!(UserSettings::load(&f).simple_settings);
    }

    #[test]
    fn language_follows_windows_only_for_new_installs() {
        let d = dir("lang");
        let f = d.join("settings.json");
        assert_eq!(UserSettings::load(&f).language, "system");
        // A file from before 0.9.0 stays English until the user picks a language.
        std::fs::write(&f, r#"{"buffer_secs": 60}"#).unwrap();
        assert_eq!(UserSettings::load(&f).language, "en");
        // Also when the file is read field by field.
        std::fs::write(&f, r#"{"buffer_secs": 60, "theme": 7}"#).unwrap();
        assert_eq!(UserSettings::load(&f).language, "en");
        // And when nothing of it can be read.
        std::fs::write(&f, "not json").unwrap();
        assert_eq!(UserSettings::load(&f).language, "en");
        std::fs::write(&f, r#"{"language": "nl"}"#).unwrap();
        assert_eq!(UserSettings::load(&f).language, "nl");
    }

    #[test]
    fn clip_mode_comes_from_the_old_auto_clipping_switch() {
        let d = dir("mode");
        let f = d.join("settings.json");
        let fresh = UserSettings::load(&f);
        assert_eq!(fresh.mode(), ClipMode::Games);
        assert!(fresh.clipping_enabled && fresh.master_hotkey.is_none() && fresh.buffer_hotkey.is_none());
        std::fs::write(&f, r#"{"auto_clip": false}"#).unwrap();
        assert_eq!(UserSettings::load(&f).mode(), ClipMode::Manual);
        std::fs::write(&f, r#"{"auto_clip": false, "clip_mode": "games_screen"}"#).unwrap();
        assert_eq!(UserSettings::load(&f).mode(), ClipMode::GamesScreen);
    }

    #[test]
    fn old_partial_file_keeps_its_values_and_fills_the_rest() {
        let d = dir("partial");
        let f = d.join("settings.json");
        std::fs::write(&f, r#"{"buffer_secs": 60, "theme": "dark", "audio": {"mic_volume": 0.5}}"#).unwrap();
        let s = UserSettings::load(&f);
        assert_eq!(s.buffer_secs, 60);
        assert_eq!(s.theme, "dark");
        assert_eq!(s.audio.mic_volume, 0.5);
        assert!(s.audio.discord_enabled); // missing → default
        assert_eq!(s.quality, "balanced");
    }

    #[test]
    fn broken_file_is_kept_aside_and_defaults_are_used() {
        let d = dir("broken");
        let f = d.join("settings.json");
        std::fs::write(&f, "{ not json").unwrap();
        let s = UserSettings::load(&f);
        assert_eq!(s.buffer_secs, 120);
        assert_eq!(std::fs::read_to_string(d.join("settings.broken.json")).unwrap(), "{ not json");
    }

    #[test]
    fn out_of_range_values_are_repaired() {
        let d = dir("repair");
        let f = d.join("settings.json");
        std::fs::write(&f, r#"{"buffer_secs": 99999, "hotkey": {"code": "NoSuchKey"}}"#).unwrap();
        let s = UserSettings::load(&f);
        assert_eq!(s.buffer_secs, MAX_BUFFER_SECS);
        assert_eq!(s.hotkey.code, "F8");
        std::fs::write(&f, r#"{"buffer_secs": 1}"#).unwrap();
        assert_eq!(UserSettings::load(&f).buffer_secs, MIN_BUFFER_SECS);
    }

    #[test]
    fn unknown_value_resets_only_that_field() {
        let d = dir("lenient");
        let f = d.join("settings.json");
        let mut s = UserSettings::default();
        s.buffer_secs = 45;
        s.clips_dir = r"D:\Clips".into();
        s.audio.mic_boost_db = 12.0;
        s.save(&f).unwrap();
        // A newer build wrote values this one doesn't know.
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        v["clip_mode"] = "games_screen_v2".into();
        v["audio"]["game_mode"] = "something_new".into();
        std::fs::write(&f, v.to_string()).unwrap();
        let back = UserSettings::load(&f);
        assert_eq!(back.buffer_secs, 45);
        assert_eq!(back.clips_dir, r"D:\Clips");
        assert_eq!(back.audio.mic_boost_db, 12.0);
        assert_eq!(back.clip_mode, None);
        assert_eq!(back.audio.game_mode, GameAudioMode::Game);
        assert!(f.with_extension("broken.json").is_file());
    }

    #[test]
    fn removed_keys_stay_removed() {
        let d = dir("nokeys");
        let f = d.join("settings.json");
        let mut s = UserSettings::default();
        s.hotkey = Hotkey::none();
        s.screenshot_hotkey = Hotkey::none();
        s.record_hotkey = Hotkey { code: "NoSuchKey".into(), shift: false, ctrl: false, alt: false };
        s.save(&f).unwrap();
        let back = UserSettings::load(&f);
        assert!(back.hotkey.is_none() && back.screenshot_hotkey.is_none());
        // A key this build can't use still falls back to the default.
        assert_eq!(back.record_hotkey.code, Hotkey::default_record().code);
        assert_eq!(Hotkey::none().saves_hint(), "Save clip in Clipper or the tray");
    }

    #[test]
    fn missing_file_is_a_first_start() {
        let d = dir("missing");
        let back = UserSettings::load(&d.join("settings.json"));
        assert_eq!(back.buffer_secs, UserSettings::default().buffer_secs);
        assert!(!d.join("settings.broken.json").exists());
    }

    #[test]
    fn save_then_load_round_trips_without_leftovers() {
        let d = dir("roundtrip");
        let f = d.join("settings.json");
        let mut s = UserSettings::default();
        s.buffer_secs = 45;
        s.clips_dir = r"D:\Clips".into();
        s.audio.game_mode = GameAudioMode::Desktop;
        s.audio.mic_boost_db = 12.0;
        s.save(&f).unwrap();
        s.save(&f).unwrap(); // overwriting an existing file works too
        let back = UserSettings::load(&f);
        assert_eq!(back.buffer_secs, 45);
        assert_eq!(back.clips_dir, r"D:\Clips");
        assert_eq!(back.audio, s.audio);
        assert!(!d.join("settings.json.tmp").exists());
    }
}
