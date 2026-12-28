//! Windows is shutting down, restarting or signing out. From then on Windows refuses new
//! programs: each one shows "Application Error (0xc0000142)" on the shutdown screen. So
//! nothing may be started any more, and an OBS that Windows closed is no crash.

use std::sync::atomic::{AtomicBool, Ordering};

/// Between WM_QUERYENDSESSION and a cancelled shutdown (WM_ENDSESSION, FALSE).
static ASKED: AtomicBool = AtomicBool::new(false);

/// Windows closed the program because the session ends: DBG_TERMINATE_PROCESS (it was
/// running) or STATUS_DLL_INIT_FAILED_LOGOFF (it was just starting). Not 0xc0000142: that
/// one also has other causes, so it only counts while `ending()`.
pub fn closed_by_windows(code: Option<i32>) -> bool {
    matches!(code.map(|c| c as u32), Some(0x4001_0004 | 0xc000_026b))
}

/// OBS was closed by the end of the session (see `closed_by_windows`).
#[derive(Debug)]
pub struct Closed(pub String);

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Closed {}

/// Don't start any program now. Windows closes programs one by one, so OBS can be gone
/// before Clipper is asked: its own "shutting down" state counts too.
pub fn ending() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    ASKED.load(Ordering::SeqCst) || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Windows shows a screen of its own: "Closing apps and shutting down" while another program
/// holds the shutdown up (also the lock screen and admin prompts). Clipper may not be asked
/// yet and `ending()` can still say no, so an OBS closed by Windows waits for this too.
pub fn secure_screen() -> bool {
    use windows::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP};
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => { let _ = CloseDesktop(d); false }
            Err(_) => true,
        }
    }
}

/// Listen for the end of the session, with a hidden window of its own: tao ignores
/// WM_QUERYENDSESSION, and a message-only window (hotkey.rs) never gets it.
pub fn watch() {
    use windows::{
        core::w,
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, MSG,
                WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    };
    /// Only this program has to close (an installer that replaces its files), not Windows.
    const ENDSESSION_CLOSEAPP: isize = 1;

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_QUERYENDSESSION => {
                if lp.0 & ENDSESSION_CLOSEAPP == 0 {
                    ASKED.store(true, Ordering::SeqCst);
                    crate::clog!("Windows is shutting down or signing out");
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                if wp.0 == 0 && ASKED.swap(false, Ordering::SeqCst) {
                    crate::clog!("the shutdown was cancelled");
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    std::thread::spawn(|| unsafe {
        let made = (|| -> windows::core::Result<()> {
            let inst = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("ClipperSessionEnd"), ..Default::default() };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_win32());
            }
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("ClipperSessionEnd"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
            Ok(())
        })();
        if let Err(e) = made {
            crate::clog!("ERROR can't listen for Windows shutting down: {e}");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::closed_by_windows;

    #[test]
    fn only_the_end_of_the_session_counts() {
        assert!(closed_by_windows(Some(1073807364))); // as in the tester's log
        assert!(closed_by_windows(Some(0xc000_026b_u32 as i32)));
        // A normal exit, taskkill /F, a crash, a failed start, no code.
        for code in [Some(0), Some(1), Some(0xc000_0005_u32 as i32), Some(0xc000_0142_u32 as i32), None] {
            assert!(!closed_by_windows(code), "{code:?}");
        }
    }
}
