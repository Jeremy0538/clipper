#![cfg_attr(not(windows), allow(dead_code))]
//! Clip confirmation: a short chime and a small toast in the top-right corner.
//! The toast never takes focus (a fullscreen game must not minimize) and lets
//! clicks through. Both can be switched off in the settings.

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

pub const TOAST: &str = "toast";
/// The window holds the 340 px card plus 10 px around it for its shadow.
const TOAST_W: f64 = 360.0;
const TOAST_H: f64 = 104.0;
const PAD: f64 = 10.0;
const MARGIN: f64 = 24.0;
const SHOW_MS: u64 = 2600;
/// Problems (and a silent clip, and a `notice`) stay longer.
const PROBLEM_MS: u64 = 6000;
/// A toast with buttons stays longer and is taller.
const ASK_MS: u64 = 8000;
const ASK_H: f64 = 146.0;
/// "Clip saved" with Play, Edit and Share.
const SAVED_ASK_MS: u64 = 6000;
/// The card's leave animation (toast.css) before the window hides.
const LEAVE_MS: u64 = 230;
/// A track whose peak stays under this for the whole session is silent (as editor.rs).
const SILENT_DB: f64 = -80.0;

/// Create the (hidden) toast window; on Linux its page then moves into a layer window.
pub fn setup(app: &AppHandle, webview_dir: Option<&std::path::Path>) -> tauri::Result<()> {
    {
        use tauri::{WebviewUrl, WebviewWindowBuilder};
        let w = WebviewWindowBuilder::new(app, TOAST, WebviewUrl::App("toast.html".into()))
            .title("Clipper")
            .inner_size(TOAST_W, TOAST_H)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false);
        // Same WebView2 data folder as the main window (one process can't mix them).
        let w = match webview_dir {
            Some(d) => w.data_directory(d.to_path_buf()),
            None => w,
        }
        .build()?;
        #[cfg(windows)]
        crate::revive_page(&w);
        #[cfg(windows)]
        let _ = w.set_ignore_cursor_events(true);
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            win::make_passive(windows::Win32::Foundation::HWND(hwnd.0));
        }
        #[cfg(not(windows))]
        {
            crate::webkit::follow_screen_rate(&w);
            fit_zoom(app);
            crate::layer::adopt(&w, (MARGIN - PAD) as i32);
        }
    }
    Ok(())
}

/// Linux: undo a text size a few percent off 100 %, like in the main window.
#[cfg(not(windows))]
pub fn fit_zoom(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(TOAST) {
        let _ = w.set_zoom(crate::webkit::undo_text_scale());
    }
}

static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// When the last toast that already says what happens next was shown ("Clipper
/// on", "Game detected"). The buffer's own start/stop toast is skipped for a
/// while after it: one message instead of two, and the buttons of "Game
/// detected" aren't replaced a second later.
static LEAD: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const LEAD_COVERS: std::time::Duration = std::time::Duration::from_secs(12);

