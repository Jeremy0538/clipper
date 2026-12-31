mod autobuffer;
mod autostart;
mod camera;
mod camera_test;
mod clips;
mod drag;
mod drag_pic;
mod effects;
mod editor;
mod tools;
mod thumbs;
mod mixer;
mod games;
mod gpu;
mod hotkey;
mod i18n;
mod installer;
mod log;
mod look;
mod moves;
mod modes;
mod screen;
mod notify;
mod report;
mod changelog;
mod obs;
mod settings;
mod recorder;
#[cfg(not(windows))]
mod gsr;
#[cfg(not(windows))]
mod levels;
#[cfg(not(windows))]
mod media;
#[cfg(not(windows))]
mod desktop;
#[cfg(not(windows))]
mod hypr;
#[cfg(not(windows))]
mod matugen;
#[cfg(not(windows))]
mod layer;
mod pergame;
mod editor_mode;
mod firewall;
mod inbox;
mod project;
mod render;
mod outbox;
#[cfg(test)]
mod p2p_live;
mod share_p2p;
#[cfg_attr(not(windows), path = "session_end_linux.rs")]
mod session_end;
mod soundapps;
mod updater;
#[cfg(not(windows))]
mod webkit;
#[cfg(test)]
mod testutil;

/// CREATE_NO_WINDOW: child processes never flash a console window.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

use obs::{config::Settings, ObsManager};
use serde::Serialize;
use serde_json::json;
use settings::{AudioSettings, UserSettings, MAX_BUFFER_SECS, MIN_BUFFER_SECS};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, WindowEvent,
};
use tokio::sync::Mutex;

#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// "starting" | "ready" | "stopped" | "error: …"
    pub obs: String,
    pub buffer: bool,
    pub game: Option<String>,
    /// The game's or app's icon (data: URL), when it has one.
    pub game_icon: Option<String>,
    /// A normal recording is running.
    pub recording: bool,
    /// When the replay buffer / the recording started (Unix ms), for the
    /// page's "how much is in the buffer" bar and recording timer.
    pub buffer_since: Option<u64>,
    pub recording_since: Option<u64>,
    /// Screen mode (monitor capture) instead of game capture.
    pub screen: bool,
    /// The main switch (settings.clipping_enabled), here for the tray and page.
    pub clipping_enabled: bool,
    /// The microphone picked in Settings is on but not plugged in (mixer::watch_mic).
    pub mic_missing: bool,
}

pub struct AppState {
    pub obs: Arc<ObsManager>,
    /// Where clips live; the user can move it (Settings → Clips folder).
    clips_dir: std::sync::RwLock<PathBuf>,
    /// Clips are being moved to another folder.
    moving: AtomicBool,
    /// Earlier clips folders (and Videos\Clipper) whose clips still show.
    other_clip_dirs: std::sync::RwLock<Vec<PathBuf>>,
    /// Videos\Clipper: used when no other folder is chosen.
    default_clips_dir: PathBuf,
    pub status: Mutex<Status>,
    /// Bumped every time OBS (re)starts and is ready; inputs must be retargeted.
    pub obs_session: AtomicU64,
    /// The user stopped the buffer by hand during this game: don't auto-restart it.
    pub user_stopped: AtomicBool,
    /// "Not now" / "Never" in the Game detected toast while the screen was being
    /// clipped: keep the screen buffer, but don't hand it over to this game.
    pub game_skipped: AtomicBool,
    pub user: Mutex<UserSettings>,
    pub settings_file: PathBuf,
    /// The clip open in the editor.
    pub editor: Mutex<Option<editor::ClipInfo>>,
    /// The settings page is open: forward audio levels to it.
    pub meters: AtomicBool,
    /// Clips deleted in the library whose Undo is still on screen (6 s): the page
    /// moves them to the recycle bin afterwards; whatever is left goes at exit.
    pub pending_delete: std::sync::Mutex<std::collections::HashSet<String>>,
    pub screen: AtomicBool,
    /// The last game seen and when it closed (None while it runs): clips saved
    /// just after it closed still go to its folder.
    pub last_game: std::sync::Mutex<Option<(String, Option<std::time::Instant>)>>,
    /// Folder for the recording that is running (decided when it starts).
    pub rec_folder: std::sync::Mutex<Option<String>>,
    /// The buffer saved at the start of a recording, to go in front of it.
    pub rec_lead: std::sync::Mutex<RecLead>,
    /// A setting that needs an OBS restart changed while clipping/recording:
    /// restart as soon as both have stopped.
    pub restart_pending: AtomicBool,
    /// set_buffer is stopping/starting the buffer: the game detector waits.
    pub buffer_changing: AtomicBool,
    /// The buffer ran when OBS went away (crash, restart for new settings):
    /// the detector starts it again once OBS is back, also in Manual.
    pub resume_buffer: AtomicBool,
    /// The recording is starting or stopping (OBS reports it as not active):
    /// the Record key waits, and OBS is not restarted meanwhile.
    pub rec_busy: AtomicBool,
    /// Bumped by every editor_open: only the newest one sets `editor`.
    editor_seq: AtomicU64,
    /// ffmpeg work of the open clip (opening, scrub images): stopped when the
    /// editor closes, so the clip isn't held open (Windows can't delete it then).
    editor_work: std::sync::Mutex<Vec<tokio::task::AbortHandle>>,
    /// Clips to the group's editor, and of friends when this is the editor (0.10).
    pub sharing: editor_mode::Sharing,
}

impl AppState {
    /// Where new clips go.
    pub fn clips_dir(&self) -> PathBuf {
        self.clips_dir.read().unwrap().clone()
    }
    /// Clips the page may show, drag and reveal: the library's and what friends sent.
    fn page_dirs(&self) -> Vec<PathBuf> {
        let mut v = self.clip_dirs();
        v.push(self.sharing.inbox.dir());
        v
    }
    /// Every folder whose clips the library shows: the current one first,
    /// then earlier Clipper folders that still exist and don't overlap it.
    pub fn clip_dirs(&self) -> Vec<PathBuf> {
        let current = self.clips_dir();
        let mut seen = vec![canon(&current)];
        let mut out = vec![current];
        let mut others = vec![self.default_clips_dir.clone()];
        others.extend(self.other_clip_dirs.read().unwrap().iter().cloned());
        for d in others {
            if !d.is_dir() || !clips::is_ours(&d) {
                continue;
            }
            let c = canon(&d);
            // Inside each other would list the same clips twice.
            if seen.iter().any(|s| c.starts_with(s) || s.starts_with(&c)) {
                continue;
            }
            seen.push(c);
            out.push(d);
        }
        out
    }
}

pub(crate) async fn set_status(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let st = app.state::<AppState>();
    let s = {
        let mut s = st.status.lock().await;
        f(&mut s);
        #[cfg(not(windows))]
        state_file(Some(&s)); // under the lock: the newest state is the last one written
        s.clone()
    };
    let _ = app.emit("status", s.clone());
    update_tray(app, &s);
}

/// The tray menu's "Clipping on" item, kept in step with the main switch.
static TRAY_CLIPPING: std::sync::OnceLock<tauri::menu::CheckMenuItem<tauri::Wry>> = std::sync::OnceLock::new();
/// The tray menu's other items (open, save, record, quit): their texts change with the language.
static TRAY_ITEMS: std::sync::OnceLock<[MenuItem<tauri::Wry>; 4]> = std::sync::OnceLock::new();

/// Editor mode: nothing to clip from the tray.
fn tray_mode() {
    let on = !editor_mode::on();
    if let Some([_, save, record, _]) = TRAY_ITEMS.get() {
        let _ = (save.set_enabled(on), record.set_enabled(on));
    }
    if let Some(c) = TRAY_CLIPPING.get() {
        let _ = c.set_enabled(on);
    }
}

/// The tray menu in the current language.
fn tray_texts(_app: &AppHandle) {
    if let Some(items) = TRAY_ITEMS.get() {
        let texts = [i18n::t("Open Clipper"), i18n::t("Save clip"), i18n::t("Start/stop recording"), i18n::t("Quit Clipper")];
        for (item, text) in items.iter().zip(texts) {
            let _ = item.set_text(text);
        }
    }
    if let Some(c) = TRAY_CLIPPING.get() {
        let _ = c.set_text(i18n::t("Clipping on"));
    }
}

/// Tray icon by state: grey = clipping turned off, normal = on but waiting,
/// with the red dot = buffer or recording running. Tooltip says the same.
fn update_tray(app: &AppHandle, s: &Status) {
    static ICON_IDLE: &[u8] = include_bytes!("../icons/32x32.png");
    static ICON_REC: &[u8] = include_bytes!("../icons/tray-recording.png");
    static ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
    type Icon = Option<tauri::image::Image<'static>>;
    static ICONS: std::sync::OnceLock<[Icon; 3]> = std::sync::OnceLock::new();
    // Last tooltip and icon (0 idle, 1 running, 2 off): only touch the tray on a change.
    static LAST: std::sync::Mutex<Option<(String, u8)>> = std::sync::Mutex::new(None);
    let Some(tray) = app.tray_by_id("tray") else { return };
    let tip = match (&s.game, s.buffer, s.recording) {
        (_, _, true) => i18n::t("Clipper: recording"),
        (Some(g), true, _) => i18n::tf("Clipper: clipping {game}", &[("game", g)]),
        (None, true, _) => i18n::t("Clipper: clipping your screen"),
        _ if editor_mode::on() => i18n::t("Clipper: editor mode"),
        _ if !s.clipping_enabled => i18n::t("Clipper: clipping is turned off"),
        _ if s.obs.starts_with("error") => i18n::t("Clipper: the recorder has a problem"),
        _ if s.obs.starts_with("downloading") => i18n::t("Clipper: downloading the recorder"),
        _ if s.obs.starts_with("installing") => i18n::t("Clipper: installing the Visual C++ runtime"),
        _ if s.obs != "ready" => i18n::t("Clipper: starting the recorder"),
        _ => i18n::t("Clipper: clipping is on, waiting"),
    };
    let state = if s.buffer || s.recording { 1 } else if !s.clipping_enabled && !editor_mode::on() { 2 } else { 0 };
    if let Some(item) = TRAY_CLIPPING.get() {
        let _ = item.set_checked(s.clipping_enabled);
    }
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_some_and(|(t, r)| *t == tip && *r == state) {
        return;
    }
    let _ = tray.set_tooltip(Some(&tip));
    if last.as_ref().map(|(_, r)| *r) != Some(state) {
        let icons = ICONS.get_or_init(|| {
            [ICON_IDLE, ICON_REC, ICON_OFF].map(|b| tauri::image::Image::from_bytes(b).ok())
        });
        if let Some(img) = &icons[state as usize] {
            let _ = tray.set_icon(Some(img.clone()));
        }
    }
    *last = Some((tip, state));
}

/// Zoom the page to the interface size chosen in Settings (100 % by default).
/// The title bar and window buttons are part of the page, so they scale too.
fn fit_zoom(app: &AppHandle) {
    fit_zoom_now(app, false);
}

/// The interface size chosen in Settings (0 = the default, 100 %), read without waiting.
static UI_SCALE: std::sync::Mutex<f64> = std::sync::Mutex::new(0.0);

/// The zoom for a window of `lw`×`lh` logical px: the chosen size, but smaller
/// when the window can't hold the layout at that size (640x626 CSS px, the
/// size every view is checked at; 960 wide before 0.9.0: below it the bars now
/// fold their labels away instead of everything getting smaller), e.g. a small window or Windows display
/// scaling at 200 % on a 1080p screen. It never grows with the window (the
/// old "Automatic" did; testers found that odd, 0.6.2).
fn zoom_for(chosen: f64, lw: f64, lh: f64) -> f64 {
    let chosen = if chosen > 0.0 { chosen } else { 1.0 };
    let fits = (lw / 640.0).min(lh / 626.0);
    let z = if fits < chosen { (fits * 20.0).floor() / 20.0 } else { chosen };
    z.clamp(0.5, chosen.max(0.5))
}

/// `force`: set it even when it seems unchanged. WebView2 puts the zoom back
/// to 100 % when the page has loaded, so the page asks for it again then
/// (`page_ready`); before 0.5.15 the zoom was only right after a resize.
fn fit_zoom_now(app: &AppHandle, force: bool) {
    let Some(w) = app.get_webview_window("main") else { return };
    let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) else { return };
    let (lw, lh) = (size.width as f64 / scale, size.height as f64 / scale);
    if lw < 200.0 || lh < 200.0 {
        return; // minimised
    }
    let chosen = *UI_SCALE.lock().unwrap();
    let z = zoom_for(chosen, lw, lh);
    #[cfg(not(windows))]
    let z = z * webkit::undo_text_scale();
    static LAST: std::sync::Mutex<f64> = std::sync::Mutex::new(0.0);
    let mut last = LAST.lock().unwrap();
    if (force || (*last - z).abs() > 0.001) && w.set_zoom(z).is_ok() {
        if (*last - z).abs() > 0.001 {
            clog!("zoom {z:.3} (chosen {chosen}; window {lw:.0}x{lh:.0} logical, display scale {scale})");
        }
        *last = z;
    }
}

/// The page has loaded (and after a theme of size change): set the zoom again,
/// and log what the page really got, so a report shows whether zoom works.
#[tauri::command]
fn page_ready(app: AppHandle, width: f64, height: f64, dpr: f64) {
    fit_zoom_now(&app, true);
    clog!("page {width:.0}x{height:.0} CSS px, pixel ratio {dpr:.2}");
}

/// What the Copy button makes of a clip (0 = the original file).
#[tauri::command]
async fn set_share_mb(state: tauri::State<'_, AppState>, mb: u32) -> Result<(), String> {
    let mb = if [20, 50, 1000].contains(&mb) { mb } else { 0 };
    let mut u = state.user.lock().await;
    u.share_mb = mb;
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

/// Settings opens in Simple (true) or Advanced (false). A view choice: not undone by Cancel.
#[tauri::command]
async fn set_simple_settings(state: tauri::State<'_, AppState>, on: bool) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.simple_settings = on;
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

/// The settings of a new install: Settings shows a reset button next to a value
/// that differs, and Simple counts what was changed in Advanced.
#[tauri::command]
fn setting_defaults() -> settings::UserSettings {
    settings::UserSettings::default()
}

/// Interface size: a fixed zoom (0 = the default, 100 %).
#[tauri::command]
async fn set_ui_scale(app: AppHandle, state: tauri::State<'_, AppState>, scale: f64) -> Result<(), String> {
    let scale = if scale <= 0.0 || (scale - 1.0).abs() < 0.001 { 0.0 } else { scale.clamp(0.5, 2.0) };
    {
        let mut u = state.user.lock().await;
        u.ui_scale = scale;
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    *UI_SCALE.lock().unwrap() = scale;
    grow_for_zoom(&app, if scale > 0.0 { scale } else { 1.0 });
    fit_zoom_now(&app, true);
    Ok(())
}

/// A bigger interface size needs a bigger window (~960x626 CSS px at that
/// size): grow the window as far as the screen allows, keeping it centred.
/// Without this, 110, 125 and 150 % all looked the same at the normal size.
fn grow_for_zoom(app: &AppHandle, z: f64) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_maximized().unwrap_or(false) || w.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(size), Ok(scale), Ok(Some(mon))) = (w.inner_size(), w.scale_factor(), w.current_monitor()) else { return };
    let (lw, lh) = (size.width as f64 / scale, size.height as f64 / scale);
    let area = mon.work_area();
    let (aw, ah) = (area.size.width as f64 / scale * 0.95, area.size.height as f64 / scale * 0.95);
    let (nw, nh) = ((1100.0 * z).max(lw).min(aw.max(lw)), (720.0 * z).max(lh).min(ah.max(lh)));
    if nw <= lw + 1.0 && nh <= lh + 1.0 {
        return;
    }
    let _ = w.set_size(tauri::LogicalSize::new(nw, nh));
    let x = area.position.x as f64 + (area.size.width as f64 - nw * scale) / 2.0;
    let y = area.position.y as f64 + (area.size.height as f64 - nh * scale) / 2.0;
    let _ = w.set_position(tauri::PhysicalPosition::new(x.max(area.position.x as f64) as i32, y.max(area.position.y as f64) as i32));
    clog!("window grown for interface size {z}: {nw:.0}x{nh:.0}");
}

/// Keep the main window inside the screen it is on. With display scaling the
/// default 1100x720 (logical) is bigger than the screen (200 % on 1080p leaves
/// about 960x515), so the bottom bar fell off the screen and the minimum size
/// kept it from being made smaller. Runs at start and when the window moves
/// to a screen with another scale.
fn fit_window(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let (Ok(Some(mon)), Ok(scale)) = (w.current_monitor(), w.scale_factor()) else { return };
    if w.is_maximized().unwrap_or(false) || w.is_minimized().unwrap_or(false) {
        return;
    }
    let area = mon.work_area();
    let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
    // The minimum size never more than the screen allows.
    let (mw, mh) = (640f64.min(aw * 0.9).max(320.0), 480f64.min(ah * 0.9).max(240.0));
    let _ = w.set_min_size(Some(tauri::LogicalSize::new(mw, mh)));
    let Ok(outer) = w.outer_size() else { return };
    let (ow, oh) = (outer.width as f64 / scale, outer.height as f64 / scale);
    if ow <= aw && oh <= ah {
        return;
    }
    // Too big: shrink to the screen (keeping a small margin) and centre it.
    let (nw, nh) = (ow.min(aw * 0.95), oh.min(ah * 0.95));
    let _ = w.set_size(tauri::LogicalSize::new(nw, nh));
    let x = area.position.x as f64 + (area.size.width as f64 - nw * scale) / 2.0;
    let y = area.position.y as f64 + (area.size.height as f64 - nh * scale) / 2.0;
    let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    clog!("window fitted to the screen: {nw:.0}x{nh:.0} (scale {scale})");
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    // Started hidden in the tray: only now is it known which screen it is on.
    fit_window(app);
    fit_zoom(app);
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Log it, show it in the window and as a toast.
/// A problem the user should know about: in the log (English), the status line and
/// a pop-up (in the user's language).
pub(crate) fn report_error_t(app: &AppHandle, en: &str, args: &[(&str, &dyn std::fmt::Display)]) {
    clog!("ERROR {}", i18n::fill(en, args));
    let msg = i18n::tf(en, args);
    let _ = app.emit("error", msg.clone());
    notify::toast(app, false, i18n::k("Clipper problem"), msg);
}

/// How long the next clip OBS writes should be (0.9.0: short/long clip keys), and
/// when it was asked. store_clip cuts the replay to it when the buffer holds more.
static CLIP_LEN: std::sync::Mutex<Option<(std::time::Instant, u32)>> = std::sync::Mutex::new(None);

/// Clips and recordings being cut, joined or moved to their folder.
static STORING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Storing;
impl Storing {
    fn new() -> Self { STORING.fetch_add(1, Ordering::SeqCst); Self }
}
impl Drop for Storing {
    fn drop(&mut self) { STORING.fetch_sub(1, Ordering::SeqCst); }
}
/// A clip was asked for and isn't in its folder yet: quitting waits for it.
fn clips_busy() -> bool {
    STORING.load(Ordering::SeqCst) > 0 || CLIP_LEN.lock().unwrap().is_some_and(|(t, _)| t.elapsed() < std::time::Duration::from_secs(30))
}

/// A saved file for the log: too short, empty or a full drive shows at once.
fn saved_line(p: &std::path::Path) -> String {
    let gb = p.parent().and_then(inbox::free_space).unwrap_or(0) as f64 / 1e9;
    format!("{} ({:.1} s, {:.1} MB, {gb:.0} GB free)", p.display(), clips::mp4_duration(p).unwrap_or(0.0), std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) as f64 / 1e6)
}

/// The length a saved replay should get, if it was asked for recently.
fn take_clip_len() -> Option<u32> {
    CLIP_LEN.lock().unwrap().take().filter(|(t, _)| t.elapsed() < std::time::Duration::from_secs(60)).map(|(_, n)| n)
}

/// A clip key: the normal one saves `buffer_secs`, the short/long keys their own length.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) async fn save_clip_key(app: &AppHandle, slot: hotkey::Slot) -> Result<(), String> {
    let st = app.state::<AppState>();
    let secs = {
        let u = st.user.lock().await;
        match slot {
            hotkey::Slot::Short => u.short_secs,
            hotkey::Slot::Long => u.long_secs,
            _ => u.clip_secs(pergame::active().as_deref()),
        }
    };
    save_clip_inner(app, Some(secs)).await
}

pub(crate) async fn save_clip_inner(app: &AppHandle, secs: Option<u32>) -> Result<(), String> {
    let secs = match secs {
        Some(n) => n,
        None => app.state::<AppState>().user.lock().await.clip_secs(pergame::active().as_deref()),
    };
    // A second press within 2 s would save (almost) the same clip twice; two
    // different clip keys within 2 s make one clip with the longer length.
    // Unless the first is already being cut: then the longer one is a clip of its own.
    static LAST: std::sync::Mutex<Option<(std::time::Instant, u32)>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap();
        if let Some((_, before)) = last.filter(|(t, _)| t.elapsed() < std::time::Duration::from_secs(2)) {
            let mut len = CLIP_LEN.lock().unwrap();
            if let Some((_, n)) = len.as_mut() {
                *n = (*n).max(secs);
            }
            if len.is_some() || secs <= before {
                clog!("save ignored (pressed again within 2 s)");
                return Ok(());
            }
        }
        *last = Some((std::time::Instant::now(), secs));
    }
    *CLIP_LEN.lock().unwrap() = Some((std::time::Instant::now(), secs));
    clog!("save requested ({secs} s)");
    let st = app.state::<AppState>();
    let r = async {
        if !st.status.lock().await.buffer {
            return Err(i18n::t("Clipping is off: start a game or press Start clipping"));
        }
        recorder::save_buffer(&st.obs).await.map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    if let Err(e) = &r {
        // A failed save must not block the next press for 2 s.
        *LAST.lock().unwrap() = None;
        *CLIP_LEN.lock().unwrap() = None;
        report_error_t(app, "Could not save clip: {error}", &[("error", &e)]);
    }
    r
}

