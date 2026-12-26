//! Clipper's OBS muted in the Windows volume mixer (issue #14): Windows then
//! also silences what that OBS records with WASAPI loopback (game, Discord,
//! apps), so every clip has only the microphone. Windows remembers the mute per
//! program, so restarting doesn't help, and other tools that mute "obs64" (a
//! Stream Deck plugin, the mixer's OBS slider) hit Clipper's OBS too.
//! Every 20 s Clipper looks at the sessions of its own OBS (by process id) on
//! every active output device and turns the sound back on when it is muted or
//! at (almost) 0 %, with a pop-up saying so.
//! The same check names those sessions "Clipper" with Clipper's icon, so the
//! mixer tells Clipper's recorder apart from a normal OBS ("OBS Studio"), and
//! `run_page` does the same for the sound of Clipper's own page.
#![cfg_attr(not(windows), allow(dead_code))] // OBS and Windows only

use crate::clog;
use tauri::{AppHandle, Manager};

/// What the mixer showed for Clipper's OBS.
#[derive(Clone, Debug, PartialEq)]
pub struct Mixer {
    /// Sessions of this OBS found on the active output devices.
    pub sessions: usize,
    pub muted: bool,
    /// Lowest session volume, 0.0–1.0.
    pub volume: f32,
}

/// What the volume mixer calls Clipper's OBS (instead of "OBS Studio").
#[cfg_attr(not(windows), allow(dead_code))]
pub const NAME: &str = "Clipper";
/// Whether the last naming attempt worked (logged once, for a report).
static NAMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The volume below which Clipper counts OBS as silenced (and puts it back to 100 %).
pub const SILENT: f32 = 0.05;

impl Mixer {
    pub fn silenced(&self) -> bool {
        self.sessions > 0 && (self.muted || self.volume < SILENT)
    }
    /// One line for the log and the report's Audio check.
    pub fn line(&self) -> String {
        if self.sessions == 0 {
            return "no sound session yet".into();
        }
        format!("{}, {:.0}%", if self.muted { "muted" } else { "not muted" }, self.volume * 100.0)
    }
}

/// The last check, for the report ("Clipper's OBS in the Windows mixer: …").
static LAST: std::sync::Mutex<Option<(Mixer, bool)>> = std::sync::Mutex::new(None);

pub fn report_line() -> String {
    match &*LAST.lock().unwrap() {
        None => "Clipper's OBS in the Windows mixer: not checked yet".into(),
        Some((m, fixed)) => format!("Clipper's OBS in the Windows mixer: {}{}", m.line(), if *fixed { " (Clipper turned it back on)" } else { "" }),
    }
}