pub fn mark_lead() {
    *LEAD.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// Did a toast just say this already? (Clears it: it covers one follow-up.)
pub fn covered_by_lead() -> bool {
    let mut l = LEAD.lock().unwrap_or_else(|e| e.into_inner());
    let hit = l.is_some_and(|t| t.elapsed() < LEAD_COVERS);
    *l = None;
    hit
}

/// Fire-and-forget toast (+ chime on success).
pub fn toast(app: &AppHandle, ok: bool, title: impl Into<String>, detail: impl Into<String>) {
    let (app, title, detail) = (app.clone(), title.into(), detail.into());
    tauri::async_runtime::spawn(async move { show(&app, ok, &title, &detail, ok, false).await });
}

/// Toast without the chime (status info like "game detected").
pub fn info(app: &AppHandle, title: impl Into<String>, detail: impl Into<String>) {
    let (app, title, detail) = (app.clone(), title.into(), detail.into());
    tauri::async_runtime::spawn(async move { show(&app, true, &title, &detail, false, false).await });
}

/// Info toast shown even with "Pop-up notifications" off: for rare, one-off
/// news the user would otherwise miss (an update found at start).
pub fn notice(app: &AppHandle, title: impl Into<String>, detail: impl Into<String>) {
    let (app, title, detail) = (app.clone(), title.into(), detail.into());
    tauri::async_runtime::spawn(async move { show(&app, true, &title, &detail, false, true).await });
}

// ---------- silent sources (0.9.0) ----------
// Since the buffer started: did the Mic and Game Audio inputs ever go above
// SILENT_DB? OBS's meters are after the filters, so a mic that is only quiet
// (noise suppression) is not told apart from a dead one per clip: Clipper only
// warns when the input was silent the whole session. At most once per source
// and game, until it was heard again.
struct Session {
    since: Option<std::time::Instant>,
    heard: Vec<(String, bool)>,
    warned: Vec<String>,
}
static SESSION: std::sync::Mutex<Session> = std::sync::Mutex::new(Session { since: None, heard: Vec::new(), warned: Vec::new() });

/// The buffer (re)started: a new session.
pub fn session_start() {
    let mut s = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    s.since = Some(std::time::Instant::now());
    s.heard.clear();
}

/// A meter reading of an input (lib.rs, InputVolumeMeters).
pub fn level(name: &str, db: f64) {
    if name != crate::obs::setup::MIC && name != crate::obs::setup::GAME_AUDIO {
        return;
    }
    let mut s = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let loud = db > SILENT_DB;
    match s.heard.iter_mut().find(|(n, _)| n == name) {
        Some(e) => e.1 |= loud,
        None => s.heard.push((name.to_string(), loud)),
    }
    if loud {
        s.warned.retain(|w| !w.ends_with(&format!("|{name}")));
    }
}

/// Which of the given inputs were silent the whole session (at least `min` long),
/// not yet warned about for this game. Marks them as warned.
fn silent(inputs: &[&str], game: &str, min: std::time::Duration) -> Vec<String> {
    let mut s = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if !s.since.is_some_and(|t| t.elapsed() >= min) {
        return vec![];
    }
    let out: Vec<String> = inputs.iter()
        .filter(|n| s.heard.iter().any(|(h, loud)| h == *n && !loud))
        .filter(|n| !s.warned.contains(&format!("{game}|{n}")))
        .map(|n| n.to_string())
        .collect();
    for n in &out {
        s.warned.push(format!("{game}|{n}"));
    }
    out
}

/// Which pop-up a silent clip shows instead of "Clip saved".
fn silent_detail(mic: bool, game: bool) -> Option<String> {
    match (mic, game) {
        (true, true) => Some(crate::i18n::t("Your microphone and the game were silent. Check them in Clipper.")),
        (true, false) => Some(crate::i18n::t("Your microphone was silent. Check it in Clipper.")),
        (false, true) => Some(crate::i18n::t("The game was silent. Check it in Clipper.")),
        _ => None,
    }
}

/// When the last "Clip saved" pop-up showed and how many clips it counts: clips
/// saved while it is still up stack into "3 clips saved".
static STACK: std::sync::Mutex<Option<(std::time::Instant, u32)>> = std::sync::Mutex::new(None);

/// A kept picture of a game (autobuffer keeps them in `<data>/icons`), if there is one.
fn game_icon(app: &AppHandle, game: &str) -> Option<String> {
    let p = app.state::<crate::AppState>().obs.data_dir.join("icons").join(format!("{}.png", crate::clips::sanitize(game)));
    p.is_file().then(|| p.to_string_lossy().into_owned())
}

/// A new clip, recording, screenshot or combined clip (0.9.0): the pop-up shows its
/// picture (with the length), a tick, a count when clips stack up, or a red "!"
/// when the clip's microphone or game sound was silent the whole session.
/// `what`: "clip" | "recording" | "screenshot" | "combined"; `game`: its folder.
pub fn saved(app: &AppHandle, what: &'static str, path: std::path::PathBuf, game: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<crate::AppState>();
        let (toast_on, sound_on, theme, audio) = {
            let u = st.user.lock().await;
            (u.toast, u.sound, (u.theme.clone(), u.accent.clone(), u.accent_color.clone()), u.audio.clone())
        };
        if sound_on {
            chime();
        }
        let title_en = match what {
            "recording" => crate::i18n::k("Recording saved"),
            "screenshot" => crate::i18n::k("Screenshot saved"),
            "combined" => crate::i18n::k("Clips combined"),
            _ => crate::i18n::k("Clip saved"),
        };
        // Silent sources: only for clips of a game (the desktop has no "game sound").
        let mut quiet: Vec<String> = vec![];
        if what == "clip" && game != crate::clips::DESKTOP {
            let mut inputs = vec![];
            if audio.mic_enabled {
                inputs.push(crate::obs::setup::MIC);
            }
            if matches!(audio.game_mode, crate::settings::GameAudioMode::Game | crate::settings::GameAudioMode::Desktop) {
                inputs.push(crate::obs::setup::GAME_AUDIO);
            }
            if toast_on && kind_shown(&app, "Microphone not found").await {
                quiet = silent(&inputs, &game, std::time::Duration::from_secs(20));
            }
        }
        let warn = silent_detail(quiet.iter().any(|q| q == crate::obs::setup::MIC), quiet.iter().any(|q| q == crate::obs::setup::GAME_AUDIO));
        if let Some(w) = &warn {
            crate::clog!("pop-up: silent clip ({w})");
        }
        if !toast_on || (warn.is_none() && !kind_shown(&app, title_en).await) {
            return;
        }
        let count = if what == "clip" && warn.is_none() {
            let mut s = STACK.lock().unwrap_or_else(|e| e.into_inner());
            let n = match *s {
                Some((t, n)) if t.elapsed() < std::time::Duration::from_millis(if cfg!(windows) { SHOW_MS } else { SAVED_ASK_MS }) => n + 1,
                _ => 1,
            };
            *s = Some((std::time::Instant::now(), n));
            n
        } else {
            1
        };
        let title = if count > 1 {
            crate::i18n::tf("{n} clips saved", &[("n", &count.to_string())])
        } else {
            crate::i18n::t(title_en)
        };
        // The picture: the screenshot itself, else the clip's still (made by ffmpeg,
        // given 1.5 s), else the game's icon.
        let (mut pic, mut dur) = (None, 0.0);
        if what == "screenshot" {
            pic = Some(path.to_string_lossy().into_owned());
        } else if let Some(tools) = crate::tools::installed(&st.obs.data_dir) {
            let made = tokio::time::timeout(std::time::Duration::from_millis(1500),
                crate::thumbs::thumb(&tools, &st.obs.data_dir.join("thumbs"), &path)).await;
            if let Ok(Ok((jpg, d))) = made {
                pic = Some(jpg);
                dur = d;
            }
        }
        let icon = if pic.is_none() { game_icon(&app, &game) } else { None };
        let detail = warn.clone().unwrap_or_else(|| match what {
            "recording" | "combined" => path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            _ if game == crate::clips::DESKTOP => crate::i18n::t("Desktop"),
            _ => game.clone(),
        });
        // Linux: what the player may want next. (On Windows the pop-up lets clicks through to the game.)
        let actions = if cfg!(windows) {
            vec![]
        } else if what == "screenshot" {
            vec![["play", &crate::i18n::t("Open")].map(String::from), ["share", &crate::i18n::t("Share")].map(String::from)]
        } else {
            vec![["play", &crate::i18n::t("Play")].map(String::from), ["edit", &crate::i18n::t("Edit")].map(String::from), ["share", &crate::i18n::t("Share")].map(String::from)]
        };
        let asks = !actions.is_empty();
        let badge = if warn.is_some() { json!("warn") } else if count > 1 { json!(count) } else { json!("ok") };
        send(&app, json!({
            "kind": if warn.is_some() { "error" } else { "saved" }, "title": title, "detail": detail,
            "pic": pic, "dur": dur, "icon": icon, "badge": badge, "stack": count > 1, "flash": what == "screenshot",
            "context": path, "actions": actions,
            "theme": theme.0, "accent": theme.1, "accent_color": theme.2,
        }));
        present(&app, if asks { ASK_H } else { TOAST_H }, if warn.is_some() { PROBLEM_MS } else if asks { SAVED_ASK_MS } else { SHOW_MS }, asks).await;
    });
}

