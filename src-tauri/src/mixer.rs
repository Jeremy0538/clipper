//! Clipper's OBS muted in the Windows volume mixer (issue #14): Windows then
//! also silences what that OBS records with WASAPI loopback (game, Discord,
//! apps), so every clip has only the microphone. Windows remembers the mute per
//! program, so restarting doesn't help, and other tools that mute "obs64" (a
//! Stream Deck plugin, the mixer's OBS slider) hit Clipper's OBS too.
//! Every 20 s Clipper looks at the sessions of its own OBS (by process id) on
//! every active output device and turns the sound back on when it is muted or
//! at (almost) 0 %, with a pop-up saying so.
//! The same check names those sessions "Clipper" with Clipper's icon, so the
//! mixer tells Clipper's recorder apart from a normal OBS ("OBS Studio").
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

/// Reads (and with `fix`, undoes) the mute/volume of every session of `pid`.
/// Returns the state as found, and whether anything was changed.
#[cfg(windows)]
pub fn check(pid: u32, fix: bool) -> (Mixer, bool) {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
    let name = windows::core::HSTRING::from(NAME);
    // "<exe>,0": the first icon in Clipper's own exe.
    let icon = std::env::current_exe().ok().map(|e| windows::core::HSTRING::from(format!("{},0", e.display())));
    let mut m = Mixer { sessions: 0, muted: false, volume: 1.0 };
    let mut changed = false;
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
                    if c2.GetProcessId().ok() != Some(pid) {
                        continue;
                    }
                    if fix {
                        // Named once per session; a session OBS opens later is named at the next check.
                        let shown = c.GetDisplayName().ok().map(|p| {
                            let s = p.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(p.0 as *const _));
                            s
                        });
                        if shown.as_deref() == Some(NAME) {
                            NAMED.store(true, std::sync::atomic::Ordering::Relaxed);
                        } else {
                            let named = c.SetDisplayName(&name, std::ptr::null()).is_ok();
                            if let Some(icon) = &icon {
                                let _ = c.SetIconPath(icon, std::ptr::null());
                            }
                            NAMED.store(named, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    let Ok(vol) = c.cast::<ISimpleAudioVolume>() else { continue };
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
