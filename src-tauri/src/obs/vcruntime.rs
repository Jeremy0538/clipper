#![cfg_attr(not(windows), allow(dead_code))]
//! OBS 32 refuses to start when the Microsoft Visual C++ Runtime is older than
//! 14.40: it shows its own "Outdated Visual C++ Runtime" dialog (visible, even
//! though Clipper hides OBS) and exits, and Clipper retried that forever. Many PCs
//! have an older runtime (a driver or game installed 14.3x), and the portable OBS
//! doesn't bring its own. So Clipper checks the same DLL first and, when needed,
//! installs Microsoft's runtime (one Windows admin prompt).

use anyhow::{bail, Context, Result};
use std::path::Path;

/// OBS checks `minor >= 40` of msvcp140.dll (frontend/obs-main.cpp, vc_runtime_outdated).
pub const MIN_MINOR: u16 = 40;
/// Microsoft's permanent link to the latest x64 runtime installer.
pub const URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

/// File version of a DLL: (major, minor, build, revision).
pub type Version = (u16, u16, u16, u16);

pub fn too_old(v: Option<Version>) -> bool {
    v.is_none_or(|v| v.1 < MIN_MINOR)
}

pub fn show(v: Option<Version>) -> String {
    v.map(|v| format!("{}.{}.{}", v.0, v.1, v.2)).unwrap_or_else(|| "none".into())
}

/// What the installer's exit code means (WiX Burn bundle).
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Installed,
    /// Installed, but files in use are only replaced after a Windows restart.
    NeedsRestart,
    Failed(String),
}

pub fn outcome(code: u32) -> Outcome {
    match code {
        0 => Outcome::Installed,
        // 1638: this or a newer version is already installed.
        1638 => Outcome::Installed,
        3010 | 1641 => Outcome::NeedsRestart,
        1602 => Outcome::Failed("the installation was cancelled".into()),
        1618 => Outcome::Failed("another installation is running; try again when it is done".into()),
        c => Outcome::Failed(format!("the installer stopped with code {c}")),
    }
}

/// Version of msvcp140.dll in System32, the copy OBS loads (its own folder has none).
#[cfg(windows)]
pub fn installed() -> Option<Version> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    unsafe {
        let mut dir = [0u16; 260];
        let n = GetSystemDirectoryW(Some(&mut dir)) as usize;
        if n == 0 || n >= dir.len() {
            return None;
        }
        let path = format!("{}\\msvcp140.dll", String::from_utf16_lossy(&dir[..n]));
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, buf.as_mut_ptr().cast()).ok()?;
        let mut info: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(buf.as_ptr().cast(), windows::core::w!("\\"), &mut info, &mut len).as_bool() || info.is_null() {
            return None;
        }
        let f = &*(info as *const VS_FIXEDFILEINFO);
        Some(((f.dwFileVersionMS >> 16) as u16, f.dwFileVersionMS as u16, (f.dwFileVersionLS >> 16) as u16, f.dwFileVersionLS as u16))
    }
}

#[cfg(not(windows))]
pub fn installed() -> Option<Version> {
    Some((14, 44, 0, 0))
}