/// Screenshot of what is captured: the game, or the chosen screen(s).
pub(crate) async fn take_screenshot(app: &AppHandle) -> Result<(), String> {
    // One at a time: two quick presses on the desktop would otherwise leave the
    // Screen scene under each other's feet, and pick the same file name.
    static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = BUSY.lock().await;
    let st = app.state::<AppState>();
    // "Always the screen" never points the game capture at the game: a shot
    // of the game scene would be black or old, so it takes the screen too.
    let game = if st.user.lock().await.mode() == settings::ClipMode::Screen { None } else { st.status.lock().await.game.clone() };
    let mut entered = false;
    if game.is_none() && !st.screen.load(Ordering::SeqCst) {
        modes::enter_screen(app).await?;
        entered = true;
        tokio::time::sleep(std::time::Duration::from_millis(600)).await; // let a frame render
    }
    // The desktop in view (also "Always the screen" while a game runs): Screenshots.
    let folder = match game {
        Some(g) if !entered && !st.screen.load(Ordering::SeqCst) => g,
        _ => clips::SCREENSHOTS.into(),
    };
    let dir = st.clips_dir().join(clips::sanitize(&folder));
    let _ = std::fs::create_dir_all(&dir);
    // OBS overwrites an existing file: two shots in the same second get " (2)".
    let file = clips::free_name(&dir, &format!("{} {}", clips::sanitize(&folder), chrono::Local::now().format("%Y-%m-%d %H-%M-%S")), Some("png"));
    let save = || recorder::screenshot(&st.obs, &file);
    let mut r = save().await;
    if r.is_err() && !dir.is_dir() {
        // The game folder was removed as empty (last clip deleted) in the meantime.
        let _ = std::fs::create_dir_all(&dir);
        r = save().await;
    }
    if entered {
        let _ = modes::leave_screen(app).await;
    }
    r.map_err(|e| e.to_string())?;
    clog!("screenshot saved: {}", file.display());
    notify::saved(app, "screenshot", file.clone(), folder);
    let _ = app.emit("clip-saved", file.to_string_lossy());
    captured(app, &file, "screenshot");
    Ok(())
}

/// After every new clip: keep the clips folder under the storage limit.
async fn after_new_file(app: &AppHandle) {
    after_new_file_keeping(app, &[]).await;
}

/// Storage limit after a new file, never deleting `keep` or the clip open in the editor.
async fn after_new_file_keeping(app: &AppHandle, keep: &[PathBuf]) {
    let st = app.state::<AppState>();
    let limit = st.user.lock().await.storage_limit_gb;
    if limit <= 0.0 || st.moving.load(Ordering::SeqCst) {
        return;
    }
    let mut keep: Vec<String> = keep.iter().map(|p| clips::fav_key(&p.to_string_lossy())).collect();
    keep.extend(st.sharing.outbox.waiting_paths().iter().map(|p| clips::fav_key(&p.to_string_lossy())));
    if let Some(info) = st.editor.lock().await.as_ref() {
        keep.push(clips::fav_key(&info.path));
    }
    keep.extend(project::used_files(&st.obs.data_dir).into_keys());
    let (dirs, favs) = (st.clip_dirs(), clips::Favorites::new(&st.obs.data_dir));
    let n = tauri::async_runtime::spawn_blocking(move || clips::enforce_limit(&dirs, limit, &favs, &keep)).await.unwrap_or(0);
    if n > 0 {
        notify::info(app, i18n::k("Old clips deleted"), i18n::tf("{n} · storage limit reached", &[("n", &n)]));
    }
}

/// The bottom bar's "Restart recorder" after OBS stopped with an error.
#[tauri::command]
fn restart_recorder(state: tauri::State<'_, AppState>) {
    clog!("restart recorder pressed");
    state.obs.restart_now();
}

#[tauri::command]
async fn screenshot(app: AppHandle) -> Result<(), String> {
    take_screenshot(&app).await
}

// Runs off the main thread: file work (a folder lock held during a big move,
// many clips on a slow drive) must not freeze the window.
#[tauri::command(async)]
fn rename_clip(state: tauri::State<'_, AppState>, path: String, name: String) -> Result<String, String> {
    let p = clips::checked_in(&state.clip_dirs(), &path)?;
    if name.trim().is_empty() {
        return Err(i18n::t("Give the clip a name"));
    }
    let old_key = clips::fav_key(&p.to_string_lossy());
    let new = clips::rename(&p, &name)?;
    let favs = clips::Favorites::new(&state.obs.data_dir);
    favs.moved(&old_key, &new.to_string_lossy());
    clips::Recorded::new(&state.obs.data_dir).moved_many(&[(old_key, new.clone())]);
    state.sharing.outbox.renamed(&p, &new);
    clog!("renamed {} → {}", p.display(), new.display());
    Ok(new.to_string_lossy().into_owned())
}

// Runs off the main thread: file work (a folder lock held during a big move,
// many clips on a slow drive) must not freeze the window.
#[tauri::command(async)]
fn set_favorite(state: tauri::State<'_, AppState>, path: String, on: bool) -> Result<(), String> {
    let p = clips::checked_in(&state.clip_dirs(), &path)?;
    clips::Favorites::new(&state.obs.data_dir).set(&p.to_string_lossy(), on)
}