/// "Game detected" with "Not now" / "Never for this game" (toast_action in lib.rs).
/// The toast takes clicks while these buttons show, but still never takes focus.
pub fn game_detected(app: &AppHandle, game: &str) {
    let (app, game) = (app.clone(), game.to_string());
    tauri::async_runtime::spawn(async move {
        let (theme, key) = {
            let st = app.state::<crate::AppState>();
            let u = st.user.lock().await;
            if !u.toast || u.toast_off.iter().any(|k| k == "game") {
                return;
            }
            ((u.theme.clone(), u.accent.clone(), u.accent_color.clone()), u.hotkey.saves_hint())
        };
        // Says that clipping starts: the buffer's own toast is not needed after it.
        mark_lead();
        send(&app, json!({
            "kind": "info", "title": crate::i18n::tf("Clipping {game}", &[("game", &game)]), "detail": key, "theme": theme.0, "accent": theme.1, "accent_color": theme.2,
            "icon": game_icon(&app, &game),
            "context": game, "actions": [["not_now", crate::i18n::t("Not now")], ["never", crate::i18n::t("Never for this game")]],
        }));
        present(&app, ASK_H, ASK_MS, true).await;
    });
}

/// Fill the pop-up; `present` shows it.
#[cfg(windows)]
fn send(app: &AppHandle, toast: serde_json::Value) {
    let _ = app.emit_to(TOAST, "toast", toast);
}