/// Every live sound session on the active output devices, with its process id.
#[cfg(windows)]
fn each_session(mut f: impl FnMut(&windows::Win32::Media::Audio::IAudioSessionControl2, u32)) {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = (|| -> windows::core::Result<()> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for d in 0..devices.GetCount()? {
                let Ok(dev) = devices.Item(d) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(c) = list.GetSession(i) else { continue };
                    if c.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                        continue;
                    }
                    let Ok(c2) = c.cast::<IAudioSessionControl2>() else { continue };
                    if let Ok(pid) = c2.GetProcessId() {
                        f(&c2, pid);
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            clog!("mixer check: {e}");
        }
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

/// Calls a session "Clipper", with Clipper's icon. Named once: a session that is opened later is
/// named at the next check. False when Windows refused.
#[cfg(windows)]
fn name_session(c: &windows::Win32::Media::Audio::IAudioSessionControl2) -> bool {
    unsafe {
        if shown_name(c).as_deref() == Some(NAME) {
            return true;
        }
        let named = c.SetDisplayName(&windows::core::HSTRING::from(NAME), std::ptr::null()).is_ok();
        // "<exe>,0": the first icon in Clipper's own exe.
        if let Ok(exe) = std::env::current_exe() {
            let _ = c.SetIconPath(&windows::core::HSTRING::from(format!("{},0", exe.display())), std::ptr::null());
        }
        named
    }
}

#[cfg(windows)]
fn shown_name(c: &windows::Win32::Media::Audio::IAudioSessionControl2) -> Option<String> {
    unsafe {
        c.GetDisplayName().ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    }
}

/// The page's own sound (playing a clip, the editor) comes from a WebView2 process, so the mixer
/// calls it "Microsoft Edge WebView2". Only the ones that Clipper started: other programs use
/// WebView2 too. Returns how many were renamed now.
#[cfg(windows)]
pub fn name_page() -> usize {
    let mut n = 0;
    let mut sys = None;
    each_session(|c, pid| {
        if pid == 0 || shown_name(c).as_deref() == Some(NAME) {
            return;
        }
        let sys = sys.get_or_insert_with(|| {
            let mut s = sysinfo::System::new();
            s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
            s
        });
        let of = |p: u32| {
            let p = sys.process(sysinfo::Pid::from_u32(p))?;
            Some((p.name().to_string_lossy().to_lowercase(), p.parent()?.as_u32()))
        };
        if page_process(pid, std::process::id(), of) && name_session(c) {
            n += 1;
        }
    });
    n
}

#[cfg(not(windows))]
pub fn name_page() -> usize {
    0
}

/// Whether `pid` is a WebView2 process of the program `own`. `of`: a process's name and its parent.
fn page_process(mut pid: u32, own: u32, of: impl Fn(u32) -> Option<(String, u32)>) -> bool {
    for _ in 0..4 {
        match of(pid) {
            Some((name, parent)) if name == "msedgewebview2.exe" => {
                if parent == own {
                    return true;
                }
                pid = parent;
            }
            _ => return false,
        }
    }
    false
}

/// Names the page's sound: soon after it starts while the window is open, else now and then.
pub async fn run_page(app: AppHandle) {
    if !cfg!(windows) {
        return;
    }
    let mut said = false;
    loop {
        let open = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
        tokio::time::sleep(std::time::Duration::from_secs(if open { 2 } else { 15 })).await;
        let n = tokio::task::spawn_blocking(name_page).await.unwrap_or(0);
        if n > 0 && !said {
            said = true;
            clog!("mixer: the page's sound is called Clipper now");
        }
    }
}

/// Reads (and with `fix`, undoes) the mute/volume of every session of `pid`.
/// Returns the state as found, and whether anything was changed.
#[cfg(windows)]
pub fn check(pid: u32, fix: bool) -> (Mixer, bool) {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::ISimpleAudioVolume;
    let mut m = Mixer { sessions: 0, muted: false, volume: 1.0 };
    let mut changed = false;
    each_session(|c, p| {
        if p != pid {
            return;
        }
        if fix {
            NAMED.store(name_session(c), std::sync::atomic::Ordering::Relaxed);
        }
        let Ok(vol) = c.cast::<ISimpleAudioVolume>() else { return };
        unsafe {
            m.sessions += 1;
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let level = vol.GetMasterVolume().unwrap_or(1.0);
            m.muted |= muted;
            m.volume = m.volume.min(level);
            if fix && muted && vol.SetMute(false, std::ptr::null()).is_ok() {
                changed = true;
            }
            if fix && level < SILENT && vol.SetMasterVolume(1.0, std::ptr::null()).is_ok() {
                changed = true;
            }
        }
    });
    (m, changed)
}

#[cfg(not(windows))]
pub fn check(_pid: u32, _fix: bool) -> (Mixer, bool) {
    (Mixer { sessions: 0, muted: false, volume: 1.0 }, false)
}

/// Whether the microphone the user picked is there (OBS's device id is the Windows
/// endpoint id). "default" always is. Only a device Windows reports as not active
/// (unplugged, disabled) or unknown counts as gone: another failure is no reason to warn.
#[cfg(windows)]
pub fn input_present(id: &str) -> bool {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    const NOT_FOUND: windows::core::HRESULT = windows::core::HRESULT(0x8007_0490_u32 as i32);
    if id.is_empty() || id == "default" {
        return true;
    }
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = (|| -> windows::core::Result<bool> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDevice(&windows::core::HSTRING::from(id))?;
            Ok(dev.GetState()? == DEVICE_STATE_ACTIVE)
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        match r {
            Ok(there) => there,
            Err(e) => e.code() != NOT_FOUND,
        }
    }
}

#[cfg(not(windows))]
pub fn input_present(id: &str) -> bool {
    // Development: CLIPPER_DEV_MIC_MISSING=1 plays a missing microphone.
    if std::env::var_os("CLIPPER_DEV_MIC_MISSING").is_some() {
        return false;
    }
    if id.is_empty() || id == "default" {
        return true;
    }
    match std::process::Command::new("pactl").args(["list", "short", "sources"]).output() {
        Ok(o) if o.status.success() => listed(&String::from_utf8_lossy(&o.stdout), id),
        _ => true, // can't tell: no reason to warn
    }
}

/// `pactl list short`: "<number>\t<name>\t…" per line.
#[cfg(not(windows))]
fn listed(list: &str, name: &str) -> bool {
    list.lines().any(|l| l.split('\t').nth(1) == Some(name))
}

/// Every 3 s: is the chosen microphone plugged in? The page and the bottom bar show
/// it (`Status::mic_missing`), and a pop-up says so once each time it goes missing.
pub async fn watch_mic(app: AppHandle) {
    let mut missing = false;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let (on, id) = {
            let st = app.state::<crate::AppState>();
            let u = st.user.lock().await;
            (u.audio.mic_enabled && !crate::editor_mode::on(), u.audio.mic_device.clone())
        };
        let dev = id.clone();
        let gone = on && !tokio::task::spawn_blocking(move || input_present(&dev)).await.unwrap_or(true);
        if gone == missing {
            continue;
        }
        missing = gone;
        clog!("microphone {}: {id}", if gone { "not found" } else { "back (or not used)" });
        crate::set_status(&app, |s| s.mic_missing = gone).await;
        if gone {
            crate::notify::info(&app, crate::i18n::k("Microphone not found"), crate::i18n::t("Choose another one in Clipper."));
        }
    }
}

/// Checks every 20 s while OBS runs (the first check 20 s after Clipper starts).
pub async fn run(app: AppHandle) {
    if !cfg!(windows) {
        return;
    }
    let mut last_line = String::new();
    // Something that keeps muting OBS (a Stream Deck button) mustn't bring a pop-up every 20 s:
    // the sound is always turned back on, the pop-up shows at most every 10 minutes.
    let mut last_notice: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let Some(pid) = app.state::<crate::AppState>().obs.pid() else { continue };
        let Ok((m, fixed)) = tokio::task::spawn_blocking(move || check(pid, true)).await else { continue };
        let line = format!("{}{}", m.line(), if m.sessions > 0 && !NAMED.load(std::sync::atomic::Ordering::Relaxed) { ", not renamed" } else { "" });
        if fixed {
            clog!("mixer: Clipper's OBS was {line} in the Windows volume mixer; turned its sound back on");
            if last_notice.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(600)) {
                last_notice = Some(std::time::Instant::now());
                crate::notify::info(&app, crate::i18n::k("Clipper was muted in Windows"),
                    crate::i18n::t("The volume mixer had muted Clipper's recorder, so clips had no game or Discord sound. It's back on."));
            }
        } else if line != last_line {
            clog!("mixer: Clipper's OBS in the Windows volume mixer: {line}");
        }
        last_line = line;
        *LAST.lock().unwrap() = Some((m, fixed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn finds_a_source() {
        let l = "52\talsa_input.usb-mic\tPipeWire\ts32le\tRUNNING\n53\tout.monitor\tPipeWire\n";
        assert!(super::listed(l, "alsa_input.usb-mic") && super::listed(l, "out.monitor"));
        assert!(!super::listed(l, "alsa_input.usb"));
    }

    #[test]
    fn only_clippers_own_page() {
        let of = |p| [(7, "msedgewebview2.exe", 6), (6, "msedgewebview2.exe", 5), (9, "msedgewebview2.exe", 8), (8, "msedgewebview2.exe", 4), (3, "obs64.exe", 5)]
            .iter().find(|x| x.0 == p).map(|x| (x.1.to_string(), x.2));
        assert!(page_process(7, 5, of) && page_process(6, 5, of));
        assert!(!page_process(9, 5, of), "another program's page");
        assert!(!page_process(3, 5, of) && !page_process(1, 5, of));
    }

    #[test]
    fn silenced_when_muted_or_near_zero() {
        let m = |sessions, muted, volume| Mixer { sessions, muted, volume };
        assert!(m(1, true, 1.0).silenced());
        assert!(m(2, false, 0.01).silenced());
        assert!(!m(1, false, 0.5).silenced());
        assert!(!m(0, true, 0.0).silenced(), "no session: nothing known");
        assert_eq!(m(1, true, 1.0).line(), "muted, 100%");
        assert_eq!(m(0, false, 1.0).line(), "no sound session yet");
    }
}