#[tauri::command]
async fn set_storage_limit(state: tauri::State<'_, AppState>, gb: f64) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.storage_limit_gb = gb.max(0.0);
    clog!("storage limit: {} GB", u.storage_limit_gb);
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_status(state: tauri::State<'_, AppState>) -> Result<Status, String> {
    Ok(state.status.lock().await.clone())
}

#[tauri::command]
async fn start_buffer(app: AppHandle) -> Result<(), String> {
    modes::start_clipping(&app).await.map_err(|e| { clog!("start clipping: {e}"); modes::shown(&e) })
}

#[tauri::command]
async fn stop_buffer(app: AppHandle) -> Result<(), String> {
    modes::stop_clipping(&app).await
}

/// How long the buffer saved at Record may take to arrive as the lead. A long buffer at
/// a high bitrate on a slow disk takes longer to write, so it grows with the buffer
/// (5 min: 85 s); a fixed 10 s turned such a lead into a separate clip.
pub fn lead_wait(buffer_secs: u32) -> std::time::Duration {
    std::time::Duration::from_secs(10 + buffer_secs as u64 / 4)
}

/// Record while clipping: the buffer up to that moment becomes the start of
/// the recording (owner, 2026-12-14).
#[derive(Debug)]
pub enum RecLead {
    None,
    /// SaveReplayBuffer was sent (at this moment); the next saved replay is the
    /// lead, not a clip. Only within `lead_wait`: if OBS wrote nothing, a clip
    /// saved later in the recording must not be glued in front of it.
    Waiting(std::time::Instant),
    Ready(PathBuf),
}

#[tauri::command]
async fn toggle_recording(app: AppHandle) -> Result<(), String> {
    modes::toggle_recording(&app).await.map_err(|e| { clog!("recording: {e}"); modes::shown(&e) })
}

#[tauri::command]
async fn list_monitors(state: tauri::State<'_, AppState>) -> Result<Vec<screen::Monitor>, String> {
    // Once per OBS start: each probe creates and removes a monitor capture in
    // the live OBS, which can cause hitches while a game is being clipped.
    static CACHE: Mutex<Option<(u64, Vec<screen::Monitor>)>> = Mutex::const_new(None);
    let session = state.obs_session.load(Ordering::SeqCst);
    let mut cache = CACHE.lock().await;
    if let Some((s, m)) = cache.as_ref() {
        if *s == session && !m.is_empty() {
            return Ok(m.clone());
        }
    }
    let m = screen::list_monitors(&state.obs.client).await.map_err(|e| format!("{e:#}"))?;
    *cache = Some((session, m.clone()));
    Ok(m)
}

#[tauri::command]
async fn set_screen_monitor(app: AppHandle, state: tauri::State<'_, AppState>, monitor: String) -> Result<(), String> {
    {
        let mut u = state.user.lock().await;
        u.screen_monitor = monitor;
        clog!("screen monitor: {}", u.screen_monitor);
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    // Shown right now: switch to the new choice (a running buffer keeps going).
    modes::refresh_screen(&app).await
}

/// New encoder settings need an OBS restart: done right away when nothing is
/// being written, otherwise at the next start.
#[tauri::command]
async fn set_quality(app: AppHandle, state: tauri::State<'_, AppState>, quality: String) -> Result<bool, String> {
    if !["high", "balanced", "small"].contains(&quality.as_str()) {
        return Err(format!("unknown quality {quality}"));
    }
    let live = {
        let mut u = state.user.lock().await;
        u.quality = quality.clone();
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
        u.quality_for(pergame::active().as_deref())   // a running game may have its own
    };
    clog!("quality: {quality}");
    {
        let mut o = state.obs.settings.lock().unwrap();
        if o.quality == live {
            return Ok(false);
        }
        o.quality = live;
    }
    Ok(restart_for_settings(&state, &app).await)
}

fn hdr_support(obs: &ObsManager) -> &'static str {
    let force_cpu = obs.settings.lock().unwrap().force_cpu;
    if force_cpu || gpu::detect().obs_av1_encoder().is_none() {
        return "no";
    }
    match obs.av1_support() {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }
}

/// HDR clips on/off. On only when the card records AV1 (else an error).
#[tauri::command]
async fn set_hdr(app: AppHandle, state: tauri::State<'_, AppState>, on: bool) -> Result<bool, String> {
    if on && hdr_support(&state.obs) != "yes" {
        return Err(i18n::t("Your graphics card can't record AV1, which HDR clips need."));
    }
    {
        let mut u = state.user.lock().await;
        u.hdr = on;
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    {
        let mut s = state.obs.settings.lock().unwrap();
        s.hdr = on;
        s.hdr_wanted = on;
    }
    clog!("HDR clips: {}", if on { "on (AV1)" } else { "off" });
    Ok(restart_for_settings(&state, &app).await)
}

/// A setting that needs an OBS restart changed. Restart now unless a recording
/// runs, or a game buffer in Games mode will stop by itself when the game
/// closes: those restart later (`restart_pending`). In the modes whose buffer
/// never stops (Games + screen, Always the screen, Manual) it restarts now and
/// the buffer starts again fresh (owner, 2026-12-16). True = restarted now.
async fn restart_for_settings(state: &AppState, app: &AppHandle) -> bool {
    let s = state.status.lock().await.clone();
    let mode = state.user.lock().await.mode();
    let game_buffer = s.buffer && mode == settings::ClipMode::Games && s.game.is_some() && !state.screen.load(Ordering::SeqCst);
    if s.recording || state.rec_busy.load(Ordering::SeqCst) || game_buffer {
        state.restart_pending.store(true, Ordering::SeqCst);
        return false;
    }
    if s.buffer {
        notify::info(app, i18n::k("Recorder restarted"), i18n::t("New settings in use · the buffer starts fresh"));
    }
    state.obs.restart();
    true
}

/// Save clip (the bottom bar): `secs` from its menu of clip lengths, else the normal length.
#[tauri::command]
async fn save_clip(app: AppHandle, secs: Option<u32>) -> Result<(), String> {
    save_clip_inner(&app, secs.map(|n| n.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS))).await
}

#[derive(Serialize)]
struct SettingsView {
    /// The setting ("en", "nl" or "system") and the language it means now.
    language: String,
    language_now: &'static str,
    hotkey: hotkey::Hotkey,
    record_hotkey: hotkey::Hotkey,
    screenshot_hotkey: hotkey::Hotkey,
    master_hotkey: hotkey::Hotkey,
    buffer_hotkey: hotkey::Hotkey,
    short_hotkey: hotkey::Hotkey,
    long_hotkey: hotkey::Hotkey,
    master_hotkey_label: String,
    buffer_hotkey_label: String,
    short_hotkey_label: String,
    long_hotkey_label: String,
    short_secs: u32,
    long_secs: u32,
    per_game: std::collections::BTreeMap<String, settings::GameOverride>,
    /// How long the buffer runs (the longest clip key).
    buffer_len: u32,
    clipping_enabled: bool,
    /// 0.10: editor mode, being the group's editor, and whether this PC can (Windows).
    editor_mode: bool,
    receive_clips: bool,
    clip_mode: settings::ClipMode,
    hotkey_label: String,
    record_hotkey_label: String,
    screenshot_hotkey_label: String,
    storage_limit_gb: f64,
    buffer_secs: u32,
    max_buffer_secs: u32,
    sound: bool,
    toast: bool,
    toast_off: Vec<String>,
    autostart: bool,
    autostart_tray: bool,
    close_to_tray: bool,
    hide_titlebar: bool,
    clip_camera: bool,
    camera_place: camera::Place,
    camera_share: bool,
    camera_id: String,
    camera_name: String,
    camera_asked: bool,
    /// Whether this PC can, if it has a camera (Linux: with a second virtual one).
    camera_possible: bool,
    test_builds: bool,
    theme: String,
    /// The wallpaper's colours (Linux, matugen.rs); None: the Matugen theme isn't offered.
    #[cfg(not(windows))]
    matugen: Option<matugen::Colors>,
    accent: String,
    accent_color: String,
    ui_scale: f64,
    share_mb: u32,
    simple_settings: bool,
    screen_monitor: String,
    quality: String,
    version: String,
    audio: AudioSettings,
    setup_done: bool,
    clips_dir: String,
    /// The clips folder is not the default Videos\Clipper.
    clips_dir_custom: bool,
    /// A Todoist token is stored, so "Report a problem" can send.
    /// Which chip encodes, e.g. "NVIDIA (NVENC)".
    encoder: String,
    gpu_encoding: bool,
    /// HDR clips wanted, and in use right now.
    hdr: bool,
    hdr_active: bool,
    /// "yes" | "no" | "unknown": does this card record AV1 (OBS hasn't started on it yet = unknown).
    hdr_support: &'static str,
}

/// The changes of every version up to this one, for Settings → Updates.
#[tauri::command]
fn changelog_all() -> Vec<changelog::Entry> {
    changelog::all(env!("CARGO_PKG_VERSION"))
}

/// "What's new" since the version the user saw last (empty on a fresh install
/// or when nothing changed). Marks the current version as seen.
#[tauri::command]
async fn whats_new(state: tauri::State<'_, AppState>) -> Result<Vec<changelog::Entry>, String> {
    let current = env!("CARGO_PKG_VERSION");
    let mut u = state.user.lock().await;
    if u.last_version == current {
        return Ok(vec![]);
    }
    // A fresh install gets the setup guide, not a list of changes.
    let entries = if !u.setup_done {
        vec![]
    } else if u.last_version.is_empty() && u.test_builds {
        // Test builds before 0.4.3 didn't store the version either; a tester
        // already saw the earlier ones, so show just this version.
        changelog::only(current)
    } else {
        changelog::since(&u.last_version, current)
    };
    clog!("what's new: {} → {current}, {} version(s) shown", if u.last_version.is_empty() { "?" } else { &u.last_version }, entries.len());
    u.last_version = current.to_string();
    u.save(&state.settings_file).map_err(|e| e.to_string())?;
    Ok(entries)
}

/// The setup guide is done (or skipped): don't show it on the next start.
#[tauri::command]
async fn finish_setup(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.setup_done = true;
    clog!("setup guide finished");
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_settings(state: tauri::State<'_, AppState>) -> Result<SettingsView, String> {
    // Read the recorder's settings first, each lock in its own statement: a lock taken inside the
    // struct below lives until the end of it, and a second lock of the same (non-reentrant)
    // Mutex then hangs for good (0.8.3-test.2: Settings never loaded and the recorder froze).
    let (force_cpu, hdr_active) = {
        let s = state.obs.settings.lock().unwrap();
        (s.force_cpu, obs::config::hdr_encoder(&s).is_some())
    };
    let hdr_support = hdr_support(&state.obs);
    let u = state.user.lock().await;
    Ok(SettingsView {
        language: u.language.clone(),
        language_now: i18n::resolve(&u.language),
        hotkey: u.hotkey.clone(),
        record_hotkey: u.record_hotkey.clone(),
        screenshot_hotkey: u.screenshot_hotkey.clone(),
        master_hotkey: u.master_hotkey.clone(),
        buffer_hotkey: u.buffer_hotkey.clone(),
        short_hotkey: u.short_hotkey.clone(),
        long_hotkey: u.long_hotkey.clone(),
        master_hotkey_label: u.master_hotkey.label(),
        buffer_hotkey_label: u.buffer_hotkey.label(),
        short_hotkey_label: u.short_hotkey.label(),
        long_hotkey_label: u.long_hotkey.label(),
        short_secs: u.short_secs,
        long_secs: u.long_secs,
        per_game: u.per_game.clone(),
        buffer_len: u.buffer_len(),
        clipping_enabled: u.clipping_enabled,
        editor_mode: editor_mode::on(),
        receive_clips: u.receive_clips,
        clip_mode: u.mode(),
        hotkey_label: u.hotkey.label(),
        record_hotkey_label: u.record_hotkey.label(),
        screenshot_hotkey_label: u.screenshot_hotkey.label(),
        storage_limit_gb: u.storage_limit_gb,
        buffer_secs: u.buffer_secs,
        max_buffer_secs: MAX_BUFFER_SECS,
        sound: u.sound,
        toast: u.toast,
        toast_off: u.toast_off.clone(),
        autostart: u.autostart,
        autostart_tray: u.autostart_tray,
        close_to_tray: u.close_to_tray,
        hide_titlebar: u.hide_titlebar,
        clip_camera: u.clip_camera,
        camera_place: u.camera_place,
        camera_share: u.camera_share,
        camera_id: u.camera_id.clone(),
        camera_name: u.camera_name.clone(),
        camera_asked: u.camera_asked,
        #[cfg(windows)]
        camera_possible: true,
        #[cfg(not(windows))]
        camera_possible: camera_test::has_copy(),
        test_builds: u.test_builds,
        theme: u.theme.clone(),
        #[cfg(not(windows))]
        matugen: matugen::colors(),
        accent: u.accent.clone(),
        accent_color: u.accent_color.clone(),
        ui_scale: u.ui_scale,
        share_mb: u.share_mb,
        simple_settings: u.simple_settings,
        screen_monitor: u.screen_monitor.clone(),
        quality: u.quality.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        audio: u.audio.clone(),
        setup_done: u.setup_done,
        clips_dir: state.clips_dir().to_string_lossy().into_owned(),
        clips_dir_custom: state.clips_dir() != state.default_clips_dir,
        encoder: if force_cpu { gpu::Vendor::Cpu } else { gpu::detect() }.label().into(),
        gpu_encoding: !force_cpu && gpu::detect() != gpu::Vendor::Cpu,
        hdr: u.hdr,
        hdr_active,
        hdr_support,
    })
}

/// Returns the new key's label.
#[tauri::command]
async fn set_hotkey(app: AppHandle, state: tauri::State<'_, AppState>, hotkey: hotkey::Hotkey, which: Option<String>)
    -> Result<String, String>
{
    let slot = match which.as_deref() {
        Some("record") => hotkey::Slot::Record,
        Some("screenshot") => hotkey::Slot::Screenshot,
        Some("master") => hotkey::Slot::Master,
        Some("buffer") => hotkey::Slot::Buffer,
        Some("short") => hotkey::Slot::Short,
        Some("long") => hotkey::Slot::Long,
        _ => hotkey::Slot::Clip,
    };
    // An empty key removes it (right-click in the page); every action also has
    // a button in Clipper or the tray, so none of them needs a key.
    let mut u = state.user.lock().await;
    let same = |o: &hotkey::Hotkey| !o.is_none() && o.vk() == hotkey.vk() && o.shift == hotkey.shift && o.ctrl == hotkey.ctrl && o.alt == hotkey.alt;
    let others = [(hotkey::Slot::Clip, &u.hotkey), (hotkey::Slot::Record, &u.record_hotkey), (hotkey::Slot::Screenshot, &u.screenshot_hotkey),
                  (hotkey::Slot::Master, &u.master_hotkey), (hotkey::Slot::Buffer, &u.buffer_hotkey),
                  (hotkey::Slot::Short, &u.short_hotkey), (hotkey::Slot::Long, &u.long_hotkey)];
    if !hotkey.is_none() && others.iter().any(|(s, k)| *s != slot && same(k)) {
        return Err(i18n::t("That key is already used for another action"));
    }
    hotkey::apply(slot, &hotkey)?;
    clog!("{slot:?} key set to {}", hotkey.label());
    let label = hotkey.label();
    match slot {
        hotkey::Slot::Record => u.record_hotkey = hotkey,
        hotkey::Slot::Screenshot => u.screenshot_hotkey = hotkey,
        hotkey::Slot::Clip => u.hotkey = hotkey,
        hotkey::Slot::Master => u.master_hotkey = hotkey,
        hotkey::Slot::Buffer => u.buffer_hotkey = hotkey,
        hotkey::Slot::Short => u.short_hotkey = hotkey,
        hotkey::Slot::Long => u.long_hotkey = hotkey,
    }
    u.save(&state.settings_file).map_err(|e| e.to_string())?;
    let extra = !u.short_hotkey.is_none() || !u.long_hotkey.is_none();
    drop(u);
    if matches!(slot, hotkey::Slot::Short | hotkey::Slot::Long) {
        apply_buffer_len(&app, &state).await?;
        // A shorter clip is cut out with ffmpeg: fetch it now, not at the first clip.
        if extra {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = tools_for(&app).await {
                    clog!("ffmpeg for clip keys: {e}");
                }
            });
        }
    }
    Ok(label)
}

/// One kind of pop-up on or off (Settings → Notifications).
#[tauri::command]
async fn set_toast_kind(state: tauri::State<'_, AppState>, kind: String, on: bool) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.toast_off.retain(|k| *k != kind);
    if !on {
        u.toast_off.push(kind);
    }
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_clipping_enabled(app: AppHandle, on: bool) -> Result<(), String> {
    modes::set_clipping_enabled(&app, on).await
}

#[tauri::command]
async fn set_clip_mode(app: AppHandle, mode: settings::ClipMode) -> Result<(), String> {
    modes::set_clip_mode(&app, mode).await
}

/// A button in the "Game detected" toast: skip the game now or for good.
#[tauri::command]
async fn toast_action(app: AppHandle, action: String, game: String, hide: Option<bool>) -> Result<(), String> {
    // Not when a newer pop-up replaced this one in the meantime (it would be cut off).
    if hide != Some(false) {
        notify::hide(&app);
    }
    let st = app.state::<AppState>();
    // "Clip saved": `game` is the file.
    if matches!(action.as_str(), "play" | "edit" | "share") {
        let file = clips::checked_in(&st.clip_dirs(), &game)?;
        clog!("pop-up: {action} {}", file.display());
        if action != "share" {
            show_main(&app);
            #[cfg(not(windows))]
            hypr::focus_own();
            let _ = app.emit_to("main", "open-clip", serde_json::json!({ "path": game, "play": action == "play" }));
            return Ok(());
        }
        let image = file.extension().is_some_and(|e| ["png", "jpg", "jpeg"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        let mb = Some(st.user.lock().await.share_mb as f64).filter(|m| *m > 0.0 && !image);
        match share_clip(app.clone(), game, mb).await {
            Ok(_) => notify::toast(&app, true, i18n::k("Copied"), i18n::t("Paste it in Discord with Ctrl+V.")),
            Err(e) => report_error_t(&app, "Could not share the clip: {error}", &[("error", &e)]),
        }
        return Ok(());
    }
    match action.as_str() {
        "never" => {
            let mut u = st.user.lock().await;
            if !u.disabled_games.iter().any(|d| d.eq_ignore_ascii_case(&game)) {
                u.disabled_games.push(game.clone());
            }
            u.save(&st.settings_file).map_err(|e| e.to_string())?;
            clog!("game {game}: off (from the toast)");
        }
        "not_now" => clog!("game {game}: not now (from the toast)"),
        _ => return Err(format!("unknown action {action}")),
    }
    // Only while it is still this game (the toast may have stayed up after it closed).
    if st.status.lock().await.game.as_deref() == Some(game.as_str()) {
        if st.status.lock().await.buffer && st.screen.load(Ordering::SeqCst) {
            // The screen is being clipped: it goes on, only the game is skipped
            // (user_stopped would make the detector stop the screen buffer too).
            st.game_skipped.store(true, Ordering::SeqCst);
        } else {
            st.user_stopped.store(true, Ordering::SeqCst);
            if st.status.lock().await.buffer {
                let _ = modes::stop_buffer(&app).await;
            }
        }
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

/// Until then, buffer start/stop events show no pop-up (a buffer length change).
static BUFFER_QUIET: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
fn buffer_quiet() -> bool {
    BUFFER_QUIET.lock().unwrap().is_some_and(|t| std::time::Instant::now() < t)
}

/// Changing the length restarts a running buffer (OBS reads it on start).
#[tauri::command]
async fn set_buffer(app: AppHandle, state: tauri::State<'_, AppState>, secs: u32) -> Result<u32, String> {
    let secs = secs.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS);
    {
        let mut u = state.user.lock().await;
        u.buffer_secs = secs;
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    clog!("clip length set to {secs} s");
    apply_buffer_len(&app, &state).await?;
    Ok(secs)
}

/// A game's own settings (0.9.0, part 4); an empty one removes them.
#[tauri::command]
async fn set_game_override(app: AppHandle, state: tauri::State<'_, AppState>, name: String, settings: settings::GameOverride)
    -> Result<(), String>
{
    if settings.quality.as_deref().is_some_and(|q| !["high", "balanced", "small"].contains(&q)) {
        return Err("unknown quality".into());
    }
    let mut o = settings;
    o.buffer_secs = o.buffer_secs.map(|n| n.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS));
    {
        let mut u = state.user.lock().await;
        u.per_game.retain(|k, _| !k.eq_ignore_ascii_case(&name));
        if !o.is_empty() {
            u.per_game.insert(name.clone(), o.clone());
        }
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    clog!("settings of {name}: {o:?}");
    pergame::changed();
    if pergame::active().is_some_and(|a| a.eq_ignore_ascii_case(&name)) {
        apply_buffer_len(&app, &state).await?;
    }
    Ok(())
}

/// The length of a short or long clip key (0.9.0, part 3).
#[tauri::command]
async fn set_clip_len(app: AppHandle, state: tauri::State<'_, AppState>, which: String, secs: u32) -> Result<u32, String> {
    let secs = secs.clamp(MIN_BUFFER_SECS, MAX_BUFFER_SECS);
    {
        let mut u = state.user.lock().await;
        match which.as_str() {
            "short" => u.short_secs = secs,
            "long" => u.long_secs = secs,
            _ => return Err(format!("unknown clip key {which}")),
        }
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
    }
    clog!("{which} clip length set to {secs} s");
    apply_buffer_len(&app, &state).await?;
    Ok(secs)
}

/// Give OBS's buffer the length the settings need now (the longest clip key);
/// nothing when it already has it.
pub(crate) async fn apply_buffer_len(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let secs = state.user.lock().await.buffer_len();
    let before = {
        let mut o = state.obs.settings.lock().unwrap();
        if o.buffer_secs == secs {
            return Ok(());
        }
        std::mem::replace(&mut o.buffer_secs, secs)
    };
    // The recorder didn't take it: a next call must try again, not think it is done.
    let undo = || { let mut o = state.obs.settings.lock().unwrap(); if o.buffer_secs == secs { o.buffer_secs = before; } };
    clog!("buffer length set to {secs} s");
    let obs = &*state.obs;
    if !recorder::connected(obs).await {
        return Ok(()); // applied when OBS starts
    }
    let err = |e: anyhow::Error| e.to_string();
    let was_running = recorder::buffer_active(obs).await.map_err(|e| { undo(); err(e) })?;
    // Keep the game detector from restarting clipping while we change it
    // (a flag of its own: user_stopped may change meanwhile, e.g. a new game).
    state.buffer_changing.store(true, Ordering::SeqCst);
    if was_running {
        // Nothing stopped for the player: no "Clipping stopped" / "Clipping X" pop-ups.
        *BUFFER_QUIET.lock().unwrap() = Some(std::time::Instant::now() + std::time::Duration::from_secs(8));
    }
    let r = async {
    if was_running {
        recorder::stop_buffer(obs).await.map_err(err)?;
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            if !recorder::buffer_active(obs).await.map_err(err)? {
                break;
            }
        }
    }
    recorder::set_buffer_len(obs, secs).await.map_err(err)?;
    if was_running {
        recorder::start_buffer(obs).await.map_err(err)?;
    }
    Ok::<(), String>(())
    }
    .await;
    state.buffer_changing.store(false, Ordering::SeqCst);
    if r.is_err() {
        undo();
        // The buffer may not have come back: a restart that waited for this can run now.
        restart_if_pending(app).await;
    }
    r
}

/// The window's close button hides to the tray (true) or quits Clipper.
/// Read by the window event handler, which can't wait for the settings lock.
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);

/// sound | toast | test_builds | autostart | autostart_tray | close_to_tray | hide_titlebar
#[tauri::command]
async fn set_option(state: tauri::State<'_, AppState>, name: String, value: bool) -> Result<(), String> {
    let mut u = state.user.lock().await;
    match name.as_str() {
        "sound" => u.sound = value,
        "toast" => u.toast = value,
        "test_builds" => u.test_builds = value,
        "hide_titlebar" => u.hide_titlebar = value,
        "clip_camera" => { u.clip_camera = value; u.camera_asked = true }
        "camera_share" => u.camera_share = value,
        "camera_asked" => u.camera_asked = value,
        // Windows first: a refused Run entry must not leave a stored setting
        // that says otherwise.
        "autostart" => {
            autostart::apply(value, u.autostart_tray)?;
            u.autostart = value;
        }
        "autostart_tray" => {
            autostart::apply(u.autostart, value)?;
            u.autostart_tray = value;
        }
        "close_to_tray" => {
            u.close_to_tray = value;
            CLOSE_TO_TRAY.store(value, Ordering::SeqCst);
        }
        _ => return Err(format!("unknown option {name}")),
    }
    clog!("option {name} = {value}");
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_audio(app: AppHandle, state: tauri::State<'_, AppState>, audio: AudioSettings) -> Result<(), String> {
    let audio = {
        let mut u = state.user.lock().await;
        clog!("audio settings: {}", log::changed(&u.audio, &audio));
        u.audio = audio.clone();
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
        u.audio_for(pergame::active().as_deref())   // a running game may have its own game sound
    };
    let tracks_changed = {
        let mut s = state.obs.settings.lock().unwrap();
        let changed = recorder::sources_differ(&s.audio, &audio);
        s.audio = audio;
        changed
    };
    // A different number of tracks needs an OBS restart (when nothing runs).
    // (Without OBS running, its next start reads the new settings anyway.)
    if tracks_changed && recorder::connected(&state.obs).await && restart_for_settings(&state, &app).await {
        return Ok(());
    }
    if recorder::connected(&state.obs).await {
        state.obs.apply_audio().await.map_err(|e| format!("{e:#}"))?;
        let volume = state.obs.settings.lock().unwrap().audio.game_volume;
        if cfg!(windows) { soundapps::set_volume(&state.obs.client, volume).await; }
        // Make the game detector point Game Audio at the game again.
        state.obs_session.fetch_add(1, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
async fn list_audio_devices(state: tauri::State<'_, AppState>, output: bool)
    -> Result<Vec<obs::setup::Device>, String>
{
    obs::setup::list_devices(&state.obs.client, output).await.map_err(|e| format!("{e:#}"))
}

#[derive(Serialize)]
struct GameEntry {
    name: String,
    enabled: bool,
    /// Added by the user (can be removed again).
    custom: bool,
    /// Where it comes from ("Steam", "Epic Games", "Java Edition", …); empty for added apps.
    store: String,
    /// An added app's exe name (the app picker leaves it out); empty for games.
    exe: String,
}

#[tauri::command]
async fn list_running_apps() -> Result<Vec<games::RunningApp>, String> {
    // A game that runs is a game already (Game sound records it, it clips by itself): not
    // offered as an app (tester, 0.6.7: it showed up under extra apps while playing).
    tauri::async_runtime::spawn_blocking(|| {
        let game = games::Detector::new().detect(&[], &[]);
        let mut apps = games::running_apps();
        if let Some(g) = game {
            apps.retain(|a| a.pid == 0 || a.pid != g.pid);
        }
        apps
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_custom_game(state: tauri::State<'_, AppState>, app: games::AppRef) -> Result<(), String> {
    // The icon first: extracting it takes a while, and holding the settings lock
    // meanwhile would stall the Settings page and the OBS event follower.
    keep_app_icon(state.obs.data_dir.clone(), app.clone()).await;
    let mut u = state.user.lock().await;
    u.custom_games.retain(|g| !g.exe.eq_ignore_ascii_case(&app.exe));
    clog!("clip application added: {} ({})", app.name, app.exe);
    u.custom_games.push(app);
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn remove_custom_game(state: tauri::State<'_, AppState>, name: String) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.custom_games.retain(|g| g.name != name);
    clog!("clip application removed: {name}");
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_meters(state: tauri::State<'_, AppState>, on: bool) {
    if on && !state.meters.swap(true, Ordering::SeqCst) {
        METERS_LOGGED.store(false, Ordering::SeqCst);   // log what OBS reports once per opening
    }
    state.meters.store(on, Ordering::SeqCst);
}

/// The level meters log, once each time they are opened, which inputs OBS reports and
/// their loudest level during the first seconds, so a report shows why a meter stays empty.
static METERS_LOGGED: AtomicBool = AtomicBool::new(true);

#[tauri::command]
async fn list_games(state: tauri::State<'_, AppState>) -> Result<Vec<GameEntry>, String> {
    let names = tauri::async_runtime::spawn_blocking(games::installed_games)
        .await
        .map_err(|e| e.to_string())?;
    let u = state.user.lock().await;
    let enabled = |n: &str| !u.disabled_games.iter().any(|d| d.eq_ignore_ascii_case(n));
    let mut out: Vec<GameEntry> = u
        .custom_games
        .iter()
        .map(|g| GameEntry { enabled: enabled(&g.name), name: g.name.clone(), custom: true, store: String::new(), exe: g.exe.clone() })
        .collect();
    out.extend(names.into_iter().map(|(name, store)| GameEntry { enabled: enabled(&name), name, custom: false, store, exe: String::new() }));
    // Switched off but not in the list (Bedrock, a game uninstalled since, a
    // "Never for this game" from the pop-up): listed so it can be switched on again.
    for d in &u.disabled_games {
        if !out.iter().any(|g| g.name.eq_ignore_ascii_case(d)) {
            out.push(GameEntry { enabled: false, name: d.clone(), custom: false, store: String::new(), exe: String::new() });
        }
    }
    Ok(out)
}

#[tauri::command]
async fn set_game_enabled(state: tauri::State<'_, AppState>, name: String, enabled: bool) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.disabled_games.retain(|d| !d.eq_ignore_ascii_case(&name));
    if !enabled {
        u.disabled_games.push(name.clone());
    }
    clog!("game {name}: {}", if enabled { "on" } else { "off" });
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

/// "en", "nl" or "system". Returns the language that means ("en" or "nl").
#[tauri::command]
async fn set_language(app: AppHandle, state: tauri::State<'_, AppState>, lang: String) -> Result<&'static str, String> {
    if !["en", "nl", "system"].contains(&lang.as_str()) {
        return Err(format!("unknown language {lang}"));
    }
    let mut u = state.user.lock().await;
    u.language = lang;
    u.save(&state.settings_file).map_err(|e| e.to_string())?;
    i18n::set(&u.language);
    clog!("language = {} ({})", u.language, i18n::current());
    drop(u);
    tray_texts(&app);
    let status = state.status.lock().await.clone();
    update_tray(&app, &status);
    Ok(i18n::current())
}

#[tauri::command]
async fn set_theme(state: tauri::State<'_, AppState>, theme: String) -> Result<(), String> {
    if !["system", "light", "dark", "oled", "clipper"].contains(&theme.as_str()) && !(cfg!(not(windows)) && theme == "matugen") {
        return Err(format!("unknown theme {theme}"));
    }
    let mut u = state.user.lock().await;
    u.theme = theme;
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

/// "#rrggbb", lowercase, or None.
fn hex_color(c: &str) -> Option<String> {
    let h = c.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|x| x.is_ascii_hexdigit())).then(|| format!("#{}", h.to_ascii_lowercase()))
}

#[tauri::command]
async fn set_accent(state: tauri::State<'_, AppState>, accent: String, color: String) -> Result<(), String> {
    if !["blue", "neutral", "custom"].contains(&accent.as_str()) {
        return Err(format!("unknown accent {accent}"));
    }
    let color = hex_color(&color).ok_or_else(|| format!("not a colour: {color}"))?;
    let mut u = state.user.lock().await;
    u.accent = accent;
    u.accent_color = color;
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_update(state: tauri::State<'_, AppState>) -> Result<Option<updater::Update>, String> {
    let test = state.user.lock().await.test_builds;
    let r = updater::check(test).await.map_err(|e| format!("{e:#}"));
    // Only news is logged: "nothing new" every time the page asks said nothing.
    match &r {
        Ok(Some(u)) => clog!("update check: {} available", u.version),
        Ok(None) => crate::log::clear("update check"),
        Err(e) => crate::log::once("update check", &format!("update check failed: {e}")),
    }
    r
}

/// Downloads, swaps the exe and quits; the new version starts by itself.
#[tauri::command]
async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let update = updater::found(&version).ok_or_else(|| i18n::t("Check for updates again first"))?;
    // Updating restarts Clipper (and OBS): a running recording would be cut off.
    if app.state::<AppState>().status.lock().await.recording {
        return Err(i18n::t("Stop the recording first: updating restarts Clipper"));
    }
    if project::exporting() {
        return Err(i18n::t("Your video is still being made. Wait a moment, or stop it first."));
    }
    clog!("installing update {}", update.version);
    let h = app.clone();
    let hidden = !app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
    updater::install(&update, hidden, move |p| { let _ = h.emit("update-progress", p); })
        .await
        .map_err(|e| { clog!("ERROR update: {e:#}"); format!("{e:#}") })?;
    app.exit(0);
    Ok(())
}

/// Lines from the UI (errors, editor events) into clipper.log.
#[tauri::command]
fn ui_log(msg: String) {
    clog!("ui: {}", msg.chars().take(500).collect::<String>());
}

/// Windows 11 draws the window border itself (follows the rounded corners), in
/// the theme's accent colour. Returns false where that isn't supported, so the
/// page keeps its own border.
#[tauri::command]
fn set_frame_color(app: AppHandle, color: String) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::{COLORREF, HWND},
            Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND},
        };
        let hex = color.trim().trim_start_matches('#');
        let Ok(rgb) = u32::from_str_radix(hex, 16) else { return false };
        // COLORREF is 0x00BBGGRR.
        let cref = COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF));
        let Some(w) = app.get_webview_window("main") else { return false };
        let Ok(h) = w.hwnd() else { return false };
        let hwnd = HWND(h.0);
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const std::ffi::c_void, std::mem::size_of_val(&corner) as u32);
            return DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR,
                &cref as *const _ as *const std::ffi::c_void, std::mem::size_of::<COLORREF>() as u32).is_ok();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, color);
        true // the desktop draws the window's edge and rounds its corners: a line of ours would be cut off there
    }
}

/// Videos of a report that are bigger than `mb` become smaller copies in `dir` (`report-progress`: pct).
/// Gives what the originals were, for the status.
async fn shrink_videos(app: &AppHandle, files: &mut [std::path::PathBuf], mb: f64, dir: &std::path::Path) -> Result<String, String> {
    let mut were = String::new();
    for (n, f) in files.iter_mut().enumerate().filter(|(_, f)| report::is_video(f) && needs_fit(f, mb)) {
        let tools = tools_for(app).await?;
        let info = editor::probe(&tools, f).await.map_err(|e| i18n::tf("Could not read the clip: {error}", &[("error", &format!("{e:#}"))]))?;
        were += &format!("\nfile-{} was {:.0} MB: {}x{}, {:.0} fps, {:.1} s{}, sounds {:?}", n + 1, std::fs::metadata(&*f).map_or(0.0, |m| m.len() as f64 / 1e6),
            info.width, info.height, info.fps, info.duration, if info.hdr { ", HDR" } else { "" }, info.sources.iter().map(|t| t.name.as_str()).collect::<Vec<_>>());
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let req = editor::ExportRequest { path: info.path.clone(), end: info.duration, target_mb: Some(mb), ..Default::default() };
        let h = app.clone();
        *f = editor::export(&tools, dir, &info, &req, move |pc| { let _ = h.emit("report-progress", pc); }).await
            .map_err(|e| { clog!("ERROR problem report: {e:#}"); i18n::tf("Could not make the copy: {error}", &[("error", &format!("{e:#}"))]) })?;
    }
    Ok(were)
}

/// Report a problem: the text, the logs (personal details removed), pictures and videos go to Clipper's server.
#[tauri::command]
async fn send_report(app: AppHandle, state: tauri::State<'_, AppState>, text: String, files: Vec<String>) -> Result<(), String> {
    clog!("problem report: {}", text.chars().take(300).collect::<String>().replace('\n', " / "));
    let (mut files, mb) = report::check_files(&files).map_err(|e| format!("{e:#}"))?;
    let summary = report_summary(&state).await;
    let (data_dir, t) = (state.obs.data_dir.clone(), text.clone());
    let copies = data_dir.join("report-files");
    let made = shrink_videos(&app, &mut files, mb, &copies).await;
    let zip = match made {
        Ok(were) => tauri::async_runtime::spawn_blocking(move || report::report_zip(&data_dir, &t, &(summary + &were), &files))
            .await.map_err(|e| e.to_string()).and_then(|r| r.map_err(|e| format!("{e:#}"))),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_dir_all(&copies);
    let zip = zip?;
    let size = zip.len();
    report::send(&text, zip).await.map_err(|e| format!("{e:#}"))?;
    clog!("problem report sent ({} KB)", size / 1024);
    let _ = std::fs::remove_dir_all(state.obs.data_dir.join(report::PASTED));
    Ok(())
}

/// Loudest level per input (dB) in the last ~10 s, from every meter event OBS sends: the
/// "Audio check" in a report shows which sources really give sound.
static LEVELS: std::sync::Mutex<Vec<(String, f64, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

fn record_levels(list: &[(String, f64)]) {
    let now = std::time::Instant::now();
    let mut l = LEVELS.lock().unwrap();
    for (name, db) in list {
        let (name, db) = (name.as_str(), *db);
        // Linux only measures while someone looks: too little to call a source silent.
        if cfg!(windows) {
            notify::level(name, db);
        }
        match l.iter_mut().find(|(n, _, _)| n == name) {
            // A new loudest level, or the old one is over 10 s old: take this one.
            Some(e) if db >= e.1 || e.2.elapsed() > std::time::Duration::from_secs(10) => { e.1 = db; e.2 = now; }
            Some(_) => {}
            None => l.push((name.to_string(), db, now)),
        }
    }
}

/// One line per audio source for a report: kind, active (in the shown scene), in the
/// Screen scene, muted, its target program (exe only: titles are personal) and its
/// loudest level. Answers "why does this level bar stay empty" without the log.
#[cfg(not(windows))]
async fn audio_check(state: &AppState) -> String {
    let levels = LEVELS.lock().unwrap().clone();
    let audio = state.obs.settings.lock().unwrap().audio.clone();
    let mut lines = vec![format!("Audio check (gpu-screen-recorder, {}):", if state.obs.gsr.running().await.is_some() { "running" } else { "not running" })];
    for (name, source) in gsr::sources(&audio) {
        let level = levels.iter().find(|(n, _, _)| *n == name).map(|(_, db, t)| format!("{db:.0} dB {}s ago", t.elapsed().as_secs())).unwrap_or("no meter".into());
        lines.push(format!("  {name}: {source} · {level}"));
    }
    lines.join("\n")
}

#[cfg(windows)]
async fn audio_check(state: &AppState) -> String {
    let obs = &state.obs.client;
    let call = |r: &'static str, d: serde_json::Value| async move { obs.call(r, d).await.ok() };
    let Some(list) = call("GetInputList", json!({})).await else { return "Audio check: OBS did not answer".into() };
    let program = call("GetCurrentProgramScene", json!({})).await
        .and_then(|v| v["currentProgramSceneName"].as_str().map(String::from)).unwrap_or_default();
    let screen_items: Vec<String> = call("GetSceneItemList", json!({ "sceneName": screen::SCREEN_SCENE })).await
        .map(|v| v["sceneItems"].as_array().into_iter().flatten().filter_map(|i| i["sourceName"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    let levels = LEVELS.lock().unwrap().clone();
    let audio = screen::audio_inputs(obs).await.unwrap_or_default();
    let mut lines = vec![format!("Audio check (scene {program}, {} meter inputs):", levels.len())];
    for name in &audio {
        let kind = list["inputs"].as_array().into_iter().flatten().find(|i| i["inputName"] == name.as_str())
            .and_then(|i| i["inputKind"].as_str()).unwrap_or("?")
            .replace("wasapi_process_output_capture", "app").replace("wasapi_output_capture", "output").replace("wasapi_input_capture", "input");
        let active = call("GetSourceActive", json!({ "sourceName": name })).await.map(|v| v["videoActive"].as_bool().unwrap_or(false));
        let muted = call("GetInputMute", json!({ "inputName": name })).await.and_then(|v| v["inputMuted"].as_bool()).unwrap_or(false);
        let target = call("GetInputSettings", json!({ "inputName": name })).await
            .and_then(|v| v["inputSettings"]["window"].as_str().map(|w| w.rsplit(':').next().unwrap_or("").to_string()))
            .unwrap_or_default();
        let level = levels.iter().find(|(n, _, _)| n == name).map(|(_, db, t)| format!("{db:.0} dB {}s ago", t.elapsed().as_secs())).unwrap_or("no meter".into());
        lines.push(format!("  {name}: {kind}{}{}{}{} · {level}",
            match active { Some(true) => ", active", Some(false) => ", NOT active", None => "" },
            if screen_items.contains(name) { ", in Screen" } else { ", not in Screen" },
            if muted { ", MUTED" } else { "" },
            if target.is_empty() { String::new() } else { format!(", target {target}") }));
    }
    // A fresh look (issue #14): muted in the Windows mixer = clips without game/Discord sound.
    if let Some(pid) = state.obs.pid() {
        if let Ok((m, _)) = tauri::async_runtime::spawn_blocking(move || mixer::check(pid, false)).await {
            lines.push(format!("  Clipper's OBS in the Windows mixer: {}{}", m.line(), if m.silenced() { " ← clips have no game/Discord sound" } else { "" }));
        }
    } else {
        lines.push(format!("  {}", mixer::report_line()));
    }
    lines.push("OBS audio log:".into());
    let data = state.obs.data_dir.clone();
    let obs_lines = tauri::async_runtime::spawn_blocking(move || report::obs_audio_lines(&data, 14)).await.unwrap_or_default();
    lines.extend(obs_lines.lines().map(|l| format!("  {l}")));
    lines.join("\n")
}

/// Version, status and settings for a problem report (no secrets).
async fn report_summary(state: &AppState) -> String {
    // Right after the status line: a long report is shortened from the end.
    let check = audio_check(state).await;
    report_summary_base(state).await.replacen("\nQuality", &format!("\n{check}\nQuality"), 1)
}

async fn report_summary_base(state: &AppState) -> String {
    {
        let u = state.user.lock().await;
        let s = state.status.lock().await;
        let obs = state.obs.settings.lock().unwrap().clone();
        format!(
            "---\nVersion {} · {} · {}\nStatus: OBS {} · clipping {} · recording {} · screen mode {} · game {}\n\
             Quality {} ({}x{}, encoder {}{}) · buffer {} s · screen {}\nChanged settings (the rest is as Clipper comes): {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            s.obs, s.buffer, s.recording, s.screen, s.game.as_deref().unwrap_or("none"),
            u.quality, obs.width, obs.height, gpu::detect().label(),
            format!("{}{}", if obs.force_cpu { ", forced CPU" } else { "" }, if obs.hdr { ", HDR (AV1)" } else { "" }),
            u.buffer_secs, u.screen_monitor,
            log::changed(&settings::UserSettings::default(), &u),
        )
    }
}

/// Everything Clipper uses, with the licences.
#[tauri::command(async)]
fn open_licences(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let f = state.obs.data_dir.join("THIRD-PARTY.txt");
    std::fs::write(&f, include_str!("../../THIRD-PARTY.txt")).map_err(|e| e.to_string())?;
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(f).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn open_log_folder() -> Result<(), String> {
    let dir = log::path().and_then(|p| p.parent()).ok_or("no log folder")?;
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// Runs off the main thread: file work (a folder lock held during a big move,
// many clips on a slow drive) must not freeze the window.
#[tauri::command(async)]
fn delete_clip(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    state.pending_delete.lock().unwrap().remove(&path);
    trash_clip(&state, &path)
}

/// Deleted in the library, Undo still possible (`on`), or undone (`!on`). Kept so
/// that quitting within the 6 s still deletes them; a crash leaves them in place.
#[tauri::command]
fn hold_delete(state: tauri::State<'_, AppState>, paths: Vec<String>, on: bool) {
    let mut held = state.pending_delete.lock().unwrap();
    for p in paths {
        if on { held.insert(p); } else { held.remove(&p); }
    }
}

fn trash_clip(state: &AppState, path: &str) -> Result<(), String> {
    if let Some(r) = state.sharing.inbox.trash(std::path::Path::new(path)) {
        return r;
    }
    let dirs = state.clip_dirs();
    let p = clips::checked_in(&dirs, path)?;
    if let Some(name) = project::used_files(&state.obs.data_dir).get(&clips::fav_key(&p.to_string_lossy())) {
        return Err(i18n::tf("This clip is in the video “{name}”. Take it out there first.", &[("name", name)]));
    }
    // Still on its way to the editor: out of the library now, to the recycle bin once it has arrived.
    if let Some(root) = dirs.iter().find(|d| clips::checked(d, path).is_ok()) {
        if state.sharing.outbox.keep_deleted(&p, root) {
            clog!("clip deleted, kept until it has reached the editor: {}", p.display());
            return Ok(());
        }
    }
    // An ffmpeg just stopped (editor closed) may hold the file a moment longer.
    let mut r = clips::trash(&p);
    for _ in 0..6 {
        if r.is_ok() || !p.exists() { break; }
        std::thread::sleep(std::time::Duration::from_millis(250));
        r = clips::trash(&p);
    }
    if let Err(e) = r {
        clog!("ERROR could not move {} to the recycle bin: {e}", p.display());
        return Err(i18n::tf("Could not move it to the recycle bin: {error}", &[("error", &e)]));
    }
    clog!("clip moved to the recycle bin: {}", p.display());
    // Only folders that are Clipper's own: never remove a user's own (empty) folder.
    let ours: Vec<PathBuf> = dirs.into_iter().filter(|d| clips::is_ours(d)).collect();
    clips::remove_empty_folder(&p, &clips::root_keys(&ours));
    Ok(())
}

/// Share = put a file on the clipboard to paste in Discord. With a size limit
/// (MB) the clip is made to fit first, unless it already does. Fitted copies go
/// to `<data>/share` (not the library) and are cleaned up after a week without use.
/// Returns what was copied: "original", "fitted" or "reused".
#[tauri::command]
async fn share_clip(app: AppHandle, path: String, max_mb: Option<f64>) -> Result<String, String> {
    let h = app.clone();
    let (file, kind) = fit_for_share(&app, &path, max_mb, move |pc| { let _ = h.emit("share-progress", pc); }).await?;
    tauri::async_runtime::spawn_blocking(move || clips::copy_file(&file))
        .await
        .map_err(|e| e.to_string())??;
    Ok(kind.into())
}

/// Makes the Discord copy of a clip without touching the clipboard, so it can be
/// dragged afterwards (0.9.0). Progress: `prepare-progress` {path, pct}.
#[tauri::command]
async fn prepare_share(app: AppHandle, path: String, max_mb: Option<f64>) -> Result<String, String> {
    let (h, p) = (app.clone(), path.clone());
    let (_, kind) = fit_for_share(&app, &path, max_mb, move |pc| {
        let _ = h.emit("prepare-progress", serde_json::json!({ "path": p, "pct": pc }));
    }).await?;
    Ok(kind.into())
}

/// The file to share for `path` at `max_mb`: the clip itself when it fits (or is a
/// picture), else its copy in `<data>/share`, made now when needed: smaller, or with the camera
/// in the picture (`shared_camera`).
async fn fit_for_share(app: &AppHandle, path: &str, max_mb: Option<f64>, progress: impl Fn(u32) + Send + Sync + 'static)
    -> Result<(std::path::PathBuf, &'static str), String> {
    let st = app.state::<AppState>();
    // Off the runtime: checked_in canonicalizes every clips folder (slow on a sleeping drive).
    let (dirs, path) = (st.clip_dirs(), path.to_string());
    let p = tauri::async_runtime::spawn_blocking(move || clips::checked_in(&dirs, &path)).await.map_err(|e| e.to_string())??;
    let cam = shared_camera(st.user.lock().await.clone(), &st.obs.data_dir, &p);
    let fit = max_mb.filter(|mb| needs_fit(&p, *mb));
    if fit.is_none() && cam.is_none() { return Ok((p, "original")) }
    // Same clip (path, size, time) + same limit = the copy made before.
    let data = st.obs.data_dir.clone();
    let out_dir = data.join("share");
    let cached = out_dir.join(share_name(&p, max_mb, cam.as_ref()));
    if cached.is_file() {
        clog!("share: reusing {}", cached.display());
        let _ = std::fs::File::options().append(true).open(&cached)
            .and_then(|f| f.set_modified(std::time::SystemTime::now())); // keep it another week
        return Ok((cached, "reused"));
    }
    let tools = tools_for(app).await?;
    clog!("share: making a copy of {} (limit {max_mb:?} MB, camera {})", p.display(), cam.is_some());
    let info = editor::probe(&tools, &p)
        .await
        .map_err(|e| i18n::tf("Could not read the clip: {error}", &[("error", &format!("{e:#}"))]))?;
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let req = |target_mb| editor::ExportRequest {
        path: info.path.clone(), start: 0.0, end: info.duration, target_mb,
        camera: cam.as_ref().map(|c| c.0), cam: cam.as_ref().map(|c| c.1.clone()), ..Default::default()
    };
    let failed = |e: anyhow::Error| { clog!("ERROR share export: {e:#}"); i18n::tf("Could not make the copy: {error}", &[("error", &format!("{e:#}"))]) };
    let progress: std::sync::Arc<dyn Fn(u32) + Send + Sync> = std::sync::Arc::new(progress);
    let tell = || { let p = progress.clone(); move |pc| p(pc) };
    let mut out = editor::export(&tools, &out_dir, &info, &req(fit), tell()).await.map_err(failed)?;
    // It fitted by itself, but not with the camera in it.
    if let Some(mb) = max_mb.filter(|mb| fit.is_none() && needs_fit(&out, *mb)) {
        let _ = std::fs::remove_file(&out);
        out = editor::export(&tools, &out_dir, &info, &req(Some(mb)), tell()).await.map_err(failed)?;
    }
    let _ = std::fs::remove_dir_all(data.join("share-cache")); // left by older versions
    std::fs::rename(&out, &cached).map_err(|e| e.to_string())?;
    clog!("share: the copy is {:.1} MB", std::fs::metadata(&cached).map(|m| m.len() as f64 / 1e6).unwrap_or(0.0));
    Ok((cached, "fitted"))
}

/// The camera that goes into the picture of a copied or dragged clip, and where: only when the
/// user wants that (`camera_share`) and the clip has a loose camera.
fn shared_camera(u: settings::UserSettings, data_dir: &std::path::Path, clip: &std::path::Path) -> Option<(camera::Place, camera::Cam)> {
    if !u.camera_share { return None }
    let cam = camera::Cams::new(data_dir).of(clip)?;
    Some((cam.place.unwrap_or(u.camera_place).checked(), cam))
}

/// A video bigger than the limit (with 3 % room) has to be made smaller first.
fn needs_fit(p: &std::path::Path, mb: f64) -> bool {
    let size_mb = std::fs::metadata(p).map(|m| m.len() as f64 / 1e6).unwrap_or(f64::MAX);
    let is_image = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("jpg"));
    !is_image && size_mb > mb * 0.97
}

/// The picture for dragging `clips` (the first three of `count` files). Quick or not at all: the mouse button
/// is held, and without it the system shows its own.
async fn drag_picture(app: &AppHandle, clips: Vec<std::path::PathBuf>, count: usize, edge: [u8; 3], badge: Option<image::RgbaImage>) -> Option<drag_pic::Pic> {
    let first = clips.first()?.clone();
    let scale = app.get_webview_window("main").and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
    let is_image = |p: &std::path::Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("jpg"));
    // Each its own task: a still that takes too long is still made, for the next drag.
    let tasks: Vec<_> = clips.into_iter().take(3).map(|clip| {
        let h = app.clone();
        tauri::async_runtime::spawn(async move {
            if is_image(&clip) { return Some(clip) }
            let st = h.state::<AppState>();
            let tools = tools::installed(&st.obs.data_dir)?;
            thumbs::thumb(&tools, &st.obs.data_dir.join("thumbs"), &clip).await.ok().map(|t| t.0.into())
        })
    }).collect();
    // The drag waits for these: without a still in time it's a plain card.
    let until = tokio::time::Instant::now() + std::time::Duration::from_millis(250);
    let mut stills: Vec<Option<std::path::PathBuf>> = vec![];
    for t in tasks { stills.push(tokio::time::timeout_at(until, t).await.ok().and_then(|r| r.ok()).flatten()); }
    if stills.first().is_some_and(|s| s.is_none()) { clog!("drag: no still for the picture"); }
    let video = !is_image(&first);
    tauri::async_runtime::spawn_blocking(move || {
        let refs: Vec<Option<&std::path::Path>> = stills.iter().map(|s| s.as_deref()).collect();
        drag_pic::draw(&refs, count, video, scale, edge, badge.as_ref())
    }).await.ok()
}

/// The mouse button came up while `start_clip_drag` was still getting ready: then nothing is dragged.
#[tauri::command]
fn clip_drag_let_go() { drag::LET_GO.store(true, std::sync::atomic::Ordering::Relaxed); }

/// Drags clips out of Clipper (into Discord, Explorer …). Each clip goes as
/// itself, or as its copy when `max_mb` is set and it doesn't fit, or its camera goes along; that
/// copy must have been made before (`prepare_share`): a too-big original never
/// goes along unnoticed. `accent`: the page's accent colour, for the picture's edge; `badge`: the page's
/// count for several (a PNG data URL). "clip-drag-started" tells the page the system's picture is there.
/// Returns whether another program took them and, let go over Clipper itself, where (parts of the
/// window's width and height): from there the page lets the cards fly back.
#[tauri::command]
async fn start_clip_drag(app: AppHandle, paths: Vec<String>, max_mb: Option<f64>, accent: Option<[u8; 3]>, badge: Option<String>) -> Result<(bool, Option<(f64, f64)>), String> {
    drag::LET_GO.store(false, std::sync::atomic::Ordering::Relaxed);
    let st = app.state::<AppState>();
    let dirs = st.page_dirs();
    let (user, root) = (st.user.lock().await.clone(), st.obs.data_dir.clone());
    let data = root.join("share");
    // Off the runtime: checked_in canonicalizes every clips folder (slow on a sleeping drive).
    let (files, first) = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let mut files: Vec<std::path::PathBuf> = Vec::with_capacity(paths.len());
        let mut first = vec![];
        for path in &paths {
            let p = clips::checked_in(&dirs, path)?;
            if first.len() < 3 { first.push(p.clone()); }
            let cam = shared_camera(user.clone(), &root, &p);
            match cam.is_some() || max_mb.is_some_and(|mb| needs_fit(&p, mb)) {
                false => files.push(p),
                true => {
                    let cached = data.join(share_name(&p, max_mb, cam.as_ref()));
                    if !cached.is_file() {
                        return Err(i18n::t("This clip is made ready first. Drag again when it says “Ready to drag”."));
                    }
                    let _ = std::fs::File::options().append(true).open(&cached)
                        .and_then(|f| f.set_modified(std::time::SystemTime::now()));
                    files.push(cached);
                }
            }
        }
        Ok((files, first))
    }).await.map_err(|e| e.to_string())??;
    let t = std::time::Instant::now();
    let badge = badge.and_then(|b| {
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD.decode(b.strip_prefix("data:image/png;base64,")?).ok()?;
        image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok().map(|i| i.into_rgba8()).filter(|i| i.width() <= 512 && i.height() <= 512)
    });
    let pic = drag_picture(&app, first, files.len(), accent.unwrap_or([245; 3]), badge).await;
    if pic.is_none() || t.elapsed().as_millis() > 500 { clog!("drag: {} in {} ms", if pic.is_some() { "own picture" } else { "no own picture" }, t.elapsed().as_millis()); }
    #[cfg(windows)]
    let hwnd = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let n = files.len();
    #[cfg(not(windows))]
    {
        let tx = std::sync::Mutex::new(Some(tx));
        let w = app.get_webview_window("main").ok_or("no window")?;
        let h = app.clone();
        w.with_webview(move |page| {
            use gtk::prelude::Cast;
            let tx = std::rc::Rc::new(tx);
            let send = move |r| { if let Some(tx) = tx.lock().unwrap().take() { let _ = tx.send(r); } };
            let end = send.clone();
            if drag::let_go() { return send(Ok(false)); }
            match drag::drag_files(page.inner().upcast_ref(), &files, pic, move |ok| end(Ok(ok))) {
                Ok(()) => { let _ = h.emit("clip-drag-started", ()); }
                Err(e) => send(Err(e)),
            }
        }).map_err(|e| e.to_string())?;
    }
    // Before the drag, which keeps the window's thread until it ends: our card is on the screen, so the page's can go.
    #[cfg(windows)]
    let (ghost, pic) = tauri::async_runtime::spawn_blocking(move || (pic.as_ref().filter(|_| !drag::let_go()).and_then(drag::Ghost::show), pic)).await.map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let _ = app.emit("clip-drag-started", ());
    #[cfg(windows)]
    app.run_on_main_thread(move || { let r = drag::drag_files(hwnd, &files, pic.as_ref(), ghost); let _ = tx.send(r.map(|ok| (ok, drag::cursor_in(hwnd)))); }).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let (dropped, at) = rx.await.map_err(|e| e.to_string())??;
    #[cfg(not(windows))]
    let (dropped, at) = match rx.await.map_err(|e| e.to_string())?? {
        true => (true, None),
        false => (false, tauri::async_runtime::spawn_blocking(hypr::cursor_in_own).await.ok().flatten()),
    };
    let dropped = dropped && at.is_none();
    if dropped { clog!("drag: {n} file(s) dropped"); }
    Ok((dropped, at))
}

/// The editor's Camera tab: no question from the browser on top of the click on "Turn the camera on".
#[cfg(windows)]
fn allow_camera(w: &tauri::WebviewWindow) {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, PermissionRequestedEventHandler};
    let _ = w.with_webview(|v| unsafe {
        let Ok(core) = v.controller().CoreWebView2() else { return };
        let ask = PermissionRequestedEventHandler::create(Box::new(|_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut kind)?;
            if [COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE].contains(&kind) {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
            }
            Ok(())
        }));
        let _ = core.add_PermissionRequested(&ask, &mut 0);
    });
}

/// The page runs in a process of its own. When that stops, the window stays black until Clipper is
/// started again: load the page again, and say it in the log. (Its other processes come back by themselves.)
#[cfg(windows)]
fn revive_page(w: &tauri::WebviewWindow) {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
    let label = w.label().to_string();
    let _ = w.with_webview(move |v| unsafe {
        let Ok(core) = v.controller().CoreWebView2() else { return };
        let last = std::sync::Mutex::new(None::<std::time::Instant>);
        let failed = ProcessFailedEventHandler::create(Box::new(move |core, args| {
            let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            args.ProcessFailedKind(&mut kind)?;
            clog!("ERROR page process failed ({label}): kind {}", kind.0);
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                // A page that stops again right away isn't loaded over and over.
                let mut last = last.lock().unwrap();
                if last.is_none_or(|t| t.elapsed().as_secs() > 20) { core.Reload()? }
                *last = Some(std::time::Instant::now());
            }
            Ok(())
        }));
        let _ = core.add_ProcessFailed(&failed, &mut 0);
    });
}

/// File name of the copy of `clip` for `mb` (None = no limit): readable (it is what Discord
/// shows) plus a short hash of path, size, modified time, limit and the camera with its place.
fn share_name(clip: &std::path::Path, mb: Option<f64>, cam: Option<&(camera::Place, camera::Cam)>) -> String {
    use sha2::{Digest, Sha256};
    let md = std::fs::metadata(clip).ok();
    let stamp = md.as_ref().and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let limit = mb.map(|mb| mb.to_string()).unwrap_or_default();
    let mut key = format!("{}|{}|{stamp}|{limit}", clip.display(), md.map(|m| m.len()).unwrap_or(0));
    if let Some((p, c)) = cam { key += &format!("|{}|{}|{:.4}|{:.4}|{:.4}", c.file.display(), c.offset, p.x, p.y, p.w); }
    let hash: String = Sha256::digest(key.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    let stem = clip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "clip".into());
    match mb {
        Some(mb) => format!("{stem} (Discord {mb} MB) {hash}.mp4"),
        None => format!("{stem} (camera) {hash}.mp4"),
    }
}

/// Which Discord sizes of this clip were made before and can be copied again
/// without waiting (the Copy menu marks them "Ready"). 0 = the original with its camera.
#[tauri::command]
async fn shared_sizes(state: tauri::State<'_, AppState>, path: String) -> Result<Vec<u32>, String> {
    let p = clips::checked_in(&state.clip_dirs(), &path)?;
    let dir = state.obs.data_dir.join("share");
    let cam = shared_camera(state.user.lock().await.clone(), &state.obs.data_dir, &p);
    Ok([0u32, 20, 50, 1000].into_iter().filter(|mb| dir.join(share_name(&p, Some(*mb as f64).filter(|m| *m > 0.0), cam.as_ref())).is_file()).collect())
}

/// Fitted share copies not used for a week (each copy renews the date).
fn clean_share_dir(data_dir: &std::path::Path) {
    let Ok(dir) = std::fs::read_dir(data_dir.join("share")) else { return };
    for e in dir.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(7 * 24 * 3600));
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Async (off the main thread): checked_in canonicalizes every clips folder,
/// which can block for seconds on a slow or unplugged drive.
#[tauri::command]
async fn reveal_clip(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    let dirs = state.page_dirs();
    tauri::async_runtime::spawn_blocking(move || clips::reveal(&clips::checked_in(&dirs, &path)?))
        .await
        .map_err(|e| e.to_string())?
}

/// Where OBS writes a clip before Clipper moves it into the clips folder: on
/// the same drive, so the move is instant and big recordings don't fill C:
/// (also for the default Videos\Clipper, which may be on another drive).
fn incoming_dir(clips_dir: &std::path::Path) -> PathBuf {
    clips_dir.join(clips::INCOMING)
}

/// Files OBS finished while Clipper wasn't there to move them (quit, update or
/// a crash during a recording): put them in the library under "Recovered".
/// Only files from before this start, so nothing OBS is writing now.
async fn recover_leftovers(app: AppHandle, started: std::time::SystemTime) {
    let st = app.state::<AppState>();
    // "Screen" folders from before 0.5.16 become "Desktop" ones.
    let all = st.clip_dirs();
    let data = st.obs.data_dir.clone();
    let renamed = tauri::async_runtime::spawn_blocking(move || {
        clips::remove_stale_parts(&all);
        let moves: Vec<_> = all.iter().flat_map(|d| {
            let mut m = clips::rename_old_desktop_folders(d);
            m.extend(clips::name_recordings(d));
            m
        }).collect();
        if !moves.is_empty() {
            clips::Favorites::new(&data).moved_many(&moves);
            clips::Recorded::new(&data).moved_many(&moves);
        }
        moves.len()
    }).await.unwrap_or(0);
    if renamed > 0 {
        clog!("moved {renamed} files from the old Screen folders to Desktop");
        let _ = app.emit("clips-changed", ());
    }
    let clips_dir = st.clips_dir();
    let mut dirs = vec![st.obs.data_dir.join("incoming"), clips_dir.join(clips::INCOMING)];
    dirs.extend(st.clip_dirs().iter().map(|d| d.join(clips::INCOMING)));
    dirs.sort();
    dirs.dedup();
    let found = tauri::async_runtime::spawn_blocking(move || {
        let mut out = vec![];
        for d in dirs {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                let video = p.extension().and_then(|x| x.to_str())
                    .is_some_and(|x| ["mp4", "mkv", "mov"].contains(&x.to_ascii_lowercase().as_str()));
                let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m < started);
                let partial = p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with(".part"));
                if video && old && !partial && p.is_file() {
                    out.push(p);
                }
            }
        }
        out
    }).await.unwrap_or_default();
    for p in found {
        match adopt_blocking(&p.to_string_lossy(), clips_dir.clone(), Some("Recovered".into())).await {
            Ok(dst) => {
                clog!("recovered {} → {}", p.display(), dst.display());
                let _ = app.emit("clip-saved", dst.to_string_lossy());
            }
            Err(e) => clog!("could not recover {}: {e:#}", p.display()),
        }
    }
}

/// Windows folder picker. None when cancelled.
#[tauri::command]
async fn pick_folder(app: AppHandle, start: Option<String>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut d = app.dialog().file().set_title(i18n::t("Choose a folder for your clips"));
    if let Some(s) = start.filter(|s| std::path::Path::new(s).is_dir()) {
        d = d.set_directory(s);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || d.blocking_pick_folder()).await.map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}

/// A file for a problem report; `pic` is a video's still (none without ffmpeg).
#[derive(Serialize)]
struct ReportFile {
    path: String,
    video: bool,
    pic: Option<String>,
    mb: f64,
}

/// Pictures and videos for a problem report; opens in the folder of the last time. The page may
/// show what was picked, wherever it is.
#[tauri::command]
async fn pick_report_files(app: AppHandle, start: Option<String>) -> Result<Vec<ReportFile>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut d = app.dialog().file().set_title(i18n::t("Add files to the report"))
        .add_filter(i18n::t("Pictures and videos"), &["png", "jpg", "jpeg", "gif", "webp", "mp4", "mkv", "mov"]);
    if let Some(s) = start.filter(|s| std::path::Path::new(s).is_dir()) { d = d.set_directory(s) }
    let picked = tauri::async_runtime::spawn_blocking(move || d.blocking_pick_files()).await.map_err(|e| e.to_string())?;
    Ok(report_files(&app, picked.unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok())).await)
}

/// The files that were copied in Explorer, for a paste in the problem report.
#[tauri::command]
async fn paste_report_files(app: AppHandle) -> Result<Vec<ReportFile>, String> {
    let all = tauri::async_runtime::spawn_blocking(clips::copied_files).await.map_err(|e| e.to_string())?;
    Ok(report_files(&app, all.into_iter().filter(|p| p.is_file() && report::takes(p))).await)
}

/// A picture on the clipboard (a screenshot) for the problem report, as the page got it.
#[tauri::command]
async fn paste_report_picture(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<Vec<ReportFile>, String> {
    let ext = request.headers().get("x-ext").and_then(|v| v.to_str().ok()).filter(|e| ["png", "jpeg", "gif", "webp"].contains(e)).ok_or("not a picture")?;
    let tauri::ipc::InvokeBody::Raw(b) = request.body() else { return Err("no data".into()) };
    let dir = app.state::<AppState>().obs.data_dir.join(report::PASTED);
    let p = dir.join(format!("{}.{ext}", now_ms()));
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&p, b)).map_err(|e| e.to_string())?;
    Ok(report_files(&app, std::iter::once(p)).await)
}

/// The report takes six; the page says so when there are more.
async fn report_files(app: &AppHandle, all: impl Iterator<Item = std::path::PathBuf>) -> Vec<ReportFile> {
    let data = app.state::<AppState>().obs.data_dir.clone();
    let mut files = vec![];
    for p in all.take(report::FILES_MAX + 1) {
        let _ = app.asset_protocol_scope().allow_file(&p);
        let video = report::is_video(&p);
        let pic = match tools::installed(&data).filter(|_| video) {
            Some(t) => thumbs::thumb(&t, &data.join("thumbs"), &p).await.ok().map(|t| t.0),
            None => None,
        };
        files.push(ReportFile { mb: std::fs::metadata(&p).map_or(0.0, |m| m.len() as f64 / 1e6), path: p.to_string_lossy().into_owned(), video, pic });
    }
    files
}

#[derive(Serialize)]
struct ClipsDirChange {
    /// The folder now in use.
    dir: String,
    /// Clips still in `old` (not moved, or in use); the library keeps showing them.
    left: usize,
    old: String,
}

/// Use another clips folder ("" = back to Videos\Clipper). A folder that
/// already holds other things gets a "Clipper" folder inside it. New clips go
/// to the new folder right away; with `move_clips`, the existing clips (and
/// their stars) follow.
#[tauri::command]
async fn set_clips_dir(app: AppHandle, path: String, move_clips: bool) -> Result<ClipsDirChange, String> {
    let st = app.state::<AppState>();
    if st.status.lock().await.recording {
        return Err(i18n::t("Stop the recording first"));
    }
    if st.moving.swap(true, Ordering::SeqCst) {
        return Err(i18n::t("Clips are still being moved; wait until that is done"));
    }
    let r = change_clips_dir(&app, path.trim(), move_clips).await;
    st.moving.store(false, Ordering::SeqCst);
    let _ = app.emit("clips-moving", false);
    r
}

/// The real path of `p`, also when it doesn't exist yet (then its parent's).
fn canon(p: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) => std::fs::canonicalize(parent).map(|c| c.join(name)).unwrap_or(p.to_path_buf()),
        _ => p.to_path_buf(),
    })
}