/// Linux: the card (layer.rs), else the desktop's own notifications.
#[cfg(not(windows))]
fn send(app: &AppHandle, mut toast: serde_json::Value) {
    if crate::layer::ready() {
        if toast["theme"] == "matugen" {
            toast["matugen"] = json!(crate::matugen::colors());
        }
        let _ = app.emit_to(TOAST, "toast", toast);
        return;
    }
    let s = |k: &str| toast[k].as_str().unwrap_or_default().to_string();
    let problem = s("kind") == "error";
    let mut c = tokio::process::Command::new("notify-send");
    c.args(["-a", "Clipper", "-u", if problem { "critical" } else { "normal" }]);
    let asks = toast["actions"].as_array().is_some_and(|a| !a.is_empty());
    c.args(["-t", &if asks { ASK_MS } else if problem { PROBLEM_MS } else { SHOW_MS }.to_string()]);
    c.args(["-i", &["pic", "icon"].map(s).into_iter().find(|p| !p.is_empty()).unwrap_or("clipper".into())]);
    for a in toast["actions"].as_array().into_iter().flatten() {
        c.args(["-A", &format!("{}={}", a[0].as_str().unwrap_or_default(), a[1].as_str().unwrap_or_default())]);
    }
    c.arg("--").arg(s("title")).arg(s("detail"));
    let (app, game) = (app.clone(), s("context"));
    tauri::async_runtime::spawn(async move {
        match c.output().await {
            Ok(o) => {
                let action = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !action.is_empty() {
                    let _ = crate::toast_action(app, action, game, Some(false)).await;
                }
            }
            Err(e) => crate::log::once("notify", &format!("no pop-ups: notify-send: {e}")),
        }
    });
}

/// Hide the toast now (a button in it was used).
pub fn hide(app: &AppHandle) {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(windows))]
    crate::layer::hide(app);
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(TOAST) {
        let _ = w.hide();
        set_clickable(&w, false);
    }
}

#[cfg(windows)]
fn set_clickable(w: &tauri::WebviewWindow, on: bool) {
    {
        let _ = w.set_ignore_cursor_events(!on);
        if let Ok(hwnd) = w.hwnd() {
            win::set_click_through(windows::Win32::Foundation::HWND(hwnd.0), !on);
        }
    }
}

/// A pop-up title (English, see kind_of) in the current language.
fn display_title(title: &str) -> String {
    match title.strip_prefix("Clipping ") {
        Some(game) if !matches!(title, "Clipping desktop" | "Clipping stopped") => crate::i18n::tf("Clipping {game}", &[("game", &game)]),
        _ => crate::i18n::t(title),
    }
}

