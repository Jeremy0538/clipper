//! Clipper's OBS muted in the Windows volume mixer (issue #14): Windows then
//! also silences what that OBS records with WASAPI loopback (game, Discord,
//! apps), so every clip has only the microphone. Windows remembers the mute per
//! program, so restarting doesn't help, and other tools that mute "obs64" (a
//! Stream Deck plugin, the mixer's OBS slider) hit Clipper's OBS too.
//! Every 20 s Clipper looks at the sessions of its own OBS (by process id) on
//! every active output device and turns the sound back on when it is muted or
//! at (almost) 0 %, with a pop-up saying so.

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
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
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

/// Checks every 20 s while OBS runs (the first check 20 s after Clipper starts).
pub async fn run(app: AppHandle) {
    let mut last_line = String::new();
    // Something that keeps muting OBS (a Stream Deck button) mustn't bring a pop-up every 20 s:
    // the sound is always turned back on, the pop-up shows at most every 10 minutes.
    let mut last_notice: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let Some(pid) = app.state::<crate::AppState>().obs.pid() else { continue };
        let Ok((m, fixed)) = tokio::task::spawn_blocking(move || check(pid, true)).await else { continue };
        let line = m.line();
        if fixed {
            clog!("mixer: Clipper's OBS was {line} in the Windows volume mixer; turned its sound back on");
            if last_notice.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(600)) {
                last_notice = Some(std::time::Instant::now());
                crate::notify::info(&app, "Clipper was muted in Windows",
                    "The volume mixer had muted Clipper's recorder, so clips had no game or Discord sound. It's back on.");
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