async fn change_clips_dir(app: &AppHandle, path: &str, move_clips: bool) -> Result<ClipsDirChange, String> {
    let st = app.state::<AppState>();
    let old = st.clips_dir();
    let new = if path.is_empty() { st.default_clips_dir.clone() } else { clips::target_for(std::path::Path::new(path)) };
    // All checks before anything is created on disk.
    if !new.is_absolute() {
        return Err(i18n::t("Choose a complete folder, like D:\\Clips"));
    }
    let (canon_old, canon_new) = (canon(&old), canon(&new));
    let same = canon_new == canon_old;
    if !same && (canon_new.starts_with(&canon_old) || canon_old.starts_with(&canon_new)) {
        return Err(i18n::t("Pick a folder that is not inside the current clips folder (or the other way around)"));
    }
    // Nor inside (or around) an earlier clips folder the library still shows:
    // those clips would drop out of the library.
    if !same {
        let mut others = vec![st.default_clips_dir.clone()];
        others.extend(st.other_clip_dirs.read().unwrap().iter().cloned());
        for d in others.into_iter().filter(|d| d.is_dir() && clips::is_ours(d)) {
            let c = canon(&d);
            if c != canon_new && c != canon_old && (canon_new.starts_with(&c) || c.starts_with(&canon_new)) {
                return Err(i18n::tf("Pick a folder that is not inside {folder} (or the other way around): Clipper still shows the clips there", &[("folder", &d.display())]));
            }
        }
    }
    if canon_new.starts_with(canon(&st.obs.data_dir)) {
        return Err(i18n::t("That is Clipper's own data folder; pick another one"));
    }
    if installer::install_folder().is_some_and(|d| canon_new.starts_with(canon(&d))) {
        return Err(i18n::t("That is where Clipper is installed; pick another folder"));
    }
    // target_for picked "<folder>\Clipper" without looking inside it: never claim
    // (and later size-limit) a folder of someone else's files.
    if !path.is_empty() && !same && !clips::is_ours(&new) && !clips::is_empty(&new) {
        return Err(i18n::tf("{folder} already has other files in it; pick another folder", &[("folder", &new.display())]));
    }
    if move_clips && !same && !clips::is_ours(&old) {
        return Err(i18n::tf(
            "Clipper can't move the clips out of {folder}: it doesn't know that folder as its own. Untick “Move my clips to the new folder” and move them yourself.",
            &[("folder", &old.display())],
        ));
    }
    std::fs::create_dir_all(&new).map_err(|e| i18n::tf("Can't use {folder}: {error}", &[("folder", &new.display()), ("error", &e)]))?;
    clips::mark(&new).map_err(|e| i18n::tf("Clipper can't write in {folder}: {error}", &[("folder", &new.display()), ("error", &e)]))?;
    app.asset_protocol_scope().allow_directory(&new, true).map_err(|e| e.to_string())?;

    // Switch first, so a clip saved while the old ones move lands in the new folder.
    *st.clips_dir.write().unwrap() = new.clone();
    {
        let mut u = st.user.lock().await;
        u.clips_dir = if new == st.default_clips_dir { String::new() } else { new.to_string_lossy().into_owned() };
        // The old folder's clips stay in the library until they are moved.
        u.old_clips_dirs.retain(|d| canon(std::path::Path::new(d)) != canon_new);
        if !same && clips::is_ours(&old) && old != st.default_clips_dir
            && !u.old_clips_dirs.iter().any(|d| canon(std::path::Path::new(d)) == canon_old)
        {
            u.old_clips_dirs.push(old.to_string_lossy().into_owned());
        }
        *st.other_clip_dirs.write().unwrap() = u.old_clips_dirs.iter().map(PathBuf::from).collect();
        u.save(&st.settings_file).map_err(|e| e.to_string())?;
    }
    let incoming = incoming_dir(&new);
    st.obs.set_incoming(incoming.clone());
    if recorder::connected(&st.obs).await {
        if let Err(e) = recorder::set_record_dir(&st.obs, &incoming).await {
            clog!("ERROR SetRecordDirectory: {e:#}");
        }
    }

    let (mut moved, mut left) = (0, 0);
    if move_clips && !same {
        (moved, left) = move_clips_now(app, &old, &new).await?;
    } else if !same && st.clip_dirs().iter().any(|d| canon(d) == canon_old) {
        // Only when the library still shows the old folder (it is Clipper's).
        left = clips::list(&old).len();
    }
    clog!("clips folder {} → {} (moved {moved}, {left} still in the old folder)", old.display(), new.display());
    Ok(ClipsDirChange { dir: new.to_string_lossy().into_owned(), left, old: old.to_string_lossy().into_owned() })
}