/// Which kind of pop-up a title is, for the per-kind switches in Settings.
/// Every title in the app is listed here (the test below checks the kinds).
pub fn kind_of(title: &str) -> &'static str {
    match title {
        "Clip saved" | "Recording saved" | "Screenshot saved" | "Clips combined" => "saved",
        "Game detected" => "game",
        "Clipper on" | "Clipper off" | "Recording" => "clipping",
        t if t.starts_with("Clipping") => "clipping",
        "Clipper problem" | "Recorder problem" | "Using CPU encoding" | "Microphone not found" => "problems",
        _ => "other",
    }
}

async fn kind_shown(app: &AppHandle, title: &str) -> bool {
    let st = app.state::<crate::AppState>();
    let u = st.user.lock().await;
    !u.toast_off.iter().any(|k| k == kind_of(title))
}

/// `ok` = success styling; `title` big line, `detail` small line.
async fn show(app: &AppHandle, ok: bool, title: &str, detail: &str, with_sound: bool, always: bool) {
    let (toast_on, sound_on, theme) = {
        let st = app.state::<crate::AppState>();
        let u = st.user.lock().await;
        (u.toast, u.sound, (u.theme.clone(), u.accent.clone(), u.accent_color.clone()))
    };
    if sound_on && with_sound {
        chime();
    }
    if !always && (!toast_on || !kind_shown(app, title).await) {
        return;
    }
    // error = red edge (problems stay 6 s), else the accent; same theme as the app.
    let problem = !ok || kind_of(title) == "problems";
    let kind = if problem { "error" } else if with_sound { "saved" } else { "info" };
    send(app, json!({ "kind": kind, "title": display_title(title), "detail": detail, "theme": theme.0, "accent": theme.1, "accent_color": theme.2 }));
    present(app, TOAST_H, if problem || always { PROBLEM_MS } else { SHOW_MS }, false).await;
}

/// The screen of the active window (the game), so the pop-up shows where the
/// player looks; None when it can't be told (then the primary screen).
#[cfg(windows)]
fn active_monitor(w: &tauri::WebviewWindow) -> Option<tauri::Monitor> {
    use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect}};
    let mut r = RECT::default();
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || GetWindowRect(fg, &mut r).is_err() {
            return None;
        }
    }
    let (cx, cy) = ((r.left as i64 + r.right as i64) / 2, (r.top as i64 + r.bottom as i64) / 2);
    w.available_monitors().ok()?.into_iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        cx >= p.x as i64 && cx < p.x as i64 + s.width as i64 && cy >= p.y as i64 && cy < p.y as i64 + s.height as i64
    })
}

