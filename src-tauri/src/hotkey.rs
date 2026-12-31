//! The clip key (default F8, user-configurable). A low-level keyboard hook and
//! raw input only *listen*: the key still reaches the game (a combo like Shift+F can be
//! sprint + interact). Armed only while the replay buffer runs, so the key does nothing
//! outside games.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Hotkey {
    /// DOM `KeyboardEvent.code`, e.g. "KeyF", "F8", "Digit1".
    pub code: String,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self { code: "F8".into(), shift: false, ctrl: false, alt: false }
    }
}

impl Hotkey {
    /// Windows virtual-key code for `code`; None for unsupported keys.
    pub fn vk(&self) -> Option<u32> {
        let c = self.code.as_str();
        let single = |s: &str| s.len() == 1;
        if let Some(l) = c.strip_prefix("Key").filter(|s| single(s)) {
            let ch = l.as_bytes()[0];
            return ch.is_ascii_uppercase().then_some(ch as u32);
        }
        if let Some(d) = c.strip_prefix("Digit").filter(|s| single(s)) {
            let ch = d.as_bytes()[0];
            return ch.is_ascii_digit().then_some(ch as u32);
        }
        if let Some(d) = c.strip_prefix("Numpad").and_then(|s| s.parse::<u32>().ok()) {
            return (d <= 9).then_some(0x60 + d);
        }
        if let Some(n) = c.strip_prefix('F').and_then(|s| s.parse::<u32>().ok()) {
            return (1..=24).contains(&n).then_some(0x70 + n - 1);
        }
        Some(match c {
            "Backquote" => 0xC0, "Minus" => 0xBD, "Equal" => 0xBB, "BracketLeft" => 0xDB,
            "BracketRight" => 0xDD, "Backslash" => 0xDC, "Semicolon" => 0xBA, "Quote" => 0xDE,
            "Comma" => 0xBC, "Period" => 0xBE, "Slash" => 0xBF, "Space" => 0x20, "Tab" => 0x09,
            "Insert" => 0x2D, "Delete" => 0x2E, "Home" => 0x24, "End" => 0x23,
            "PageUp" => 0x21, "PageDown" => 0x22, "PrintScreen" => 0x2C, "Pause" => 0x13,
            "ScrollLock" => 0x91, "ArrowUp" => 0x26, "ArrowDown" => 0x28, "ArrowLeft" => 0x25,
            "ArrowRight" => 0x27, "NumpadAdd" => 0x6B, "NumpadSubtract" => 0x6D,
            "NumpadMultiply" => 0x6A, "NumpadDivide" => 0x6F, "NumpadDecimal" => 0x6E,
            _ => return None,
        })
    }

    pub fn label(&self) -> String {
        if self.is_none() {
            return "Not set".into();
        }
        let c = self.code.as_str();
        let key = c
            .strip_prefix("Key")
            .or_else(|| c.strip_prefix("Digit"))
            .map(String::from)
            .or_else(|| c.strip_prefix("Numpad").map(|n| format!("Num {n}")))
            .unwrap_or_else(|| match c {
                "Backquote" => "`".into(), "Minus" => "-".into(), "Equal" => "=".into(),
                "BracketLeft" => "[".into(), "BracketRight" => "]".into(), "Backslash" => "\\".into(),
                "Semicolon" => ";".into(), "Quote" => "'".into(), "Comma" => ",".into(),
                "Period" => ".".into(), "Slash" => "/".into(),
                other => other.replace("Arrow", ""),
            });
        let mut parts = vec![];
        if self.ctrl { parts.push("Ctrl".to_string()); }
        if self.alt { parts.push("Alt".to_string()); }
        if self.shift { parts.push("Shift".to_string()); }
        parts.push(key);
        parts.join("+")
    }
}

/// Which key: the clip key (only while clipping runs) or the record key (always).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Clip = 0,
    Record = 1,
    Screenshot = 2,
    /// Turn clipping on/off (the main switch).
    Master = 3,
    /// Start/stop the buffer.
    Buffer = 4,
    /// Extra clip keys with their own length (0.9.0); armed like Clip.
    Short = 5,
    Long = 6,
}