async fn move_clips_now(app: &AppHandle, from: &std::path::Path, to: &std::path::Path) -> Result<(usize, usize), String> {
    let st = app.state::<AppState>();
    let _ = app.emit("clips-moving", true);
    let favs = clips::Favorites::new(&st.obs.data_dir);
    let rec = clips::Recorded::new(&st.obs.data_dir);
    let (o, n) = (from.to_path_buf(), to.to_path_buf());
    let r = tauri::async_runtime::spawn_blocking(move || clips::move_all(&o, &n, &favs, &rec)).await.map_err(|e| e.to_string());
    let _ = app.emit("clips-moving", false);
    r
}

#[tauri::command]
async fn open_clips_folder(state: tauri::State<'_, AppState>, folder: Option<String>) -> Result<(), String> {
    // A game's folder (the library's filter) in whichever clips folder holds it.
    let dir = folder
        .filter(|f| !f.is_empty())
        .and_then(|f| state.clip_dirs().into_iter().map(|d| d.join(clips::sanitize(&f))).find(|d| d.is_dir()))
        .unwrap_or_else(|| state.clips_dir());
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Keeps a running app's icon in <data>/icons (as a detected game's is), so the games list
/// and the library show it before the app was ever clipped. Does nothing when it has one.
async fn keep_app_icon(data_dir: std::path::PathBuf, app: games::AppRef) {
    let file = data_dir.join("icons").join(format!("{}.png", clips::sanitize(&app.name)));
    if file.exists() {
        return;
    }
    let png = tauri::async_runtime::spawn_blocking(move || games::running_icon(&app.exe)).await.ok().flatten();
    if let Some(png) = png {
        let _ = std::fs::create_dir_all(file.parent().unwrap()).and_then(|_| std::fs::write(&file, png));
    }
}

/// Icons by game/app name (data: URLs) for the library and the games list:
/// Steam's library icons, and the program icons kept when a game or app was seen.
#[tauri::command]
async fn game_icons(state: tauri::State<'_, AppState>) -> Result<std::collections::HashMap<String, String>, String> {
    // Added apps without an icon yet (added before 0.6.7, never clipped): take it from the
    // program if it runs now.
    let customs = state.user.lock().await.custom_games.clone();
    for app in customs {
        keep_app_icon(state.obs.data_dir.clone(), app).await;
    }
    let kept = state.obs.data_dir.join("icons");
    let clip_dirs = state.clip_dirs();
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = std::collections::HashMap::new();
        let mut counts = [0usize; 3];   // kept, from exe files, from Steam
        for e in std::fs::read_dir(&kept).into_iter().flatten().flatten() {
            let p = e.path();
            if let (Some(name), Ok(b)) = (p.file_stem().and_then(|s| s.to_str()), std::fs::read(&p)) {
                out.insert(name.to_string(), games::data_url(&b, "image/png"));
                counts[0] += 1;
            }
        }
        // Steam's PNG icons first. Steam's JPG icons can't be transparent (round
        // icons get black corners there), so the program file's own icon wins
        // over those and the JPG is only a fallback.
        let is_png = |p: &std::path::Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let (steam_png, steam_jpg): (Vec<_>, Vec<_>) = games::steam_icons().into_iter().partition(|(_, p)| is_png(p));
        let have: std::collections::HashSet<String> = steam_png.iter().map(|(n, _)| n.clone()).collect();
        let mut from_exe = std::collections::HashSet::new();
        let exe_icons = games::exe_icons(&have);
        // An engine's default icon is not the game's: Steam's JPG is better there.
        let untrusted = games::engine_default_icons(&exe_icons);
        counts[1] = exe_icons.len();
        for (name, png) in exe_icons {
            out.insert(clips::sanitize(&name), games::data_url(&png, "image/png"));
            out.insert(name.clone(), games::data_url(&png, "image/png"));
            from_exe.insert(name);
        }
        for (name, p) in steam_png.into_iter().chain(steam_jpg.into_iter().filter(|(n, _)| !from_exe.contains(n) || untrusted.contains(n))) {
            if let Ok(b) = std::fs::read(&p) {
                let mime = if is_png(&p) { "image/png" } else { "image/jpeg" };
                // By the folder name too: that is how the library knows a game.
                out.insert(clips::sanitize(&name), games::data_url(&b, mime));
                out.insert(name, games::data_url(&b, mime));
                counts[2] += 1;
            }
        }
        log_missing_icons(&out, &clip_dirs, counts);
        out
    })
    .await
    .map_err(|e| e.to_string())
}

/// Which game folders in the library have no icon, and why (issue #32). Logged only when
/// it changes, since the library asks for the icons at every start and game change.
fn log_missing_icons(icons: &std::collections::HashMap<String, String>, clip_dirs: &[std::path::PathBuf], counts: [usize; 3]) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    const NOT_GAMES: [&str; 5] = ["Desktop", "Recordings", "Screenshots", "Recovered", "Clipper"];
    let mut folders: Vec<String> = clip_dirs.iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !NOT_GAMES.contains(&n.as_str()) && !icons.contains_key(n))
        .collect();
    folders.sort();
    folders.dedup();
    // The reasons scan every store: only when the set of folders without an icon changed.
    static LAST_FOLDERS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let head = format!("icons: {} kept, {} from exe files, {} from Steam", counts[0], counts[1], counts[2]);
    {
        let mut lf = LAST_FOLDERS.lock().unwrap();
        if *lf == folders && LAST.lock().unwrap().starts_with(&head) {
            return;
        }
        *lf = folders.clone();
    }
    let missing = games::icon_missing_reasons(&folders);
    let line = format!("icons: {} kept, {} from exe files, {} from Steam; no icon for: {}",
        counts[0], counts[1], counts[2], if missing.is_empty() { "none".into() } else { missing.join("; ") });
    let mut last = LAST.lock().unwrap();
    if *last != line {
        clog!("{line}");
        *last = line;
    }
}

async fn tools_for(app: &AppHandle) -> Result<tools::Tools, String> {
    let st = app.state::<AppState>();
    let h = app.clone();
    tools::ensure(&st.obs.data_dir, move |p| { let _ = h.emit("tools-progress", p); })
        .await
        .map_err(|e| i18n::tf("Could not get ffmpeg: {error}", &[("error", &format!("{e:#}"))]))
}