/// Show the toast window in the corner for `ms`, then hide it (unless a newer toast came).
async fn present(app: &AppHandle, height: f64, ms: u64, clickable: bool) {
    #[cfg(not(windows))]
    if crate::layer::ready() {
        use std::sync::atomic::Ordering;
        crate::layer::show(app, TOAST_W as i32, height as i32, PAD as i32, clickable);
        let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        // It stays while the mouse is on it (at most a minute more).
        for _ in 0..200 {
            if !clickable || GENERATION.load(Ordering::SeqCst) != gen || !crate::layer::hovered(app).await { break }
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        if GENERATION.load(Ordering::SeqCst) == gen {
            let _ = app.emit_to(TOAST, "toast-leave", ());
            tokio::time::sleep(std::time::Duration::from_millis(LEAVE_MS)).await;
            if GENERATION.load(Ordering::SeqCst) == gen {
                crate::layer::hide(app);
            }
        }
    }
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(TOAST) {
        use std::sync::atomic::Ordering;
        let _ = w.set_size(tauri::LogicalSize::new(TOAST_W, height));
        set_clickable(&w, clickable);
        if let Some(m) = active_monitor(&w).or_else(|| w.primary_monitor().ok().flatten()) {
            let s = m.scale_factor();
            // The card (not the window with its shadow room) is MARGIN from the edges.
            let x = m.position().x as f64 + m.size().width as f64 - (TOAST_W - PAD + MARGIN) * s;
            let y = m.position().y as f64 + (MARGIN - PAD) * s;
            let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
        }
        if let Ok(hwnd) = w.hwnd() {
            win::show_no_activate(windows::Win32::Foundation::HWND(hwnd.0));
        }
        let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        if GENERATION.load(Ordering::SeqCst) != gen {
            return;
        }
        // Let the card leave (up and transparent) before the window goes.
        let _ = app.emit_to(TOAST, "toast-leave", ());
        tokio::time::sleep(std::time::Duration::from_millis(LEAVE_MS)).await;
        if GENERATION.load(Ordering::SeqCst) == gen {
            let _ = w.hide();
            set_clickable(&w, false);
        }
    }
}

#[cfg(windows)]
fn chime() {
    use std::sync::OnceLock;
    use windows::{core::PCWSTR, Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT}};
    // Async playback reads the buffer after the call returns: keep it static.
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WAV.get_or_init(chime_wav);
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
fn chime() {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let wav = run.join("clipper-chime.wav");
    if std::fs::write(&wav, chime_wav()).is_ok() {
        std::thread::spawn(move || {
            let _ = std::process::Command::new("pw-play").arg(&wav).stderr(std::process::Stdio::null()).status();
        });
    }
}

/// Two soft rising notes as a 16-bit mono WAV.
fn chime_wav() -> Vec<u8> {
    const RATE: u32 = 44_100;
    let notes = [(880.0f32, 0.09f32), (1318.5, 0.16)];
    let mut pcm: Vec<i16> = vec![];
    for (freq, dur) in notes {
        let n = (RATE as f32 * dur) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let attack = (t / 0.005).min(1.0);
            let decay = (-t * 18.0).exp();
            let v = (2.0 * std::f32::consts::PI * freq * t).sin() * attack * decay * 0.35;
            pcm.push((v * i16::MAX as f32) as i16);
        }
    }
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(windows)]
mod win {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
            WDA_EXCLUDEFROMCAPTURE,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_EX_LAYERED,
        },
    };

    /// Never activate, no taskbar/alt-tab entry, clicks pass through.
    pub fn make_passive(hwnd: HWND) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let add = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | add);
            // Never in a clip, recording or screenshot of the desktop (Windows 10 2004+;
            // older Windows just ignores it).
            if let Err(e) = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) {
                crate::clog!("toast: could not keep it out of captures: {e}");
            }
        }
    }

    /// Clicks pass through (normal toasts) or reach the buttons (game detected).
    /// WS_EX_NOACTIVATE stays either way: a click never takes focus from a game.
    pub fn set_click_through(hwnd: HWND, through: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let t = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if through { ex | t } else { ex & !t });
        }
    }

    pub fn show_no_activate(hwnd: HWND) {
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_header() {
        let w = super::chime_wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
    }

    #[test]
    fn silent_sources_warn_once_per_game() {
        use std::time::Duration;
        let (mic, game) = (crate::obs::setup::MIC, crate::obs::setup::GAME_AUDIO);
        super::session_start();
        super::level(mic, -100.0);
        super::level(game, -30.0);
        assert!(super::silent(&[mic, game], "A", Duration::from_secs(60)).is_empty(), "session too short");
        assert_eq!(super::silent(&[mic, game], "A", Duration::ZERO), vec![mic.to_string()]);
        assert!(super::silent(&[mic, game], "A", Duration::ZERO).is_empty(), "once per game");
        assert_eq!(super::silent(&[mic], "B", Duration::ZERO), vec![mic.to_string()], "another game");
        super::level(mic, -20.0);
        super::session_start();
        super::level(mic, -100.0);
        assert_eq!(super::silent(&[mic], "A", Duration::ZERO), vec![mic.to_string()], "heard again in between");
        assert!(super::silent_detail(false, false).is_none());
    }

    #[test]
    fn every_pop_up_has_a_kind() {
        for (t, k) in [("Clip saved", "saved"), ("Game detected", "game"), ("Clipper off", "clipping"),
                       ("Clipping your desktop", "clipping"), ("Clipping stopped", "clipping"),
                       ("Recorder problem", "problems"), ("Old clips deleted", "other")] {
            assert_eq!(super::kind_of(t), k, "{t}");
        }
    }
}