pub const SLOTS: [Slot; 7] = [Slot::Clip, Slot::Record, Slot::Screenshot, Slot::Master, Slot::Buffer, Slot::Short, Slot::Long];

impl Hotkey {
    /// No key assigned (the optional slots start like this).
    pub fn none() -> Self {
        Self { code: String::new(), shift: false, ctrl: false, alt: false }
    }
    pub fn is_none(&self) -> bool {
        self.code.is_empty()
    }
    /// For pop-ups: how to save a clip with this as the clip key.
    pub fn saves_hint(&self) -> String {
        #[cfg(windows)]
        let works = true;
        #[cfg(not(windows))]
        let works = linux::bound();
        if !works || self.is_none() { crate::i18n::t("Save clip in Clipper or the tray") } else { crate::i18n::tf("{key} saves a clip", &[("key", &self.label())]) }
    }
    /// Default record key: F9 (Alt+F9/F10 are NVIDIA's overlay keys).
    pub fn default_record() -> Self {
        Self { code: "F9".into(), shift: false, ctrl: false, alt: false }
    }
    /// Default screenshot key: F10 (F12 alone is Steam's).
    pub fn default_screenshot() -> Self {
        Self { code: "F10".into(), shift: false, ctrl: false, alt: false }
    }
}

// What the hook compares against (atomics: the hook callback can't lock).
static ARMED: AtomicBool = AtomicBool::new(false);
/// 0 = no key on that slot (no real key has virtual-key code 0).
static VK: [AtomicU32; 7] = [AtomicU32::new(0x46), AtomicU32::new(0x78), AtomicU32::new(0x79), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
/// Required modifiers: bit 0 shift, 1 ctrl, 2 alt.
static MODS: [AtomicU32; 7] = [AtomicU32::new(1), AtomicU32::new(4), AtomicU32::new(4), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

pub fn set_armed(on: bool) {
    ARMED.store(on, Ordering::SeqCst);
}

pub fn apply(slot: Slot, h: &Hotkey) -> Result<(), String> {
    #[cfg(not(windows))]
    if h.is_none() || h.vk().is_some() {
        linux::set(slot, h);
    }
    // No key (removed with a right-click in Settings): the slot never fires.
    if h.is_none() {
        VK[slot as usize].store(0, Ordering::SeqCst);
        return Ok(());
    }
    let vk = h.vk().ok_or_else(|| format!("{} can't be used as a key", h.code))?;
    VK[slot as usize].store(vk, Ordering::SeqCst);
    MODS[slot as usize].store(h.shift as u32 | (h.ctrl as u32) << 1 | (h.alt as u32) << 2, Ordering::SeqCst);
    Ok(())
}

/// Which listener acts on key presses. Only one at a time, so a press can
/// never fire twice: raw input normally; the hook when raw input evidently
/// receives nothing (see `choose_listener`).
const RAW: u8 = 0;
#[cfg_attr(not(windows), allow(dead_code))]
const HOOK: u8 = 1;
#[cfg_attr(not(windows), allow(dead_code))]
static ACTIVE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(RAW);

/// Every few seconds, from what each listener saw in that time (key-downs of
/// any key): raw input that saw keys is working; the hook seeing keys while
/// raw input sees none means raw input is broken on this PC.
#[cfg_attr(not(windows), allow(dead_code))]
fn choose_listener(active: u8, hook_seen: u64, raw_seen: u64) -> u8 {
    if raw_seen > 0 {
        RAW
    } else if hook_seen >= 5 {
        HOOK
    } else {
        active
    }
}

/// Auto-repeat sends key-downs at least this often while a key is held
/// (Windows' longest repeat delay is 1 s). A key-down after a longer silence
/// is a new press, even if its key-up was never seen (Ctrl+Alt+Del, Win+L).
#[cfg_attr(not(windows), allow(dead_code))]
const REPEAT_GAP_MS: u64 = 1_100;

/// Milliseconds on a monotonic clock (the wall clock can jump back).
#[cfg_attr(not(windows), allow(dead_code))]
fn now_ms() -> u64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// Per listener and slot: is the key held, and when did its last key-down
/// (or repeat) come. Returns true for a new press, false for auto-repeat.
#[cfg_attr(not(windows), allow(dead_code))]
struct Held {
    down: [AtomicBool; 7],
    last: [std::sync::atomic::AtomicU64; 7],
}
#[cfg_attr(not(windows), allow(dead_code))]
impl Held {
    const fn new() -> Self {
        use std::sync::atomic::AtomicU64;
        Self {
            down: [const { AtomicBool::new(false) }; 7],
            last: [const { AtomicU64::new(0) }; 7],
        }
    }
    fn key_down(&self, i: usize, now: u64) -> bool {
        let was_down = self.down[i].swap(true, Ordering::SeqCst);
        let prev = self.last[i].swap(now, Ordering::SeqCst);
        !was_down || now.saturating_sub(prev) > REPEAT_GAP_MS
    }
    fn key_up(&self, i: usize) {
        self.down[i].store(false, Ordering::SeqCst);
    }
}

/// The active listener calls this on a new press (not auto-repeat) with the
/// modifiers held at that moment (bit 0 shift, 1 ctrl, 2 alt).
#[cfg_attr(not(windows), allow(dead_code))]
/// Logs nothing itself: the hook callback must stay tiny (a log write during
/// heavy disk load could make Windows skip or remove the hook). The receiving
/// thread logs the press.
fn key_down(vk: u32, mods: u32, via: &'static str) -> Option<(Slot, &'static str)> {
    // Exactly these modifiers: F8 must not fire on Ctrl+F8, and with F8 and
    // Shift+F8 on two slots only one of them fires.
    let slot = SLOTS.into_iter().find(|s| {
        let k = VK[*s as usize].load(Ordering::SeqCst);
        k != 0 && k == vk && MODS[*s as usize].load(Ordering::SeqCst) == mods
    })?;
    if matches!(slot, Slot::Clip | Slot::Short | Slot::Long) && !ARMED.load(Ordering::SeqCst) {
        return None;
    }
    Some((slot, via))
}

/// Two listeners that never block the key (it always reaches the game):
/// - raw input (WM_INPUT to a hidden window): posted, never skipped. Used
///   normally.
/// - a low-level keyboard hook. Windows skips (and after a while silently
///   removes) a hook that doesn't answer fast enough, which happens when a
///   game keeps the CPU busy: short taps got lost. Only used when raw input
///   receives nothing on this PC.
/// Only one acts at a time (`ACTIVE`), so one press is one action.
#[cfg(windows)]
pub fn start(app: tauri::AppHandle) {
    use std::sync::{mpsc, OnceLock};
    use windows::core::w;
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL},
        },
        UI::{
            Input::{
                GetRawInputData, GetRegisteredRawInputDevices, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
                RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD,
                KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
            },
            WindowsAndMessaging::{
                CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW,
                RegisterClassW, SetTimer, SetWindowsHookExW, HC_ACTION, HWND_MESSAGE, KBDLLHOOKSTRUCT, MSG,
                WH_KEYBOARD_LL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WM_KEYDOWN, WM_TIMER, WM_KEYUP,
                WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW,
            },
        },
    };

    static TX: OnceLock<mpsc::Sender<(Slot, &'static str)>> = OnceLock::new();
    fn send(slot: Option<(Slot, &'static str)>) {
        if let (Some(slot), Some(tx)) = (slot, TX.get()) {
            let _ = tx.send(slot);
        }
    }
    fn is_down(msg: u32) -> Option<bool> {
        match msg {
            WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
            WM_KEYUP | WM_SYSKEYUP => Some(false),
            _ => None,
        }
    }

    // ---- low-level hook ----
    static HOOK_HELD: Held = Held::new();
    static RAW_HELD: Held = Held::new();
    // Key-downs (any key) each listener saw since the last check.
    static HOOK_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static RAW_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    // Modifiers as Windows sees them now (for raw input that is right after
    // the key, so a held Shift/Ctrl/Alt is included and can never get stuck).
    fn mods() -> u32 {
        let held = |vk: u16| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
        held(VK_SHIFT.0) as u32 | (held(VK_CONTROL.0) as u32) << 1 | (held(VK_MENU.0) as u32) << 2
    }

    unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            if is_down(wp.0 as u32) == Some(true) {
                HOOK_SEEN.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(i) = VK.iter().position(|v| v.load(Ordering::SeqCst) == k.vkCode) {
                match is_down(wp.0 as u32) {
                    // Auto-repeat sends more key-downs: only a new press counts.
                    Some(true) => {
                        if HOOK_HELD.key_down(i, now_ms()) && ACTIVE.load(Ordering::SeqCst) == HOOK {
                            send(key_down(k.vkCode, mods(), "hook"));
                        }
                    }
                    Some(false) => HOOK_HELD.key_up(i),
                    None => {}
                }
            }
        }
        // Always pass the key on.
        CallNextHookEx(None, code, wp, lp)
    }

    // ---- raw input ----
    // One window per process gets keyboard raw input. Tauri's event loop may
    // register its own window too (device events) and would silently take it
    // over: check now and then, and take it back.
    unsafe fn register(hwnd: HWND) -> windows::core::Result<()> {
        // Keyboard (generic desktop page 1, usage 6), also while another app has focus.
        let dev = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32)
    }
    unsafe fn still_ours(hwnd: HWND) -> bool {
        let mut list = [RAWINPUTDEVICE::default(); 16];
        let mut n = list.len() as u32;
        let got = GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut n, std::mem::size_of::<RAWINPUTDEVICE>() as u32);
        if got == u32::MAX {
            return true; // can't tell: leave it
        }
        list[..got as usize].iter().any(|d| d.usUsagePage == 1 && d.usUsage == 6 && d.hwndTarget == hwnd)
    }
    const CHECK_TIMER: usize = 1;

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_TIMER && wp.0 == CHECK_TIMER {
            let (h, r) = (HOOK_SEEN.swap(0, Ordering::Relaxed), RAW_SEEN.swap(0, Ordering::Relaxed));
            let was = ACTIVE.load(Ordering::SeqCst);
            let now = choose_listener(was, h, r);
            if now != was {
                ACTIVE.store(now, Ordering::SeqCst);
                crate::clog!("{}", if now == HOOK { "raw keyboard input receives no keys: using the keyboard hook" } else { "raw keyboard input works again: using it" });
            }
            if !still_ours(hwnd) {
                match register(hwnd) {
                    Ok(()) => crate::clog!("raw keyboard input was taken over; registered again"),
                    Err(e) => crate::clog!("ERROR raw keyboard input lost and could not register again: {e}"),
                }
            }
            return LRESULT(0);
        }
        if msg == WM_INPUT {
            let mut raw = RAWINPUT::default();
            let mut size = std::mem::size_of::<RAWINPUT>() as u32;
            let got = GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(&mut raw as *mut _ as *mut _),
                &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
            if got != u32::MAX && got > 0 && raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                let kb = raw.data.keyboard;
                let vk = kb.VKey as u32;
                if is_down(kb.Message) == Some(true) {
                    RAW_SEEN.fetch_add(1, Ordering::Relaxed);
                }
                if let (Some(down), Some(i)) = (is_down(kb.Message), VK.iter().position(|v| v.load(Ordering::SeqCst) == vk)) {
                    if !down {
                        RAW_HELD.key_up(i);
                    } else if RAW_HELD.key_down(i, now_ms()) && ACTIVE.load(Ordering::SeqCst) == RAW {
                        send(key_down(vk, mods(), "raw"));
                    }
                }
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    let (tx, rx) = mpsc::channel::<(Slot, &'static str)>();
    let _ = TX.set(tx);

    // The hook needs a thread with a message loop; keep the callback tiny and
    // let it run before the game's threads, so Windows never times it out.
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
            Ok(_) => {
                crate::clog!("keyboard hook installed");
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            }
            Err(e) => crate::clog!("ERROR keyboard hook failed: {e}"),
        }
    });
    std::thread::spawn(|| unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let r = (|| -> windows::core::Result<()> {
            let inst = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("ClipperRawKeys"), ..Default::default() };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_win32());
            }
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("ClipperRawKeys"), w!(""), WINDOW_STYLE(0),
                0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None)?;
            register(hwnd)?;
            SetTimer(Some(hwnd), CHECK_TIMER, 5_000, None);
            Ok(())
        })();
        match r {
            Ok(()) => {
                crate::clog!("raw keyboard input registered");
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            Err(e) => {
                ACTIVE.store(HOOK, Ordering::SeqCst);
                crate::clog!("ERROR raw keyboard input failed: {e}; using the keyboard hook");
            }
        }
    });
    std::thread::spawn(move || {
        for (slot, via) in rx {
            crate::clog!("{slot:?} key pressed ({via})");
            act(&app, slot);
        }
    });
}