#[tauri::command]
async fn editor_open(app: AppHandle, path: String) -> Result<editor::ClipInfo, String> {
    let st = app.state::<AppState>();
    let seq = st.editor_seq.fetch_add(1, Ordering::SeqCst) + 1;
    // Work for the clip open before (its picture passes) stops: a heavy
    // ffmpeg per clip clicked through would pile up otherwise.
    for a in st.editor_work.lock().unwrap().drain(..) { a.abort(); }
    let p = clips::checked_in(&st.clip_dirs(), &path)?;
    let tools = tools_for(&app).await?;
    // A fresh folder per opened clip (named by its open number): scrub images
    // still being made for a previous clip can't end up in this one.
    let root = st.obs.data_dir.join("editor-cache");
    let cache = root.join(seq.to_string());
    let info = {
        let (t, c, p) = (tools.clone(), cache.clone(), p.clone());
        editor_job(&st, async move { editor::open(&t, &c, &p).await }).await
            .ok_or_else(|| i18n::t("The editor was closed"))?
            .map_err(|e| i18n::tf("Could not open the clip: {error}", &[("error", &format!("{e:#}"))]))?
    };
    // A slower open of an earlier clip must not replace a newer one.
    let mut ed = st.editor.lock().await;
    if st.editor_seq.load(Ordering::SeqCst) != seq {
        let _ = std::fs::remove_dir_all(&cache); // only its own folder
        return Err(i18n::t("Another clip was opened meanwhile"));
    }
    // Folders of earlier opens; a newer open's folder stays.
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        if e.file_name().to_str().and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| n < seq) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    clog!("editor: opened {} ({:.1} s, {} sources)", info.name, info.duration, info.sources.len());
    *ed = Some(info.clone());
    Ok(info)
}

#[tauri::command]
async fn editor_export(app: AppHandle, mut request: editor::ExportRequest) -> Result<String, String> {
    let st = app.state::<AppState>();
    let info = st.editor.lock().await.clone().ok_or_else(|| i18n::t("No clip is open in the editor"))?;
    if info.path != request.path {
        return Err(i18n::t("The editor has a different clip open"));
    }
    let tools = tools_for(&app).await?;
    let cams = camera::Cams::new(&st.obs.data_dir);
    request.cam = cams.of(std::path::Path::new(&info.path));
    clog!("editor: export {:.2}-{:.2} parts {:?} fade {} volumes {:?}", request.start, request.end, request.keep, request.fade, request.volumes);
    let h = app.clone();
    // The edited copy goes next to the original (its game folder).
    let folder = std::path::Path::new(&info.path).parent().map(|p| p.to_path_buf()).unwrap_or(st.clips_dir());
    let out = editor::export(&tools, &folder, &info, &request, move |p| { let _ = h.emit("export-progress", p); })
        .await
        .map_err(|e| { clog!("ERROR editor export: {e:#}"); format!("{e:#}") })?;
    let rec = clips::Recorded::new(&st.obs.data_dir);
    rec.set(&out, rec.of(std::path::Path::new(&info.path)));
    // Not in the picture: the new clip keeps the camera next to it, cut the same way.
    if let (None, Some(cam)) = (request.camera, &request.cam) {
        let file = cams.dir().join(format!("{}-edit.mp4", (camera::clock() * 1000.0) as u64));
        match editor::cut_camera(&tools, cam, &editor::keep_ranges(&request, info.duration), &file).await {
            Ok(()) => cams.set(&out, camera::Cam { file, offset: 0.0, place: cam.place }),
            Err(e) => clog!("ERROR the camera of the edited clip: {e:#}"),
        }
    }
    clog!("editor: saved {}", out.display());
    let _ = app.emit("clip-saved", out.to_string_lossy());
    after_new_file_keeping(&app, &[PathBuf::from(&info.path)]).await;
    Ok(out.to_string_lossy().into_owned())
}

/// The camera of a clip, for the editor: its file, when it starts and where it sits.
#[tauri::command]
async fn clip_camera(state: tauri::State<'_, AppState>, path: String) -> Result<Option<serde_json::Value>, String> {
    let p = clips::checked_in(&state.clip_dirs(), &path)?;
    let general = state.user.lock().await.camera_place;
    Ok(camera::Cams::new(&state.obs.data_dir).of(&p)
        .map(|c| json!({ "file": c.file.to_string_lossy(), "offset": c.offset, "place": c.place.unwrap_or(general) })))
}

#[tauri::command(async)]
fn clip_camera_place(state: tauri::State<'_, AppState>, path: String, place: camera::Place) -> Result<(), String> {
    camera::Cams::new(&state.obs.data_dir).place(&clips::checked_in(&state.clip_dirs(), &path)?, place);
    Ok(())
}

/// Throw this clip's camera away.
#[tauri::command(async)]
fn clip_camera_drop(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    let p = clips::checked_in(&state.clip_dirs(), &path)?;
    let cams = camera::Cams::new(&state.obs.data_dir);
    if let Some(name) = cams.of(&p).and_then(|c| project::used_files(&state.obs.data_dir).remove(&clips::fav_key(&c.file.to_string_lossy()))) {
        return Err(i18n::tf("This camera is in the video “{name}”. Take it out there first.", &[("name", &name)]));
    }
    cams.drop_of(&p);
    clog!("camera: removed from {}", p.display());
    Ok(())
}

/// Where the camera sits unless a clip has its own place.
#[tauri::command]
async fn set_camera_place(state: tauri::State<'_, AppState>, place: camera::Place) -> Result<(), String> {
    let mut u = state.user.lock().await;
    u.camera_place = place.checked();
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

/// Which camera is meant ("" = every camera). Doesn't open it.
#[tauri::command]
async fn set_camera(state: tauri::State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    let mut u = state.user.lock().await;
    (u.camera_id, u.camera_name) = (id, name);
    crate::clog!("camera chosen: {}", if u.camera_id.is_empty() { "every camera" } else { &u.camera_name });
    u.save(&state.settings_file).map_err(|e| e.to_string())
}

#[tauri::command]
fn camera_state() -> &'static str { camera::state() }

/// Save the frame at `time` of the open clip as a PNG next to it.
#[tauri::command]
async fn editor_frame(app: AppHandle, time: f64) -> Result<String, String> {
    let st = app.state::<AppState>();
    let info = st.editor.lock().await.clone().ok_or_else(|| i18n::t("No clip is open in the editor"))?;
    let tools = tools_for(&app).await?;
    let out = editor::save_frame(&tools, &info, time)
        .await
        .map_err(|e| { clog!("ERROR editor frame: {e:#}"); format!("{e:#}") })?;
    // A plain screenshot: dated when it was saved, not "Edited" with the clip's time.
    clog!("editor: saved frame {}", out.display());
    // A small PNG: no storage-limit run (it could delete the clip being edited).
    let _ = app.emit("clip-saved", out.to_string_lossy());
    Ok(out.to_string_lossy().into_owned())
}

/// Keyframe images for instant scrubbing; made after the editor is open.
#[tauri::command]
async fn editor_thumbs(app: AppHandle) -> Result<Vec<(f64, String)>, String> {
    let st = app.state::<AppState>();
    let info = st.editor.lock().await.clone().ok_or_else(|| i18n::t("No clip is open in the editor"))?;
    let tools = tools_for(&app).await?;
    let cache = std::path::PathBuf::from(&info.cache);
    if let Some(all) = thumbs::key(std::path::Path::new(&info.path)).and_then(|k| editor::kept_strip(&st.obs.data_dir.join("editor-strips"), &k)) {
        return Ok(all);
    }
    let th = editor_job(&st, async move { editor::keyframe_thumbs(&tools, std::path::Path::new(&info.path), &cache, info.start, info.hdr).await })
        .await;
    if th.as_ref().is_some_and(|t| t.is_empty()) { clog!("editor: no scrub images"); }
    Ok(th.unwrap_or_default())
}

/// More scrub images (about 900 for the whole clip), after editor_thumbs. Stopped when
/// another clip is opened or the editor closes.
#[tauri::command]
async fn editor_thumbs_dense(app: AppHandle) -> Result<Vec<(f64, String)>, String> {
    let st = app.state::<AppState>();
    let info = st.editor.lock().await.clone().ok_or_else(|| i18n::t("No clip is open in the editor"))?;
    let tools = tools_for(&app).await?;
    let root = st.obs.data_dir.join("editor-strips");
    let key = thumbs::key(std::path::Path::new(&info.path)).ok_or("the clip is gone")?;
    if let Some(all) = editor::kept_strip(&root, &key) {
        return Ok(all);
    }
    let th = editor_job(&st, async move {
        // Its own work folder; it gets the clip's name when all pictures are there.
        let work = root.join(format!("{key}.{}", std::path::Path::new(&info.cache).file_name().and_then(|n| n.to_str()).unwrap_or("0")));
        let _ = std::fs::remove_dir_all(&work);
        if std::fs::create_dir_all(&work).is_err() { return vec![]; }
        let made = editor::dense_thumbs(&tools, std::path::Path::new(&info.path), &work, info.start, info.duration, info.hdr).await;
        if made.is_empty() { let _ = std::fs::remove_dir_all(&work); return made; }
        editor::keep_strip(&root, &key, &work, &made).unwrap_or(made)
    })
    .await
    .ok_or("stopped")?;
    if th.is_empty() { clog!("editor: no filmstrip images"); }
    Ok(th)
}

/// The sound wave of a long clip (a short one's comes from the sound the page has anyway):
/// the loudest sample per 1/200 s as 16-bit numbers.
#[tauri::command]
async fn editor_peaks(app: AppHandle, path: String, index: usize) -> Result<tauri::ipc::Response, String> {
    let st = app.state::<AppState>();
    let file = st.editor.lock().await.as_ref().filter(|i| i.path == path)
        .and_then(|i| i.sources.iter().find(|t| t.index == index)).map(|t| t.file.clone()).ok_or("No such track")?;
    let tools = tools_for(&app).await?;
    let peaks = editor_job(&st, async move { editor::peaks(&tools, std::path::Path::new(&file)).await }).await.ok_or("stopped")?.map_err(|e| format!("{e:#}"))?;
    Ok(tauri::ipc::Response::new(peaks))
}

/// One extracted audio track as raw bytes (decoded by WebAudio in the editor).
#[tauri::command]
async fn editor_track(state: tauri::State<'_, AppState>, path: String, index: usize) -> Result<tauri::ipc::Response, String> {
    let file = {
        let ed = state.editor.lock().await;
        let info = ed.as_ref().ok_or_else(|| i18n::t("No clip is open in the editor"))?;
        // Another clip was opened meanwhile: its track must not end up in this one.
        if info.path != path {
            return Err(i18n::t("The editor has a different clip open"));
        }
        info.sources.iter().find(|t| t.index == index).ok_or("No such track")?.file.clone()
    };
    let bytes = tokio::fs::read(&file).await.map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Clips in the given order → one video, saved next to the first one.
#[tauri::command]
async fn combine_clips(app: AppHandle, paths: Vec<String>) -> Result<String, String> {
    let st = app.state::<AppState>();
    let ps = paths.iter().map(|p| clips::checked_in(&st.clip_dirs(), p)).collect::<Result<Vec<_>, _>>()?;
    if ps.len() < 2 {
        return Err(i18n::t("Pick at least two clips"));
    }
    let tools = tools_for(&app).await?;
    let dir = ps[0].parent().map(|p| p.to_path_buf()).unwrap_or(st.clips_dir());
    clog!("combine {} clips", ps.len());
    let h = app.clone();
    let out = editor::combine(&tools, &dir, &ps, move |p| { let _ = h.emit("combine-progress", p); })
        .await
        .map_err(|e| { clog!("ERROR combine: {e:#}"); format!("{e:#}") })?;
    let rec = clips::Recorded::new(&st.obs.data_dir);
    // Footage starts with the oldest clip.
    if let Some(t) = ps.iter().map(|p| rec.of(p)).min() { rec.set(&out, t); }
    clog!("combined: {}", out.display());
    notify::saved(&app, "combined", out.clone(), String::new());
    let _ = app.emit("clip-saved", out.to_string_lossy());
    after_new_file_keeping(&app, &ps).await;
    Ok(out.to_string_lossy().into_owned())
}

/// Runs editor ffmpeg work as its own task that editor_close can stop
/// (dropping it kills ffmpeg). None when it was stopped.
async fn editor_job<T: Send + 'static>(st: &AppState, f: impl std::future::Future<Output = T> + Send + 'static) -> Option<T> {
    let h = tokio::spawn(f);
    {
        let mut w = st.editor_work.lock().unwrap();
        w.retain(|a| !a.is_finished());
        w.push(h.abort_handle());
    }
    h.await.ok()
}

#[tauri::command]
async fn editor_close(state: tauri::State<'_, AppState>) -> Result<(), String> {
    // An open still running is dropped (seq), and its ffmpeg and the scrub
    // images' stop, so the clip can be deleted right away.
    state.editor_seq.fetch_add(1, Ordering::SeqCst);
    for a in state.editor_work.lock().unwrap().drain(..) { a.abort(); }
    *state.editor.lock().await = None;
    let _ = std::fs::remove_dir_all(state.obs.data_dir.join("editor-cache"));
    Ok(())
}

// Runs off the main thread: file work (a folder lock held during a big move,
// many clips on a slow drive) must not freeze the window.
#[tauri::command(async)]
fn list_clips(state: tauri::State<'_, AppState>) -> Vec<clips::ClipInfo> {
    let favs = clips::Favorites::new(&state.obs.data_dir).load();
    let cams = camera::Cams::new(&state.obs.data_dir).all();
    let videos = project::used_files(&state.obs.data_dir);
    let mut v = clips::list_all(&state.clip_dirs());
    for c in &mut v {
        c.favorite = clips::Favorites::has(&favs, &c.path);
        let key = clips::fav_key(&c.path);
        c.camera = cams.contains_key(&key);
        c.video = videos.get(&key).cloned().unwrap_or_default();
    }
    clips::Recorded::new(&state.obs.data_dir).apply(&mut v);
    v
}

/// Clipper's data folder: `%APPDATA%\Clipper` (owner, 2026-12-19). Before
/// 0.8.2 it was named after the app id (`%APPDATA%\nl.jeremyklootwijk.clipper`):
/// that folder is renamed on the first start (same drive, so instant; OBS's
/// config is rewritten every start, so no stored path breaks). If the rename
/// fails (a file in it is open), the old folder stays in use and the next start
/// tries again. Returns the folder and a line for the log.
fn data_folder(app_id_dir: &std::path::Path) -> (PathBuf, Option<String>) {
    // settings.json isn't written until something is saved; the log is written at every start.
    renamed_to_clipper(app_id_dir, &["settings.json", "logs/clipper.log"], "data folder")
}

/// The window's WebView2 data (`EBWebView`: page storage, cache): `%LOCALAPPDATA%\Clipper`
/// since 0.8.3. Tauri puts it in a folder named after the app id by default, so after
/// 0.8.2 testers still saw `nl.jeremyklootwijk.clipper` (owner, 2026-12-19). Renamed
/// like the data folder; both windows get it explicitly (`data_directory`).
fn webview_folder(app_id_dir: &std::path::Path) -> (PathBuf, Option<String>) {
    renamed_to_clipper(app_id_dir, &["EBWebView"], "webview folder")
}

/// Renames a folder named after the app id to "Clipper" next to it, once. `markers` are
/// files or folders only ours has: an existing "Clipper" folder with none of them belongs
/// to another program, and then the app-id folder is used (also on a fresh install).
fn renamed_to_clipper(app_id_dir: &std::path::Path, markers: &[&str], what: &str) -> (PathBuf, Option<String>) {
    let new = app_id_dir.with_file_name("Clipper");
    let foreign = new.exists() && !markers.iter().any(|m| new.join(m).exists());
    if foreign {
        // Someone else's "Clipper" folder: don't mix in, use (or make) the app-id one.
        return (app_id_dir.to_path_buf(), None);
    }
    if !app_id_dir.exists() || new.exists() {
        // Nothing to move, or ours already (the old one came back from an older Clipper).
        return (new, None);
    }
    match std::fs::rename(app_id_dir, &new) {
        Ok(()) => (new.clone(), Some(format!("{what} renamed: {} → {}", app_id_dir.display(), new.display()))),
        Err(e) => (app_id_dir.to_path_buf(), Some(format!("ERROR {what} not renamed yet ({e}); using {}", app_id_dir.display()))),
    }
}

/// Still picture and length for a library card (made once, cached). Errors
/// when ffmpeg isn't installed yet: the card then falls back to a video.
#[tauri::command]
async fn clip_thumb(state: tauri::State<'_, AppState>, path: String) -> Result<(String, f64), String> {
    let p = clips::checked_in(&state.page_dirs(), &path)?;
    let tools = tools::installed(&state.obs.data_dir).ok_or("ffmpeg isn't installed yet")?;
    thumbs::thumb(&tools, &state.obs.data_dir.join("thumbs"), &p).await.map_err(|e| format!("{e:#}"))
}

/// Follow OBS events: buffer on/off, and adopt saved replays into the clips folder.
async fn watch_events(app: AppHandle) {
    use recorder::{Event, Output};
    let mut events = recorder::events(&app.state::<AppState>().obs);
    while let Some(ev) = events.next().await {
        match ev {
            Event::Buffer { active, state } => {
                hotkey::set_armed(active);
                clog!("buffer {}", state.name());
                modes::STOPPING.store(state == Output::Stopping, Ordering::SeqCst);
                // Skipped right after "Clipper on/off" or "Game detected": they said it already.
                if state == Output::Started {
                    notify::session_start();
                }
                if state == Output::Started && !notify::covered_by_lead() && !buffer_quiet() {
                    let st = app.state::<AppState>();
                    let key = st.user.lock().await.hotkey.clone();
                    let game = st.status.lock().await.game.clone();
                    let title = match game {
                        Some(g) if !st.screen.load(Ordering::SeqCst) => format!("Clipping {g}"),
                        _ => i18n::k("Clipping desktop").into(),
                    };
                    notify::info(&app, title, key.saves_hint());
                }
                if state == Output::Stopped && !notify::covered_by_lead() && !buffer_quiet() {
                    let st = app.state::<AppState>();
                    let (on, mode) = { let u = st.user.lock().await; (u.clipping_on(), u.mode()) };
                    let detail = if on && mode == settings::ClipMode::Games { i18n::t("Waiting for the next game") } else { String::new() };
                    notify::info(&app, i18n::k("Clipping stopped"), detail);
                }
                set_status(&app, |s| {
                    if active != s.buffer {
                        s.buffer_since = active.then(now_ms);
                    }
                    s.buffer = active;
                })
                .await;
                if state == Output::Stopped {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move { restart_if_pending(&app).await });
                }
            }
            Event::BufferSaved(src) => {
                let st = app.state::<AppState>();
                {
                    let wait = lead_wait(st.obs.settings.lock().unwrap().buffer_secs);
                    let mut lead = st.rec_lead.lock().unwrap();
                    if matches!(*lead, RecLead::Waiting(t) if t.elapsed() < wait) {
                        clog!("buffer saved as the start of the recording: {}", src.display());
                        *lead = RecLead::Ready(src);
                        continue;
                    }
                }
                clog!("OBS wrote {}", src.display());
                #[cfg(windows)]
                {
                    let (h, asked) = (app.clone(), CLIP_LEN.lock().unwrap().map(|(t, _)| t.elapsed().as_secs_f64()));
                    tauri::async_runtime::spawn(async move {
                        let up = recorder::keeping_up(&h.state::<AppState>().obs).await.unwrap_or_default();
                        clog!("{}recorder: {} s after the key, {up}", if asked.is_some_and(|s| s > 5.0) { "WARN " } else { "" }, asked.map_or("?".into(), |s| format!("{s:.1}")));
                    });
                }
                store_clip(&app, src.to_string_lossy().into_owned()).await;
            }
            Event::Record { active, state, path } => {
                clog!("recording {}", state.name());
                app.state::<AppState>().rec_busy.store(matches!(state, Output::Starting | Output::Stopping), Ordering::SeqCst);
                set_status(&app, |s| {
                    if active != s.recording {
                        s.recording_since = active.then(now_ms);
                    }
                    s.recording = active;
                })
                .await;
                if state == Output::Started {
                    let st = app.state::<AppState>();
                    let game = st.status.lock().await.game.clone();
                    // All recordings go to "Recordings", named after what was recorded.
                    let name = match game {
                        Some(g) if !st.screen.load(Ordering::SeqCst) => g,
                        _ => clips::DESKTOP.into(),
                    };
                    *st.rec_folder.lock().unwrap() = Some(name);
                    let key = st.user.lock().await.record_hotkey.clone();
                    let detail = if cfg!(not(windows)) || key.is_none() { i18n::t("Stop it in Clipper or the tray") } else { i18n::tf("{key} stops it", &[("key", &key.label())]) };
                    notify::info(&app, i18n::k("Recording"), detail);
                }
                if state == Output::Stopped {
                    let st = app.state::<AppState>();
                    if path.is_none() {
                        release_rec_lead(&app).await;
                    }
                    if let Some(src) = path {
                        let name = st.rec_folder.lock().unwrap().take().unwrap_or_else(|| clips::DESKTOP.into());
                        let lead = match std::mem::replace(&mut *st.rec_lead.lock().unwrap(), RecLead::None) {
                            RecLead::Ready(p) => Some(p),
                            _ => None,
                        };
                        let (app, dir, storing) = (app.clone(), st.clips_dir(), Storing::new());
                        tauri::async_runtime::spawn(async move {
                            let src = match lead {
                                Some(lead) => join_lead(&app, lead, src, &dir, &name).await,
                                None => src,
                            };
                            let what = name.clone();
                            let adopted = tauri::async_runtime::spawn_blocking(move || clips::adopt_into(&src, &dir, clips::RECORDINGS, &clips::recording_name(&name))).await;
                            drop(storing);
                            match adopted.map_err(anyhow::Error::from).and_then(|r| r) {
                                Ok(p) => {
                                    clog!("recording saved: {}", saved_line(&p));
                                    notify::saved(&app, "recording", p.clone(), what);
                                    let _ = app.emit("clip-saved", p.to_string_lossy());
                                    captured(&app, &p, "recording");
                                    after_new_file(&app).await;
                                }
                                Err(e) => report_error_t(&app, "Could not store recording: {error}", &[("error", &format!("{e:#}"))]),
                            }
                        });
                    }
                    // Leaving screen mode waits for OBS to go idle (seconds):
                    // never on the event loop.
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if !app.state::<AppState>().status.lock().await.buffer {
                            let _ = modes::leave_screen(&app).await;
                        }
                        restart_if_pending(&app).await;
                    });
                }
            }
            Event::Levels(list) => {
                record_levels(&list);
                // ~20/s from OBS: forward at most 10/s, only while someone looks.
                static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
                if !app.state::<AppState>().meters.load(Ordering::SeqCst) {
                    continue;
                }
                {
                    let mut l = LAST.lock().unwrap();
                    if l.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(100)) {
                        continue;
                    }
                    *l = Some(std::time::Instant::now());
                }
                let mut levels = serde_json::Map::new();
                for (name, db) in &list {
                    levels.insert(name.clone(), json!((db * 10.0).round() / 10.0));
                }
                {
                    // Loudest level per input over ~3 s after opening, then one log line.
                    static SEEN: std::sync::Mutex<(Option<std::time::Instant>, Vec<(String, f64)>)> = std::sync::Mutex::new((None, Vec::new()));
                    if !METERS_LOGGED.load(Ordering::SeqCst) {
                        let mut s = SEEN.lock().unwrap();
                        let start = *s.0.get_or_insert_with(std::time::Instant::now);
                        for (k, v) in &levels {
                            let v = v.as_f64().unwrap_or(-100.0);
                            match s.1.iter_mut().find(|(n, _)| n == k) {
                                Some(e) => e.1 = e.1.max(v),
                                None => s.1.push((k.clone(), v)),
                            }
                        }
                        if start.elapsed() > std::time::Duration::from_secs(3) {
                            let list: Vec<String> = s.1.iter().map(|(n, v)| format!("{n} {v:.0} dB")).collect();
                            clog!("level meters: OBS reports {}", if list.is_empty() { "no inputs".into() } else { list.join(", ") });
                            METERS_LOGGED.store(true, Ordering::SeqCst);
                            *s = (None, Vec::new());
                        }
                    }
                }
                let _ = app.emit("meters", levels);
            }
            Event::Disconnected => {
                clog!("OBS websocket disconnected");
                hotkey::set_armed(false);
                modes::STOPPING.store(false, Ordering::SeqCst);
                {
                    let st = app.state::<AppState>();
                    st.rec_busy.store(false, Ordering::SeqCst);
                    // In Games mode only a screen buffer (started by hand) is resumed:
                    // a game buffer comes back with the game, and resuming it after the
                    // game closed would clip the desktop.
                    let games_mode = st.user.lock().await.mode() == settings::ClipMode::Games;
                    if st.status.lock().await.buffer && !st.user_stopped.load(Ordering::SeqCst)
                        && (!games_mode || st.screen.load(Ordering::SeqCst))
                    {
                        st.resume_buffer.store(true, Ordering::SeqCst);
                    }
                }
                // A buffer saved for a recording that won't come: a clip after all.
                release_rec_lead(&app).await;
                app.state::<AppState>().screen.store(false, Ordering::SeqCst);
                set_status(&app, |s| {
                    s.buffer = false;
                    s.recording = false;
                    s.screen = false;
                    s.buffer_since = None;
                    s.recording_since = None;
                })
                .await
            }
        }
    }
}

