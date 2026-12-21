#![cfg_attr(not(windows), allow(dead_code))]
//! Clip confirmation: a short chime and a small toast in the top-right corner.
//! The toast never takes focus (a fullscreen game must not minimize) and lets
//! clicks through. Both can be switched off in the settings.

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

pub const TOAST: &str = "toast";
const TOAST_W: f64 = 340.0;
const TOAST_H: f64 = 84.0;
const MARGIN: f64 = 24.0;
const SHOW_MS: u64 = 2600;
/// A toast with buttons stays longer and is taller.
const ASK_MS: u64 = 8000;
const ASK_H: f64 = 122.0;

/// Create the (hidden) toast window. Windows only; on Linux this is a no-op.
pub fn setup(app: &AppHandle, webview_dir: Option<&std::path::Path>) -> tauri::Result<()> {
    #[cfg(windows)]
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
        let _ = w.set_ignore_cursor_events(true);
        if let Ok(hwnd) = w.hwnd() {
            win::make_passive(windows::Win32::Foundation::HWND(hwnd.0));
        }
    }
    let _ = (app, webview_dir);
    Ok(())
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
        let _ = app.emit_to(TOAST, "toast", json!({
            "kind": "info", "title": crate::i18n::tf("Clipping {game}", &[("game", &game)]), "detail": key, "theme": theme.0, "accent": theme.1, "accent_color": theme.2,
            "context": game, "actions": [["not_now", crate::i18n::t("Not now")], ["never", crate::i18n::t("Never for this game")]],
        }));
        present(&app, ASK_H, ASK_MS, true).await;
    });
}

/// Hide the toast now (a button in it was used).
pub fn hide(app: &AppHandle) {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(TOAST) {
        let _ = w.hide();
        set_clickable(&w, false);
    }
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn set_clickable(w: &tauri::WebviewWindow, on: bool) {
    #[cfg(windows)]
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
    // saved = green edge (with chime), info = accent, error = red; same theme as the app.
    let kind = if !ok { "error" } else if with_sound { "saved" } else { "info" };
    let _ = app.emit_to(TOAST, "toast", json!({ "kind": kind, "title": display_title(title), "detail": detail, "theme": theme.0, "accent": theme.1, "accent_color": theme.2 }));
    present(app, TOAST_H, SHOW_MS, false).await;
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
#[cfg_attr(not(windows), allow(unused_variables))]
async fn present(app: &AppHandle, height: f64, ms: u64, clickable: bool) {
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(TOAST) {
        use std::sync::atomic::Ordering;
        let _ = w.set_size(tauri::LogicalSize::new(TOAST_W, height));
        set_clickable(&w, clickable);
        if let Some(m) = active_monitor(&w).or_else(|| w.primary_monitor().ok().flatten()) {
            let s = m.scale_factor();
            let x = m.position().x as f64 + m.size().width as f64 - (TOAST_W + MARGIN) * s;
            let y = m.position().y as f64 + MARGIN * s;
            let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
        }
        if let Ok(hwnd) = w.hwnd() {
            win::show_no_activate(windows::Win32::Foundation::HWND(hwnd.0));
        }
        let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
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
fn chime() {}

/// Two soft rising notes as a 16-bit mono WAV.
#[cfg_attr(not(windows), allow(dead_code))]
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
    fn every_pop_up_has_a_kind() {
        for (t, k) in [("Clip saved", "saved"), ("Game detected", "game"), ("Clipper off", "clipping"),
                       ("Clipping your desktop", "clipping"), ("Clipping stopped", "clipping"),
                       ("Recorder problem", "problems"), ("Old clips deleted", "other")] {
            assert_eq!(super::kind_of(t), k, "{t}");
        }
    }
}