/// Download Microsoft's installer into `dir`, check it is signed by Microsoft, and
/// run it silently with a Windows admin prompt. Blocks until it is done.
pub async fn install(dir: &Path) -> Result<Outcome> {
    let exe = dir.join("vc_redist.x64.exe");
    let client = reqwest::Client::builder()
        .user_agent(concat!("Clipper/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(30))
        .build()?;
    let resp = client.get(URL).send().await?.error_for_status()?;
    let host = resp.url().host_str().unwrap_or_default().to_ascii_lowercase();
    if !(host == "microsoft.com" || host.ends_with(".microsoft.com")) {
        bail!("the download came from {host}, not from Microsoft");
    }
    let bytes = resp.bytes().await.context("downloading the runtime")?;
    std::fs::write(&exe, &bytes)?;
    let e = exe.clone();
    let result = tokio::task::spawn_blocking(move || run_signed(&e)).await?;
    let _ = std::fs::remove_file(&exe);
    result
}

#[cfg(windows)]
fn run_signed(exe: &Path) -> Result<Outcome> {
    // Lock the file from the signature check until Windows has started it: shared
    // for reading only, so nothing can rewrite, rename or delete it in between
    // (the data folder is writable by any program of this user). Starting it still
    // works: Windows only reads the file.
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(exe)?;
    let signer = win::microsoft_signer(exe)?;
    if signer != "Microsoft Corporation" {
        bail!("the installer is signed by \"{signer}\", not by Microsoft");
    }
    win::run_elevated(exe, "/install /quiet /norestart")
}

#[cfg(not(windows))]
fn run_signed(_exe: &Path) -> Result<Outcome> {
    bail!("only on Windows")
}

#[cfg(windows)]
mod win {
    use super::{outcome, Outcome};
    use anyhow::{bail, Result};
    use std::path::Path;
    use windows::core::{PCWSTR, w};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
    use windows::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE};
    use windows::Win32::Security::WinTrust::*;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect()
    }

    /// Verifies the file's Authenticode signature and returns the signer's name.
    pub fn microsoft_signer(exe: &Path) -> Result<String> {
        let path = wide(exe);
        unsafe {
            let mut file = WINTRUST_FILE_INFO {
                cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
                pcwszFilePath: PCWSTR(path.as_ptr()),
                ..Default::default()
            };
            let mut data = WINTRUST_DATA {
                cbStruct: size_of::<WINTRUST_DATA>() as u32,
                dwUIChoice: WTD_UI_NONE,
                // It runs as admin: a revoked certificate must fail.
                fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
                dwUnionChoice: WTD_CHOICE_FILE,
                Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
                dwStateAction: WTD_STATEACTION_VERIFY,
                dwProvFlags: WTD_REVOCATION_CHECK_CHAIN,
                ..Default::default()
            };
            let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
            let status = WinVerifyTrust(HWND(-1isize as _), &mut action, (&mut data as *mut WINTRUST_DATA).cast());
            let name = (|| {
                if status != 0 {
                    bail!("the installer's signature is not valid (0x{:08x})", status as u32);
                }
                let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
                let signer = WTHelperGetProvSignerFromChain(prov, 0, false, 0);
                if signer.is_null() || (*signer).pasCertChain.is_null() || (*signer).csCertChain == 0 {
                    bail!("the installer has no signer");
                }
                let cert = (*(*signer).pasCertChain).pCert;
                let mut buf = [0u16; 256];
                let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut buf)) as usize;
                Ok(String::from_utf16_lossy(&buf[..n.saturating_sub(1)]))
            })();
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(HWND(-1isize as _), &mut action, (&mut data as *mut WINTRUST_DATA).cast());
            name
        }
    }

    /// Runs `exe` through the "runas" verb (Windows admin prompt) and waits.
    pub fn run_elevated(exe: &Path, args: &str) -> Result<Outcome> {
        let file = wide(exe);
        let params: Vec<u16> = args.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let mut info = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
                lpVerb: w!("runas"),
                lpFile: PCWSTR(file.as_ptr()),
                lpParameters: PCWSTR(params.as_ptr()),
                nShow: SW_HIDE.0,
                ..Default::default()
            };
            if let Err(e) = ShellExecuteExW(&mut info) {
                if e.code() == ERROR_CANCELLED.to_hresult() {
                    return Ok(Outcome::Failed(crate::i18n::t("Windows asked for permission and it was declined")));
                }
                bail!("could not start the installer: {e}");
            }
            if info.hProcess.is_invalid() {
                bail!("the installer did not start");
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0u32;
            let got = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            got?;
            Ok(outcome(code))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_check_matches_obs() {
        assert!(too_old(None));
        assert!(too_old(Some((14, 38, 33135, 0))));
        assert!(!too_old(Some((14, 40, 33810, 0))));
        assert!(!too_old(Some((14, 44, 35211, 0))));
        assert_eq!(show(Some((14, 38, 33135, 0))), "14.38.33135");
        assert_eq!(show(None), "none");
    }

    #[test]
    fn installer_exit_codes() {
        assert_eq!(outcome(0), Outcome::Installed);
        assert_eq!(outcome(1638), Outcome::Installed);
        assert_eq!(outcome(3010), Outcome::NeedsRestart);
        assert!(matches!(outcome(1602), Outcome::Failed(_)));
        assert!(matches!(outcome(5), Outcome::Failed(_)));
    }
}