/// After a websocket reconnect to the same OBS: the buffer and recording may
/// still run (DISCONNECTED marked them off), and the scene may be the screen.
async fn resync_outputs(app: &AppHandle) {
    let st = app.state::<AppState>();
    let buffer = recorder::buffer_active(&st.obs).await.unwrap_or(false);
    let recording = recorder::record_active(&st.obs).await.unwrap_or(false);
    let screen = recorder::showing_screen(&st.obs).await.unwrap_or(false);
    st.screen.store(screen, Ordering::SeqCst);
    st.obs_session.fetch_add(1, Ordering::SeqCst); // point the capture at the game again
    hotkey::set_armed(buffer);
    if buffer {
        st.resume_buffer.store(false, Ordering::SeqCst);
    }
    clog!("after reconnect: buffer {buffer}, recording {recording}, screen {screen}");
    set_status(app, |s| {
        if buffer && !s.buffer { s.buffer_since = Some(now_ms()); }
        if recording && !s.recording { s.recording_since = Some(now_ms()); }
        s.buffer = buffer;
        s.recording = recording;
        s.screen = screen;
    }).await;
}

/// Apply a setting that needed an OBS restart, now that nothing records.
async fn restart_if_pending(app: &AppHandle) {
    let st = app.state::<AppState>();
    // set_buffer stops the buffer only to start it again: not a moment to restart.
    if st.buffer_changing.load(Ordering::SeqCst) {
        return;
    }
    let s = st.status.lock().await.clone();
    if !s.buffer && !s.recording && !st.rec_busy.load(Ordering::SeqCst) && st.restart_pending.swap(false, Ordering::SeqCst) {
        clog!("restarting OBS for changed settings");
        st.obs.restart();
    }
}

/// Moving a clip in can be a multi-GB copy (other drive): not on the event loop.
/// Buffer + recording as one file (stream copy: same encoder and tracks).
/// When that fails, the recording stays as it is and the buffer becomes a clip.
async fn join_lead(app: &AppHandle, lead: PathBuf, rec: PathBuf, dir: &std::path::Path, name: &str) -> PathBuf {
    let out = rec.with_file_name(format!("{}-full.mp4", rec.file_stem().unwrap_or_default().to_string_lossy()));
    // Written as .part first: a quit during the join leaves no broken file for
    // recover_leftovers to adopt (it skips .part).
    let part = rec.with_file_name(format!("{}-full.part.mp4", rec.file_stem().unwrap_or_default().to_string_lossy()));
    let joined = match tools_for(app).await {
        Ok(tools) => editor::join_copy(&tools, &[lead.clone(), rec.clone()], &part).await.map_err(|e| format!("{e:#}"))
            .and_then(|()| std::fs::rename(&part, &out).map_err(|e| e.to_string())),
        Err(e) => Err(e),
    };
    match joined {
        Ok(()) => {
            clog!("recording starts with the buffer ({})", lead.display());
            let _ = std::fs::remove_file(&lead);
            let _ = std::fs::remove_file(&rec);
            out
        }
        Err(e) => {
            clog!("ERROR joining buffer and recording: {e}");
            let _ = std::fs::remove_file(&part);
            let _ = std::fs::remove_file(&out);
            // `name` is the game or "Desktop": the clip's own folder.
            if let Ok(p) = adopt_blocking(&lead.to_string_lossy(), dir.to_path_buf(), Some(name.to_string())).await {
                let _ = app.emit("clip-saved", p.to_string_lossy());
            }
            rec
        }
    }
}

/// A new clip, recording or screenshot from a key press (not an edit or a copy):
/// the bottom bar shows it for a few seconds with a Copy button.
fn captured(app: &AppHandle, path: &std::path::Path, kind: &str) {
    let _ = app.emit("captured", json!({ "path": path.to_string_lossy(), "kind": kind }));
}

/// The last `secs` of a replay (a clip key shorter than the buffer). Keeps the
/// whole replay when ffmpeg isn't there or the cut fails: never loses the clip.
async fn cut_clip(app: &AppHandle, src: String, secs: u32) -> String {
    let st = app.state::<AppState>();
    let Some(tools) = tools::installed(&st.obs.data_dir) else {
        clog!("clip kept whole: ffmpeg isn't installed yet");
        return src;
    };
    let from = PathBuf::from(&src);
    let out = from.with_file_name(format!("{}-cut.mp4", from.file_stem().unwrap_or_default().to_string_lossy()));
    match editor::tail_copy(&tools, &from, secs, &out).await {
        Ok(()) => {
            clog!("clip cut to the last {secs} s");
            let _ = std::fs::remove_file(&from);
            out.to_string_lossy().into_owned()
        }
        Err(e) => {
            clog!("ERROR cutting the clip to {secs} s ({e:#}); kept whole");
            let _ = std::fs::remove_file(&out);
            src
        }
    }
}

/// File a replay OBS wrote as a clip. The desktop in view (also "Always the
/// screen" while a game runs): Desktop. Moving the file can take a while
/// (another drive): never holds up the event follower.
async fn store_clip(app: &AppHandle, src: String) {
    let storing = Storing::new();
    let st = app.state::<AppState>();
    let running = st.status.lock().await.game.clone(); // not held below (the settings lock)
    let game = match running {
        _ if st.screen.load(Ordering::SeqCst) => Some(clips::DESKTOP.to_string()),
        Some(g) => Some(g),
        // The game closed a moment ago: still its clip, as long as the buffer can
        // still hold its footage. Later: no game, same as when none was seen.
        None => {
            let within = std::time::Duration::from_secs(st.user.lock().await.buffer_len() as u64 + 5);
            let last = st.last_game.lock().unwrap().clone();
            match last {
                Some((g, closed)) if closed.is_none_or(|t| t.elapsed() <= within) => Some(g),
                _ => None,
            }
        }
    };
    let (app, dir) = (app.clone(), st.clips_dir());
    let folder = game.clone().unwrap_or_else(|| clips::DESKTOP.to_string());
    let want = take_clip_len();
    let held = st.obs.settings.lock().unwrap().buffer_secs;
    let end = camera::take_end(std::path::Path::new(&src));
    tauri::async_runtime::spawn(async move {
        let src = match want {
            Some(n) if n < held => cut_clip(&app, src, n).await,
            _ => src,
        };
        let stored = adopt_blocking(&src, dir, game).await;
        drop(storing);
        match stored {
            Ok(p) => {
                clog!("clip saved: {}", saved_line(&p));
                notify::saved(&app, "clip", p.clone(), folder);
                let _ = app.emit("clip-saved", p.to_string_lossy());
                captured(&app, &p, "clip");
                if let Some(end) = end {
                    let data = app.state::<AppState>().obs.data_dir.clone();
                    match camera::attach(&data, &p, end).await {
                        Ok(true) => { let _ = app.emit("clip-camera", p.to_string_lossy()); }
                        Ok(false) => {}
                        Err(e) => clog!("ERROR the camera of this clip: {e:#}"),
                    }
                }
                after_new_file(&app).await;
            }
            Err(e) => report_error_t(&app, "Could not store clip: {error}", &[("error", &format!("{e:#}"))]),
        }
    });
}

/// The recording the saved buffer was meant for didn't start or ended without
/// a file (StartRecord failed, OBS went away): the buffer becomes a normal clip
/// instead of waiting to be put in front of a later, unrelated recording.
pub async fn release_rec_lead(app: &AppHandle) {
    let lead = std::mem::replace(&mut *app.state::<AppState>().rec_lead.lock().unwrap(), RecLead::None);
    if let RecLead::Ready(p) = lead {
        clog!("recording didn't come: the buffer is a clip after all");
        store_clip(app, p.to_string_lossy().into_owned()).await;
    }
}

async fn adopt_blocking(src: &str, clips_dir: PathBuf, game: Option<String>) -> anyhow::Result<PathBuf> {
    let src = PathBuf::from(src);
    tauri::async_runtime::spawn_blocking(move || clips::adopt(&src, &clips_dir, game.as_deref())).await?
}

fn dir_from_env(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Linux: `$XDG_RUNTIME_DIR/clipper/state.json`, for a bar or a Stream Deck key that
/// shows whether a buffer or recording runs. Gone when Clipper is (`pid` for a crash).
#[cfg(not(windows))]
fn state_file(s: Option<&Status>) {
    if std::env::var_os("CLIPPER_DATA_DIR").is_some() {
        return; // a test run next to the real Clipper
    }
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("clipper")) else { return };
    let file = dir.join("state.json");
    let Some(s) = s else {
        let _ = std::fs::remove_file(file);
        return;
    };
    let v = json!({
        "pid": std::process::id(), "ready": s.obs == "ready", "clipping_enabled": s.clipping_enabled,
        "game": s.game, "buffer": s.buffer, "buffer_since": s.buffer_since,
        "recording": s.recording, "recording_since": s.recording_since, "screen": s.screen,
    });
    let part = dir.join("state.json.part");
    let _ = std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&part, v.to_string()))
        .and_then(|_| std::fs::rename(&part, &file));
}