/// Do what a key is for.
fn act(app: &tauri::AppHandle, slot: Slot) {
    let app = app.clone();
    match slot {
        Slot::Clip | Slot::Short | Slot::Long => {
            tauri::async_runtime::spawn(async move {
                let _ = crate::save_clip_key(&app, slot).await; // errors are reported inside
            });
        }
        Slot::Screenshot => {
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::take_screenshot(&app).await {
                    crate::report_error_t(&app, "Screenshot: {error}", &[("error", &e)]);
                }
            });
        }
        Slot::Record => {
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::modes::toggle_recording(&app).await {
                    crate::report_error_t(&app, "Recording: {error}", &[("error", &crate::modes::shown(&e))]);
                }
            });
        }
        Slot::Master => {
            tauri::async_runtime::spawn(async move {
                let on = !tauri::Manager::state::<crate::AppState>(&app).user.lock().await.clipping_enabled;
                if let Err(e) = crate::modes::set_clipping_enabled(&app, on).await {
                    crate::report_error_t(&app, "Clipping: {error}", &[("error", &crate::modes::shown(&e))]);
                }
                // The page's switches follow (as after the tray item).
                let _ = tauri::Emitter::emit(&app, "settings-changed", ());
            });
        }
        Slot::Buffer => {
            tauri::async_runtime::spawn(async move {
                let running = tauri::Manager::state::<crate::AppState>(&app).status.lock().await.buffer;
                let r = if running { crate::modes::stop_clipping(&app).await } else { crate::modes::start_clipping(&app).await };
                if let Err(e) = r {
                    crate::report_error_t(&app, "Clipping: {error}", &[("error", &crate::modes::shown(&e))]);
                }
            });
        }
    }
}