/// Linux: `clipper --save`, `--record`, `--screenshot` and `--toggle` (clipping on/off) act on the running
/// Clipper, for a key bound in the desktop's own settings.
fn remote_action(app: &AppHandle, args: &[String]) -> bool {
    let Some(what) = args.iter().find(|a| matches!(a.as_str(), "--save" | "--record" | "--screenshot" | "--toggle")).cloned() else { return false };
    if editor_mode::on() { return true } // like on Windows, where the keys are off then
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match what.as_str() {
            // These report their own errors.
            "--save" => { let _ = save_clip_inner(&app, None).await; }
            "--screenshot" => { let _ = take_screenshot(&app).await; }
            "--toggle" => {
                let on = !app.state::<AppState>().user.lock().await.clipping_enabled;
                if let Err(e) = modes::set_clipping_enabled(&app, on).await {
                    report_error_t(&app, "Clipping: {error}", &[("error", &e)]);
                }
                let _ = app.emit("settings-changed", ());
            }
            _ => if let Err(e) = modes::toggle_recording(&app).await {
                report_error_t(&app, "Recording: {error}", &[("error", &modes::shown(&e))]);
            }
        }
    });
    true
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // After an in-app update: let the old version (and its OBS) exit first.
    #[cfg(not(windows))]
    if std::env::args().any(|a| a == "--version") {
        println!("clipper {}", env!("CARGO_PKG_VERSION")); // the updater reads this
        return;
    }
    if std::env::args().any(|a| a == "--allow-firewall") {
        firewall::make_rule();
        return;
    }
    updater::wait_for_previous();
    if let installer::Action::Exit = installer::handle_start() {
        return;
    }
    // Also when a key (`clipper --save`) starts a Clipper that wasn't running.
    let start_hidden = std::env::args().any(|a| matches!(a.as_str(), "--hidden" | "--save" | "--record" | "--screenshot" | "--toggle"));
    let just_installed = std::env::args().any(|a| a == "--installed");
    // The editor's video is muted (its tracks play through Web Audio). PipeWire remembers
    // "muted" per app name and gave it to the next stream too: clips without sound.
    #[cfg(not(windows))]
    {
        let old = std::env::var("PULSE_PROP").map(|p| p + " ").unwrap_or_default();
        std::env::set_var("PULSE_PROP", old + "state.restore-props=false");
    }

    let app = tauri::Builder::default()
        // A second start (desktop icon while it runs in the tray) opens the
        // running Clipper instead of starting another OBS.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--replace") {
                installer::replace_with_installed(app);
            } else if cfg!(not(windows)) && remote_action(app, &args) {
                // a key bound in the desktop's own settings
            } else {
                show_main(app)
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_status, start_buffer, stop_buffer, save_clip, restart_recorder, list_clips, clip_thumb, get_settings, set_hotkey,
            camera_test::test_camera, camera_test::list_cameras, set_camera, clip_camera, clip_camera_place, clip_camera_drop, set_camera_place, camera_state, set_buffer, set_option, open_log_folder, open_licences, set_audio,
            list_audio_devices, list_games, set_game_enabled, list_running_apps, add_custom_game, toggle_recording, list_monitors,
            set_screen_monitor, set_quality,
            remove_custom_game, set_meters,
            delete_clip, hold_delete, reveal_clip, open_clips_folder, game_icons,
            check_update, install_update, set_theme, set_accent, set_clip_len, set_game_override,
            pick_report_files, paste_report_files, paste_report_picture, editor_open, editor_export, editor_close, editor_track, editor_peaks, editor_thumbs, editor_thumbs_dense, editor_frame, ui_log, set_frame_color,
            screenshot, rename_clip, set_favorite, set_storage_limit, combine_clips, finish_setup,
            send_report, share_clip, pick_folder, set_clips_dir, whats_new, changelog_all,
            set_clipping_enabled, set_clip_mode, set_hdr, toast_action, set_toast_kind, page_ready, set_ui_scale, set_share_mb, shared_sizes, set_language, prepare_share, start_clip_drag, clip_drag_let_go, set_simple_settings, setting_defaults,
            editor_mode::set_editor_mode, editor_mode::editor_firewall, editor_mode::inbox_state, editor_mode::inbox_friend, editor_mode::inbox_seen,
            editor_mode::inbox_open, editor_mode::outbox_state, project::project_list, project::project_load, project::project_save, project::project_delete, project::project_copy, project::project_rename, project::project_pack, project::project_unpack, project::project_fonts,
            project::project_versions, project::project_version, project::project_import, project::project_cam, project::project_cam_done, project::project_cam_left, project::project_probe, project::project_strip,
            project::project_wave, project::project_loud, project::project_track, project::project_text, project::project_export, project::project_frame, project::project_export_stop, project::project_reveal,
            editor_mode::editor_pair, editor_mode::editor_name, editor_mode::editor_unpair,
            editor_mode::send_to_editor, editor_mode::outbox_cancel, editor_mode::outbox_retry,
            editor_mode::videos_state, editor_mode::video_send, editor_mode::video_cancel, editor_mode::video_upload, editor_mode::video_uploaded
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let (data_dir, moved) = match dir_from_env("CLIPPER_DATA_DIR") {
                Some(d) => (d, None),
                None => data_folder(&app.path().app_data_dir()?),
            };
            std::fs::create_dir_all(&data_dir)?;
            // First, so whatever goes wrong below (an unreadable settings.json) is logged.
            log::init(log::prepare(&data_dir));
            #[cfg(not(windows))]
            session_end::watch(handle.clone());
            if let Some(m) = moved {
                clog!("{m}");
            }
            // The main window is made here, not by Tauri from the config ("create": false), so its
            // WebView2 data goes into %LOCALAPPDATA%\Clipper instead of a folder named after the app id.
            let webview_dir = if cfg!(windows) {
                let (d, m) = webview_folder(&app.path().app_local_data_dir()?);
                if let Some(m) = m {
                    clog!("{m}");
                }
                Some(d)
            } else {
                None
            };
            let settings_file = data_dir.join("settings.json");
            let user = UserSettings::load(&settings_file);
            i18n::set(&user.language);
            let main_cfg = app.config().app.windows.iter().find(|w| w.label == "main").cloned().ok_or("no main window in the config")?;
            // The page's Dutch texts and language, there before its own scripts run.
            let mut main = tauri::WebviewWindowBuilder::from_config(app.handle(), &main_cfg)?.initialization_script(i18n::init_script(&user.language));
            #[cfg(not(windows))]
            match media::start(app.handle()) {
                Ok(base) => main = main.initialization_script(format!("window.CLIPPER_MEDIA = {}; window.CLIPPER_NO_TITLEBAR = {};", json!(base), user.hide_titlebar)),
                Err(e) => clog!("ERROR no video server: {e}"),
            }
            if let Some(d) = &webview_dir {
                main = main.data_directory(d.clone());
            }
            let _main = main.build()?;
            #[cfg(windows)]
            allow_camera(&_main);
            #[cfg(windows)]
            revive_page(&_main);
            #[cfg(not(windows))]
            {
                webkit::follow_screen_rate(&_main);
                webkit::allow_camera(&_main);
                let h = app.handle().clone();
                webkit::follow_text_scale(move || {
                    fit_zoom(&h);
                    notify::fit_zoom(&h);
                });
            }
            installer::refresh_shortcuts(&data_dir);
            *UI_SCALE.lock().unwrap() = user.ui_scale;
            let default_clips_dir = match dir_from_env("CLIPPER_CLIPS_DIR") {
                Some(d) => d,
                // Linux without xdg-user-dirs doesn't name a videos folder.
                None => app.path().video_dir().or_else(|_| app.path().home_dir().map(|h| h.join("Videos")))?.join("Clipper"),
            };
            // A chosen folder on a drive that is gone (USB disk unplugged): use
            // the default for now, but keep the choice for the next start.
            let mut clips_dir = default_clips_dir.clone();
            if !user.clips_dir.is_empty() {
                let chosen = PathBuf::from(&user.clips_dir);
                if std::fs::create_dir_all(&chosen).is_ok() {
                    clips_dir = chosen;
                }
            }
            std::fs::create_dir_all(&clips_dir)?;
            // The page may only load files from the clips folder (clips, screenshots)
            // and Clipper's own data folder (editor scrub images, test clip):
            // tauri.conf.json leaves the asset scope empty.
            let scope = app.asset_protocol_scope();
            scope.allow_directory(&clips_dir, true)?;
            scope.allow_directory(&data_dir, true)?;
            // Videos\Clipper is always ours. A chosen folder is marked when it
            // is chosen; one chosen in 0.4.2/0.4.3 (before markers) only when it
            // holds nothing but clips. A folder with other files is never sorted,
            // cleaned by the storage limit or emptied by a move.
            if std::fs::create_dir_all(&default_clips_dir).is_ok() {
                let _ = clips::mark(&default_clips_dir);
            }
            if !clips::is_ours(&clips_dir) {
                if clips::looks_like_clips(&clips_dir) {
                    let _ = clips::mark(&clips_dir);
                    clog!("clips folder {} marked as Clipper's", clips_dir.display());
                } else {
                    clog!("clips folder {} holds other files: storage limit and moving clips are off there", clips_dir.display());
                }
            }
            if clips::is_ours(&clips_dir) {
                clips::sort_into_folders(&clips_dir);
            }
            // Earlier folders: keep the ones that still exist and hold clips, or a
            // file in .incoming that recover_leftovers still has to pick up.
            // A missing one (USB drive unplugged) stays listed for when it is back.
            let mut user = user;
            let before = user.old_clips_dirs.len();
            user.old_clips_dirs.retain(|d| {
                let p = std::path::Path::new(d);
                let pending = std::fs::read_dir(p.join(clips::INCOMING)).is_ok_and(|mut r| r.next().is_some());
                !p.exists() || (clips::is_ours(p) && (pending || !clips::list(p).is_empty()))
            });
            if user.old_clips_dirs.len() != before {
                let _ = user.save(&settings_file);
            }
            for d in &user.old_clips_dirs {
                let _ = scope.allow_directory(d, true);
            }
            let _ = scope.allow_directory(&default_clips_dir, true);
            updater::cleanup();
            let _ = std::fs::remove_dir_all(data_dir.join("editor-cache"));
            clean_share_dir(&data_dir);
            report::forget_todoist(&data_dir);
            clog!("data {} | clips {} ({:.0} GB free)", data_dir.display(), clips_dir.display(), inbox::free_space(&clips_dir).unwrap_or(0) as f64 / 1e9);
            let screens = app.available_monitors().unwrap_or_default();
            clog!("screens: {}", screens.iter().map(|m| format!("{}x{} at {:.0}%", m.size().width, m.size().height, m.scale_factor() * 100.0)).collect::<Vec<_>>().join(", "));
            std::thread::spawn(|| {
                use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
                let s = System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing()).with_memory(MemoryRefreshKind::nothing().with_ram()));
                clog!("PC: {}, {}, {:.0} GB memory", System::long_os_version().unwrap_or_default(), s.cpus().first().map(|c| c.brand().trim()).unwrap_or("?"), s.total_memory() as f64 / 1e9);
            });
            if !user.clips_dir.is_empty() && clips_dir == default_clips_dir {
                clog!("ERROR chosen clips folder {} is not available; using {}", user.clips_dir, clips_dir.display());
            }
            let _ = autostart::apply(user.autostart, user.autostart_tray); // logged; retried next start
            CLOSE_TO_TRAY.store(user.close_to_tray, Ordering::SeqCst);
            let user_clipping = user.clipping_on();
            project::clean(&data_dir);
            let sharing = editor_mode::setup(&handle, &data_dir, &clips_dir, &user)?;
            if sharing.keep_videos_dir(&mut user) { let _ = user.save(&settings_file); }
            editor_mode::apply_keys(&user); // a bad key is dropped, not a reason to fail the start
            hotkey::start(handle.clone());
            #[cfg(windows)]
            session_end::watch();
            #[allow(unused_mut)]
            let mut settings = Settings {
                buffer_secs: user.buffer_len(),
                audio: user.audio.clone(),
                quality: user.quality.clone(),
                ..Settings::default()
            };
            // Canvas = primary monitor (games run there); even sizes for the encoder.
            #[cfg(windows)]
            if let Ok(Some(m)) = app.primary_monitor() {
                settings.width = m.size().width & !1;
                settings.height = m.size().height & !1;
            }
            let obs = ObsManager::new(data_dir, settings)?;
            // HDR only on a card known to record AV1: an encoder OBS doesn't have must never reach its profile.
            if user.hdr {
                let ok = hdr_support(&obs) == "yes";
                {
                    let mut s = obs.settings.lock().unwrap();
                    s.hdr_wanted = true;
                    s.hdr = ok;
                }
                if !ok { clog!("HDR clips wanted, but AV1 isn't known to work here yet: recording normally"); }
            }
            obs.set_incoming(incoming_dir(&clips_dir));
            obs.set_paused(editor_mode::on());
            app.manage(AppState {
                sharing,
                obs: obs.clone(),
                clips_dir: std::sync::RwLock::new(clips_dir),
                moving: AtomicBool::new(false),
                other_clip_dirs: std::sync::RwLock::new(user.old_clips_dirs.iter().map(PathBuf::from).collect()),
                default_clips_dir,
                status: Mutex::new(Status { clipping_enabled: user_clipping, ..Default::default() }),
                obs_session: AtomicU64::new(0),
                user_stopped: AtomicBool::new(false),
                game_skipped: AtomicBool::new(false),
                user: Mutex::new(user),
                settings_file,
                editor: Mutex::new(None),
                meters: AtomicBool::new(false),
                pending_delete: Default::default(),
                screen: AtomicBool::new(false),
                last_game: std::sync::Mutex::new(None),
                rec_folder: std::sync::Mutex::new(None),
                rec_lead: std::sync::Mutex::new(RecLead::None),
                restart_pending: AtomicBool::new(false),
                buffer_changing: AtomicBool::new(false),
                resume_buffer: AtomicBool::new(false),
                rec_busy: AtomicBool::new(false),
                editor_seq: AtomicU64::new(0),
                editor_work: Default::default(),
            });

            // Tray
            let item = |id: &str| MenuItem::with_id(app, id, "", true, None::<&str>);
            let (open, save, record, quit) = (item("open")?, item("save")?, item("record")?, item("quit")?);
            let clipping = tauri::menu::CheckMenuItem::with_id(app, "clipping", "", true, user_clipping, None::<&str>)?;
            let sep = tauri::menu::PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &clipping, &sep, &save, &record, &sep, &quit])?;
            let _ = TRAY_ITEMS.set([open, save, record, quit]);
            let _ = TRAY_CLIPPING.set(clipping);
            tray_texts(app.handle());
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Clipper")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "open" => show_main(app),
                    "save" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            // save_clip_inner already reports the error itself.
                            let _ = save_clip_inner(&app, None).await;
                        });
                    }
                    "record" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(e) = modes::toggle_recording(&app).await {
                                report_error_t(&app, "Recording: {error}", &[("error", &modes::shown(&e))]);
                            }
                        });
                    }
                    "clipping" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let on = !app.state::<AppState>().user.lock().await.clipping_enabled;
                            if let Err(e) = modes::set_clipping_enabled(&app, on).await {
                                report_error_t(&app, "Clipping: {error}", &[("error", &e)]);
                            }
                            let _ = app.emit("settings-changed", ());
                        });
                    }
                    "quit" => {
                        // Same as the close button: never cut a recording off.
                        let recording = app.state::<AppState>().status.try_lock().map(|s| s.recording).unwrap_or(true);
                        if recording {
                            notify::notice(app, i18n::k("Still recording"), i18n::t("Stop the recording first, then quit"));
                        } else if project::exporting() {
                            notify::notice(app, i18n::k("Still making your video"), i18n::t("Clipper can close when it is done"));
                        } else {
                            app.exit(0);
                        }
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left, button_state: MouseButtonState::Up, ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            tray_mode();

            // OBS supervisor + event follower
            // One task applies OBS states in the order they were reported
            // (a task per report could land an older state last).
            let (obs_tx, mut obs_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                while let Some(state) = obs_rx.recv().await {
                    set_status(&h, |s| s.obs = state).await;
                }
            });
            let h = handle.clone();
            tauri::async_runtime::spawn(obs.run(move |state| {
                // Download progress would spam the log every percent.
                if !state.starts_with("downloading") || state.ends_with(" 0%") || state.ends_with("100%") {
                    clog!("OBS: {state}");
                }
                if state.starts_with("error") {
                    notify::toast(&h, false, i18n::k("Recorder problem"), state.trim_start_matches("error:").trim().to_string());
                }
                if state == "reconnected" {
                    // Same OBS, new socket: read what it is doing, stay "ready".
                    let h2 = h.clone();
                    tauri::async_runtime::spawn(async move { resync_outputs(&h2).await });
                    let _ = obs_tx.send("ready".into());
                    return;
                }
                if state == "ready" {
                    let st = h.state::<AppState>();
                    st.obs_session.fetch_add(1, Ordering::SeqCst);
                    st.screen.store(false, Ordering::SeqCst);
                    // This OBS start already read the current settings.
                    st.restart_pending.store(false, Ordering::SeqCst);
                }
                let _ = obs_tx.send(state);
            }));
            tauri::async_runtime::spawn(watch_events(handle.clone()));
            tauri::async_runtime::spawn(recover_leftovers(handle.clone(), std::time::SystemTime::now()));
            {
                let dir = handle.state::<AppState>().obs.data_dir.join("thumbs");
                let _ = std::fs::remove_dir_all(dir.with_file_name(report::PASTED));   // pasted, but never sent
                tauri::async_runtime::spawn_blocking(move || thumbs::prune(&dir, 3000));
            }
            tauri::async_runtime::spawn(autobuffer::run(handle.clone()));
            modes::spawn_follow(handle.clone());
            tauri::async_runtime::spawn(soundapps::run(handle.clone()));
            tauri::async_runtime::spawn(mixer::run(handle.clone()));
            tauri::async_runtime::spawn(mixer::run_page(handle.clone()));
            #[cfg(not(windows))]
            tauri::async_runtime::spawn(levels::run(handle.clone()));
            #[cfg(not(windows))]
            tauri::async_runtime::spawn(matugen::watch(handle.clone()));
            {
                // A thread of its own that never ends: on Linux its ffmpeg stops when the thread that started it does.
                let h = handle.clone();
                std::thread::spawn(move || tauri::async_runtime::block_on(camera::run(h)));
            }
            {
                let st = handle.state::<AppState>();
                let (cams, mut keep, data) = (camera::Cams::new(&st.obs.data_dir), st.sharing.outbox.cameras(), st.obs.data_dir.clone());
                tauri::async_runtime::spawn_blocking(move || { keep.extend(project::own_files(&data)); cams.clean(&keep) });
            }
            #[cfg(not(windows))]
            tauri::async_runtime::spawn(modes::follow_devices(handle.clone()));
            tauri::async_runtime::spawn(mixer::watch_mic(handle.clone()));
            notify::setup(&handle, webview_dir.as_deref())?;
            if just_installed {
                clog!("installed to {}", std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    notify::info(&h, i18n::k("Clipper installed"), i18n::t("The downloaded file can go"));
                    let _ = h.emit("error", i18n::t("Clipper is installed: start it from the Start menu or desktop from now on. The downloaded file can be deleted."));
                });
            }

            // Look for an update shortly after start; tell the user, never auto-install.
            let h = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                // And again: Clipper often runs for days in the tray.
                let mut told = None;
                loop {
                    let test = h.state::<AppState>().user.lock().await.test_builds;
                    let found = updater::check(test).await;
                    let again = updater::next_check(found.is_ok());
                    match found {
                        Ok(Some(u)) => {
                            crate::log::clear("update check");
                            let game = h.state::<AppState>().status.lock().await.game.is_some();
                            // Also with pop-ups off: easy to miss otherwise.
                            if updater::tell(&mut told, &u.version, game) {
                                clog!("update available: {}", u.version);
                                notify::notice(&h, i18n::k("Update available"), i18n::tf("Clipper {version} is ready to install", &[("version", &u.version)]));
                                let _ = h.emit("update-available", u);
                            }
                        }
                        Ok(None) => { crate::log::clear("update check"); let _ = h.emit("update-checked", ()); }
                        Err(e) => crate::log::once("update check", &format!("update check failed: {e:#}")),
                    }
                    tokio::time::sleep(again).await;
                }
            });

            if !start_hidden {
                show_main(&handle);
            }
            // Development: open a tab directly (screenshots without clicking).
            #[cfg(debug_assertions)]
            if let (Some(js), Some(w)) = (std::env::var("CLIPPER_DEV_JS_FILE").ok().and_then(|f| std::fs::read_to_string(f).ok()), handle.get_webview_window("main")) {
                let _ = w.eval(&format!("setTimeout(async () => {{ try {{ {js} }} catch (e) {{ uiLog('dev js: ' + e); }} }}, 6000)"));
            }
            #[cfg(debug_assertions)]
            if let (Ok(_), Some(w)) = (std::env::var("CLIPPER_DEV_EDIT"), handle.get_webview_window("main")) {
                let then = if std::env::var("CLIPPER_DEV_EDIT").as_deref() == Ok("export") {
                    "ed.start = 1; ed.end = 4; document.querySelector('#ed-tracks input').value = 50; \
                     document.querySelector('#ed-tracks input').oninput(); $('ed-export').click();"
                } else { "" };
                let _ = w.eval(&format!(
                    "setTimeout(async () => {{ await openEditor((await invoke('list_clips'))[0]); {then} }}, 1500)"));
            }
            fit_window(&handle);
            fit_zoom(&handle);
            #[cfg(debug_assertions)]
            if let (Ok(view), Some(w)) = (std::env::var("CLIPPER_DEV_VIEW"), handle.get_webview_window("main")) {
                let js = format!("setTimeout(() => document.querySelector('[data-view={view}]')?.click(), 800)");
                let _ = w.eval(&js);
            }
            Ok(())
        })
        .on_window_event(|window, ev| {
            if let WindowEvent::Resized(_) = ev {
                if window.label() == "main" {
                    fit_zoom(window.app_handle());
                }
            }
            // Dragged to a screen with another scale: fit it there too.
            if let WindowEvent::ScaleFactorChanged { .. } = ev {
                if window.label() == "main" {
                    let app = window.app_handle().clone();
                    // After Windows has applied the new size.
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        fit_window(&app);
                        fit_zoom(&app);
                    });
                }
            }
            // Closing the window keeps Clipper running in the tray, unless the
            // user turned that off: then the close button quits Clipper.
            if let WindowEvent::CloseRequested { api, .. } = ev {
                api.prevent_close();
                if window.label() == "main" && !CLOSE_TO_TRAY.load(Ordering::SeqCst) {
                    // Quitting mid-recording would cut the file off unfinished:
                    // keep running in the tray until the recording is stopped.
                    let recording = window.app_handle().state::<AppState>().status.try_lock().map(|s| s.recording).unwrap_or(true);
                    if !recording && project::exporting() {
                        let _ = window.hide();
                        notify::notice(window.app_handle(), i18n::k("Still making your video"), i18n::t("Clipper can close when it is done"));
                        return;
                    }
                    if !recording {
                        clog!("window closed: quitting (close to tray is off)");
                        window.app_handle().exit(0);
                        return;
                    }
                    let _ = window.hide();
                    notify::notice(window.app_handle(), i18n::k("Still recording"), i18n::t("Stop it from the tray"));
                    return;
                }
                let _ = window.hide();
                static TOLD: AtomicBool = AtomicBool::new(false);
                if window.label() == "main" && !TOLD.swap(true, Ordering::SeqCst) {
                    let app = window.app_handle().clone();
                    // Linux desktops close every window before the PC goes off: that is no choice for the tray.
                    // Only a few seconds later it is known (they wait up to 2.5 s for the windows).
                    #[cfg(not(windows))]
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(4));
                        if session_end::ending() {
                            clog!("the window was closed because the PC goes off: quitting");
                            app.exit(0);
                        } else if app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true)) {
                            notify::info(&app, i18n::k("Clipper runs in the tray"), "");
                        }
                    });
                    #[cfg(windows)]
                    notify::info(&app, i18n::k("Clipper runs in the tray"), "");
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Clipper");

    app.run(|app, ev| {
        // Quitting right after a clip key: first put the clip in its folder (it was found back in
        // "Recovered" otherwise). The window is gone already; at most half a minute.
        if let RunEvent::ExitRequested { api, code, .. } = &ev {
            static WAITED: AtomicBool = AtomicBool::new(false);
            if clips_busy() && !WAITED.swap(true, Ordering::SeqCst) {
                api.prevent_exit();
                clog!("quitting: waiting for a clip to be stored");
                for w in app.webview_windows().values() { let _ = w.hide(); }
                let (app, code) = (app.clone(), code.unwrap_or(0));
                tauri::async_runtime::spawn(async move {
                    let t0 = std::time::Instant::now();
                    while clips_busy() && t0.elapsed() < std::time::Duration::from_secs(30) {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                    app.exit(code);
                });
                return;
            }
        }
        if let RunEvent::Exit = ev {
            let state = app.state::<AppState>();
            // Deleted in the library just before quitting: Undo is gone with the window.
            let held: Vec<String> = state.pending_delete.lock().unwrap().drain().collect();
            for p in held {
                let _ = trash_clip(&state, &p);
            }
            state.obs.shutdown();
            camera::forget_all();
            #[cfg(not(windows))]
            {
                hotkey::unbind();
                state_file(None);
            }
            log::quit();
        }
    });
}

#[cfg(test)]
mod tests {
    /// Every border is drawn twice (`--bc`, style.css): a rule that sets a border's colour and
    /// forgets `--bc` would keep the old colour on top of the new one.
    #[test]
    fn borders_set_their_outline_colour() {
        let rule = regex::Regex::new(r"([^{}]+)\{([^{}]*)\}").unwrap();
        let border = regex::Regex::new(r"(^|[^\w-])(border:\s*(0|none|1px solid)|border-color:)").unwrap();
        for css in [include_str!("../../ui/style.css"), include_str!("../../ui/library.css"), include_str!("../../ui/months.css"), include_str!("../../ui/studio.css")] {
            for r in rule.captures_iter(css) {
                let sel = r[1].trim();
                if border.is_match(&r[2]) && !sel.contains("::") && !sel.ends_with("html") {
                    assert!(r[2].contains("--bc:"), "a border without --bc: {sel}");
                }
            }
        }
    }

    /// Another place, limit or no camera is another copy; the same is found again.
    #[test]
    fn a_copy_belongs_to_its_camera_and_place() {
        use super::{camera, share_name};
        let clip = std::path::Path::new("/clips/Rocket League.mp4");
        let cam = |x| (camera::Place { x, y: 0.0, w: 0.25 }, camera::Cam { file: "/cam.mp4".into(), offset: 0.5, place: None });
        let names = [share_name(clip, None, Some(&cam(0.75))), share_name(clip, None, Some(&cam(0.0))),
            share_name(clip, Some(20.0), Some(&cam(0.75))), share_name(clip, Some(20.0), None)];
        assert_eq!(names.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        assert_eq!(names[0], share_name(clip, None, Some(&cam(0.75))));
        assert!(names[0].starts_with("Rocket League (camera) ") && names[3].starts_with("Rocket League (Discord 20 MB) "));
    }

    #[test]
    fn accent_colours_are_checked() {
        assert_eq!(super::hex_color("#FF5fA2").as_deref(), Some("#ff5fa2"));
        assert_eq!(super::hex_color(" #00aaff ").as_deref(), Some("#00aaff"));
        for bad in ["ff5fa2", "#fff", "#ff5fa", "#ff5fa2x", "#gg0000", "red", ""] {
            assert_eq!(super::hex_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn data_folder_is_renamed_once() {
        let d = crate::testutil::TempDir::new("datafolder");
        let old = d.join("nl.jeremyklootwijk.clipper");
        std::fs::create_dir_all(old.join("obs")).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        let (dir, note) = super::data_folder(&old);
        assert_eq!(dir, d.join("Clipper"));
        assert!(note.unwrap().starts_with("data folder renamed"));
        assert!(dir.join("settings.json").exists() && dir.join("obs").exists() && !old.exists());
        // Next start: nothing to do.
        assert_eq!(super::data_folder(&old), (d.join("Clipper"), None));
    }

    #[test]
    fn webview_folder_is_renamed_and_kept() {
        let d = crate::testutil::TempDir::new("webviewfolder");
        let old = d.join("nl.jeremyklootwijk.clipper");
        std::fs::create_dir_all(old.join("EBWebView")).unwrap();
        let (dir, note) = super::webview_folder(&old);
        assert_eq!(dir, d.join("Clipper"));
        assert!(note.unwrap().starts_with("webview folder renamed"));
        assert!(dir.join("EBWebView").exists() && !old.exists());
        // Tauri or an older Clipper made the old one again: keep using ours.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(super::webview_folder(&old), (d.join("Clipper"), None));
    }

    #[test]
    fn fresh_install_skips_a_foreign_clipper_folder() {
        let d = crate::testutil::TempDir::new("freshforeign");
        let old = d.join("nl.jeremyklootwijk.clipper");
        std::fs::create_dir_all(d.join("Clipper").join("other")).unwrap();
        assert_eq!(super::data_folder(&old), (old.clone(), None));
        assert_eq!(super::webview_folder(&old), (old.clone(), None));
        // Our own fresh folder, before settings.json exists: the log marks it.
        std::fs::create_dir_all(d.join("Clipper").join("logs")).unwrap();
        std::fs::write(d.join("Clipper").join("logs").join("clipper.log"), "").unwrap();
        assert_eq!(super::data_folder(&old), (d.join("Clipper"), None));
    }

    #[test]
    fn someone_elses_clipper_folder_is_left_alone() {
        let d = crate::testutil::TempDir::new("datafolder-other");
        let old = d.join("nl.jeremyklootwijk.clipper");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        std::fs::create_dir_all(d.join("Clipper")).unwrap(); // another program's
        assert_eq!(super::data_folder(&old), (old.clone(), None));
        assert!(old.join("settings.json").exists());
    }

    #[test]
    fn zoom_is_the_chosen_size_unless_the_window_is_too_small() {
        use super::zoom_for;
        assert_eq!(zoom_for(0.0, 1100.0, 720.0), 1.0);
        assert_eq!(zoom_for(0.0, 2560.0, 1400.0), 1.0); // never grows with the window
        assert_eq!(zoom_for(0.0, 960.0, 515.0), 0.8); // 200 % display scaling on 1080p
        assert_eq!(zoom_for(1.5, 1100.0, 720.0), 1.15);
        assert_eq!(zoom_for(0.0, 700.0, 700.0), 1.0); // narrow: the bars fold, nothing shrinks
        assert_eq!(zoom_for(0.0, 600.0, 700.0), 0.9);
        assert_eq!(zoom_for(0.8, 900.0, 600.0), 0.8);
        assert_eq!(zoom_for(1.0, 300.0, 250.0), 0.5);
    }
}