#[cfg(not(windows))]
pub use linux::start;

/// Hyprland listens for us: Clipper binds its keys in the running Hyprland (never in the user's
/// config) as `non_consuming`, so the game gets them too. A press sends `custom>>clipper,<slot>`
/// over Hyprland's event socket. Keys go by their place on the keyboard, as on Windows.
#[cfg(not(windows))]
mod linux {
    use super::*;
    use std::{io::{BufRead, BufReader}, os::unix::net::UnixStream, process::Command, sync::Mutex, time::Duration};

    static KEYS: Mutex<[Option<Hotkey>; 7]> = Mutex::new([const { None }; 7]);
    /// Hyprland has our keys.
    static BOUND: AtomicBool = AtomicBool::new(false);
    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn bound() -> bool {
        BOUND.load(Ordering::SeqCst)
    }

    pub fn set(slot: Slot, h: &Hotkey) {
        KEYS.lock().unwrap()[slot as usize] = (!h.is_none()).then(|| h.clone());
        if STARTED.load(Ordering::SeqCst) {
            std::thread::spawn(|| bind(false));
        }
    }

    /// The key's code in Hyprland (evdev + 8).
    pub(super) fn keycode(code: &str) -> Option<u32> {
        const ROWS: [(u32, &str); 4] = [(10, "1234567890"), (24, "QWERTYUIOP"), (38, "ASDFGHJKL"), (52, "ZXCVBNM")];
        if let Some(c) = code.strip_prefix("Key").or_else(|| code.strip_prefix("Digit")) {
            return ROWS.iter().find_map(|(first, row)| row.find(c).map(|i| first + i as u32));
        }
        if let Some(n) = code.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            return match n { 1..=10 => Some(66 + n), 11..=12 => Some(84 + n), 13..=24 => Some(178 + n), _ => None };
        }
        Some(match code {
            "Backquote" => 49, "Minus" => 20, "Equal" => 21, "BracketLeft" => 34, "BracketRight" => 35, "Backslash" => 51,
            "Semicolon" => 47, "Quote" => 48, "Comma" => 59, "Period" => 60, "Slash" => 61, "Space" => 65, "Tab" => 23,
            "Insert" => 118, "Delete" => 119, "Home" => 110, "End" => 115, "PageUp" => 112, "PageDown" => 117,
            "PrintScreen" => 107, "Pause" => 127, "ScrollLock" => 78, "ArrowUp" => 111, "ArrowDown" => 116, "ArrowLeft" => 113, "ArrowRight" => 114,
            "Numpad7" => 79, "Numpad8" => 80, "Numpad9" => 81, "NumpadSubtract" => 82, "Numpad4" => 83, "Numpad5" => 84, "Numpad6" => 85,
            "NumpadAdd" => 86, "Numpad1" => 87, "Numpad2" => 88, "Numpad3" => 89, "Numpad0" => 90, "NumpadDecimal" => 91,
            "NumpadMultiply" => 63, "NumpadDivide" => 106,
            _ => return None,
        })
    }

    pub(super) fn lua(keys: &[(Slot, Hotkey)]) -> String {
        let binds: Vec<String> = keys.iter().filter_map(|(slot, h)| {
            let mods: String = [(h.ctrl, "CTRL + "), (h.alt, "ALT + "), (h.shift, "SHIFT + ")].iter().filter(|m| m.0).map(|m| m.1).collect();
            Some(format!("hl.bind(\"{mods}code:{}\", hl.dsp.event(\"clipper,{slot:?}\"), {{ non_consuming = true, dont_inhibit = true, submap_universal = true, desc = \"Clipper: {slot:?}\" }})", keycode(&h.code)?))
        }).collect();
        // After a reload of the config the old binds are gone already: removing them may fail.
        format!("for _, b in ipairs(__clipper_keys or {{}}) do pcall(function() b:remove() end) end __clipper_keys = {{ {} }}", binds.join(", "))
    }

    fn eval(code: &str) -> Result<(), String> {
        let out = Command::new("hyprctl").args(["eval", code]).output().map_err(|e| format!("hyprctl: {e}"))?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && said == "ok" { Ok(()) } else { Err(said) }
    }

    /// `again`: also when nothing changed (Hyprland forgets the keys when its config reloads).
    fn bind(again: bool) {
        static LAST: Mutex<String> = Mutex::new(String::new());
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<_> = SLOTS.into_iter().filter_map(|s| Some((s, KEYS.lock().unwrap()[s as usize].clone()?))).collect();
        let code = lua(&keys);
        if !again && bound() && *last == code {
            return;
        }
        match eval(&code) {
            Ok(()) => {
                *last = code;
                BOUND.store(true, Ordering::SeqCst);
                crate::log::once("keys", &format!("keys: {} in Hyprland", keys.len())); // again after every reload of its config
            }
            Err(e) => {
                BOUND.store(false, Ordering::SeqCst);
                crate::log::clear("keys");
                crate::clog!("ERROR keys: Hyprland does not take them: {e}");
            }
        }
    }

    pub fn unbind() {
        if BOUND.swap(false, Ordering::SeqCst) {
            let _ = eval(&lua(&[]));
        }
    }

    pub fn start(app: tauri::AppHandle) {
        // A test copy next to the real Clipper must not take its keys.
        if std::env::var_os("CLIPPER_DATA_DIR").is_some() && std::env::var_os("CLIPPER_DEV_KEYS").is_none() {
            return;
        }
        let (Ok(run), Ok(sig)) = (std::env::var("XDG_RUNTIME_DIR"), std::env::var("HYPRLAND_INSTANCE_SIGNATURE")) else {
            crate::clog!("keys: only with Hyprland; `clipper --save` works for a key of the desktop");
            return;
        };
        STARTED.store(true, Ordering::SeqCst);
        std::thread::spawn(move || loop {
            if let Ok(s) = UnixStream::connect(format!("{run}/hypr/{sig}/.socket2.sock")) {
                bind(true);
                for line in BufReader::new(s).split(b'\n').map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line);
                    if line.starts_with("configreloaded") {
                        bind(true);
                    } else if let Some(name) = line.strip_prefix("custom>>clipper,") {
                        let Some(slot) = SLOTS.into_iter().find(|s| format!("{s:?}") == name) else { continue };
                        if !matches!(slot, Slot::Clip | Slot::Short | Slot::Long) || ARMED.load(Ordering::SeqCst) {
                            crate::clog!("{slot:?} key pressed");
                            act(&app, slot);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        });
    }
}
#[cfg(not(windows))]
pub use linux::unbind;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        let h = Hotkey::default();
        assert_eq!((h.vk(), h.label().as_str()), (Some(0x77), "F8"));
        let f8 = Hotkey { code: "F8".into(), shift: false, ctrl: false, alt: false };
        assert_eq!((f8.vk(), f8.label().as_str()), (Some(0x77), "F8"));
        let c = Hotkey { code: "Digit3".into(), shift: false, ctrl: true, alt: true };
        assert_eq!((c.vk(), c.label().as_str()), (Some(0x33), "Ctrl+Alt+3"));
        assert_eq!(Hotkey { code: "ShiftLeft".into(), ..h.clone() }.vk(), None);
        assert_eq!(Hotkey { code: "Fn".into(), ..h }.vk(), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn hyprland_keys() {
        // Every key Settings accepts has a place on the keyboard.
        for c in ["KeyA", "KeyM", "Digit1", "Digit0", "F8", "F10", "F11", "F24", "Numpad0", "NumpadDivide", "PrintScreen", "Backquote"] {
            assert!(Hotkey { code: c.into(), ..Hotkey::none() }.vk().is_some() && linux::keycode(c).is_some(), "{c}");
        }
        assert_eq!([linux::keycode("F8"), linux::keycode("F11"), linux::keycode("KeyP"), linux::keycode("F13")], [Some(74), Some(95), Some(33), Some(191)]);
        let lua = linux::lua(&[(Slot::Clip, Hotkey { code: "F8".into(), shift: true, ctrl: true, alt: false })]);
        assert!(lua.contains("hl.bind(\"CTRL + SHIFT + code:74\", hl.dsp.event(\"clipper,Clip\")"), "{lua}");
    }

    #[test]
    fn key_matching() {
        apply(Slot::Screenshot, &Hotkey { code: "F7".into(), shift: false, ctrl: false, alt: false }).unwrap();
        assert_eq!(key_down(0x76, 1, "test"), None, "Shift+F7 is not F7");
        assert_eq!(key_down(0x76, 0, "test"), Some((Slot::Screenshot, "test")));
    }

    #[test]
    fn listener_choice() {
        assert_eq!(choose_listener(RAW, 30, 30), RAW, "both work: raw");
        assert_eq!(choose_listener(RAW, 30, 0), HOOK, "raw gets nothing: hook");
        assert_eq!(choose_listener(HOOK, 30, 2), RAW, "raw is back");
        assert_eq!(choose_listener(RAW, 2, 0), RAW, "too few keys to tell");
        assert_eq!(choose_listener(HOOK, 0, 0), HOOK, "idle: keep");
    }

    #[test]
    fn repeat_and_lost_key_up() {
        let h = Held::new();
        assert!(h.key_down(0, 100));
        assert!(!h.key_down(0, 600), "auto-repeat");
        assert!(!h.key_down(0, 640));
        h.key_up(0);
        assert!(h.key_down(0, 900));
        // key-up never arrived (Win+L): a press after a silence still counts
        assert!(h.key_down(0, 5000));
    }
}
