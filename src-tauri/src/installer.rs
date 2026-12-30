//! Self-install on Windows: the downloaded clipper.exe copies itself to
//! %LOCALAPPDATA%\Programs\Clipper, adds Start menu + desktop shortcuts and an
//! entry under "Installed apps" (with Uninstall), then starts the installed copy.
//! The downloaded file can be deleted afterwards. No admin rights needed.

/// What `main` should do before the app starts.
pub enum Action {
    /// Already the installed copy (or not Windows): run normally.
    Run,
    /// Installed (or uninstalled) and handed over: exit now.
    Exit,
}

/// The folder Clipper installs itself into.
pub fn install_folder() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    return win::install_dir();
    #[cfg(not(windows))]
    linux::install_dir()
}

/// What the user made: the videos with their older versions, and the cameras of clips.
#[cfg_attr(not(windows), allow(dead_code))]
const MADE: [&str; 4] = ["projects", "projects-removed", "camera", "camera.json"];

/// Empties Clipper's data folder but leaves what the user made. True: something of that is there.
#[cfg_attr(not(windows), allow(dead_code))]
fn remove_data(dir: &std::path::Path) -> bool {
    use std::fs;
    let mut kept = false;
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if MADE.iter().any(|m| e.file_name().eq_ignore_ascii_case(m)) {
            // An empty folder is nothing to keep.
            if fs::remove_dir(e.path()).is_err() { kept = true }
            continue;
        }
        // The Clipper that was just stopped lets go of its files a moment later.
        for _ in 0..20 {
            let gone = if e.file_type().is_ok_and(|t| t.is_dir()) { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
            if gone.is_ok() || !e.path().exists() { break }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    if kept {
        // A new install knows the folder by this (`data_folder`) and finds the videos again.
        let _ = fs::create_dir_all(dir.join("logs")).and_then(|_| fs::write(dir.join("logs").join("clipper.log"), ""));
    } else {
        let _ = fs::remove_dir(dir);
    }
    kept
}

#[cfg(test)]
mod tests {
    #[test]
    fn uninstall_keeps_the_videos() {
        let d = crate::testutil::TempDir::new("uninstall");
        let data = d.join("Clipper");
        for f in ["projects/p-1/project.json", "camera/1.mp4", "camera.json", "settings.json", "obs/bin/obs64.exe", "logs/clipper.log"] {
            std::fs::create_dir_all(data.join(f).parent().unwrap()).unwrap();
            std::fs::write(data.join(f), "x").unwrap();
        }
        assert!(super::remove_data(&data));
        assert!(data.join("projects/p-1/project.json").exists() && data.join("camera/1.mp4").exists() && data.join("camera.json").exists());
        assert!(!data.join("settings.json").exists() && !data.join("obs").exists());
        assert!(data.join("logs/clipper.log").exists(), "a new install knows the folder by it");
        // Without videos nothing stays.
        for f in ["projects", "camera"] { std::fs::remove_dir_all(data.join(f)).unwrap(); }
        std::fs::remove_file(data.join("camera.json")).unwrap();
        std::fs::create_dir(data.join("projects")).unwrap();
        assert!(!super::remove_data(&data) && !data.exists());
    }
}

#[cfg(not(windows))]
#[path = "installer_linux.rs"]
mod linux;
#[cfg(not(windows))]
pub use linux::{desktop_entry, handle_start, version_of};

#[cfg(windows)]
pub fn handle_start() -> Action {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        win::uninstall();
        return Action::Exit;
    }
    // Development and "portable" use: --no-install keeps running from where it is.
    if args.iter().any(|a| a == "--no-install") {
        return Action::Run;
    }
    match win::install_if_needed() {
        Ok(true) => Action::Exit,
        Ok(false) => Action::Run,
        Err(e) => {
            win::message(&format!("Clipper could not install itself:\n{e}\n\nIt will run from this location instead."), false);
            Action::Run
        }
    }
}

/// Once per version, from the installed exe: rewrite the Clipper shortcuts that
/// exist (Start menu, desktop, pinned to the taskbar) and make Explorer drop its
/// cached icon. An update puts the new exe at the same path, so without this
/// Windows keeps showing the old icon. Runs in the background.
pub fn refresh_shortcuts(data_dir: &std::path::Path) {
    #[cfg(windows)]
    {
        let data_dir = data_dir.to_path_buf();
        std::thread::spawn(move || win::refresh_shortcuts(&data_dir));
    }
    #[cfg(not(windows))]
    let _ = data_dir;
}

/// A newer version was installed over this running one: start it (it waits
/// until this one is gone) and quit.
pub fn replace_with_installed(app: &tauri::AppHandle) {
    #[cfg(windows)]
    let installed = win::installed_exe();
    #[cfg(not(windows))]
    let installed = linux::installed_exe();
    if let Some(exe) = installed {
        crate::clog!("a newer version was installed: handing over to it");
        let ok = std::process::Command::new(&exe)
            .args(["--installed", "--wait-pid", &std::process::id().to_string()])
            .current_dir(exe.parent().unwrap_or(std::path::Path::new(".")))
            .spawn()
            .is_ok();
        if ok {
            app.exit(0);
        }
    }
}

#[cfg(windows)]
mod win {
    use std::{
        os::windows::process::CommandExt,
        path::{Path, PathBuf},
        process::Command,
    };
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    use crate::NO_WINDOW;
    const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Clipper";

    pub fn installed_exe() -> Option<PathBuf> {
        install_dir().map(|d| d.join("clipper.exe"))
    }

    pub fn install_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join("Clipper"))
    }

    fn shortcut_paths() -> Vec<PathBuf> {
        let mut v = vec![];
        if let Some(a) = std::env::var_os("APPDATA") {
            v.push(PathBuf::from(a).join("Microsoft\\Windows\\Start Menu\\Programs\\Clipper.lnk"));
        }
        if let Some(d) = desktop_dir() {
            v.push(d.join("Clipper.lnk"));
        }
        v
    }

    /// The real desktop folder (often moved into OneDrive), not just %USERPROFILE%\\Desktop.
    fn desktop_dir() -> Option<PathBuf> {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
        let known = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) }.ok().and_then(|p| {
            let s = unsafe { p.to_string() }.ok();
            unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
            s.map(PathBuf::from)
        });
        known.or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("Desktop")))
    }

    pub fn refresh_shortcuts(data_dir: &Path) {
        use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        let version = env!("CARGO_PKG_VERSION");
        let marker = data_dir.join("shortcuts-version");
        if std::fs::read_to_string(&marker).is_ok_and(|v| v.trim() == version) {
            return;
        }
        let (Some(target), Ok(me)) = (installed_exe(), std::env::current_exe()) else { return };
        if !same_file(&me, &target) {
            return; // a portable or development copy: its shortcuts aren't ours to touch
        }
        // Installed apps shows the running version, also after in-app updates.
        if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY) {
            let _ = key.set_value("DisplayVersion", &version);
            let _ = key.set_value("EstimatedSize", &(std::fs::metadata(&target).map(|m| m.len() / 1024).unwrap_or(0) as u32));
        }
        let mut lnks = shortcut_paths();
        if let Some(a) = std::env::var_os("APPDATA") {
            lnks.push(PathBuf::from(a).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar\\Clipper.lnk"));
        }
        // Only the ones that exist: a shortcut the user deleted stays deleted.
        let (mut n, mut failed) = (0, 0);
        for lnk in lnks.iter().filter(|l| l.is_file()) {
            if make_shortcut(lnk, &target) { n += 1 } else { failed += 1 }
        }
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        // Rebuilds Explorer's icon cache for the current user (Windows 10/11).
        let _ = Command::new("ie4uinit.exe").arg("-show").creation_flags(NO_WINDOW).status();
        if failed > 0 {
            // No marker: try again at the next start (PowerShell blocked once).
            crate::clog!("ERROR {failed} shortcut(s) could not be refreshed for {version}; retried at the next start");
            return;
        }
        let _ = std::fs::write(&marker, version);
        crate::clog!("shortcuts refreshed for {version} ({n} found)");
    }

    fn same_file(a: &Path, b: &Path) -> bool {
        match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()),
            _ => false,
        }
    }

    pub fn message(text: &str, question: bool) -> bool {
        use windows::{
            core::PCWSTR,
            Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO},
        };
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (t, c) = (wide(text), wide("Clipper"));
        let style = if question { MB_YESNO | MB_ICONQUESTION } else { MB_OK | MB_ICONINFORMATION };
        unsafe { MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), style) == IDYES }
    }

    /// Paths go in as environment variables (`$env:CLIPPER_…`), never inside the
    /// script text: PowerShell also ends a '…' string at typographic quotes
    /// (’ in "O’Brien"), so quoting them by hand isn't safe.
    fn powershell(script: &str, env: &[(&str, &Path)]) -> bool {
        Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .envs(env.iter().map(|(k, v)| (*k, v.as_os_str())))
            .creation_flags(NO_WINDOW)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn make_shortcut(lnk: &Path, target: &Path) -> bool {
        let dir = target.parent().unwrap_or(target);
        powershell(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:CLIPPER_LNK); $s.TargetPath=$env:CLIPPER_EXE; \
             $s.WorkingDirectory=$env:CLIPPER_DIR; $s.IconLocation=\"$env:CLIPPER_EXE,0\"; $s.Description='Clipper'; $s.Save()",
            &[("CLIPPER_LNK", lnk), ("CLIPPER_EXE", target), ("CLIPPER_DIR", dir)],
        )
    }

    /// Ok(true): installed and the installed copy was started (caller exits).
    pub fn install_if_needed() -> std::io::Result<bool> {
        let me = std::env::current_exe()?;
        let dir = install_dir().ok_or_else(|| std::io::Error::other("no LOCALAPPDATA"))?;
        let target = dir.join("clipper.exe");
        if same_file(&me, &target) {
            return Ok(false);
        }
        // An older download must not replace a newer installed Clipper (it
        // would also drop settings it doesn't know): start the installed one.
        if target.is_file() && installed_version().is_some_and(|v| v > crate::updater::current()) {
            crate::clog!("installed Clipper is newer than this copy: starting that one");
            Command::new(&target).current_dir(&dir).spawn()?;
            return Ok(true);
        }
        std::fs::create_dir_all(&dir)?;
        let mut replaced = false;
        if std::fs::copy(&me, &target).is_err() {
            replaced = true;
            // An installed Clipper is running: a running exe can be renamed, not overwritten.
            let old = target.with_extension("exe.old");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&target, &old)?;
            if let Err(e) = std::fs::copy(&me, &target) {
                // Put the old exe back so the shortcuts keep working.
                let _ = std::fs::remove_file(&target);
                let _ = std::fs::rename(&old, &target);
                return Err(e);
            }
        }
        for lnk in shortcut_paths() {
            let _ = make_shortcut(&lnk, &target);
        }
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY)?;
        let exe = target.display().to_string();
        key.set_value("DisplayName", &"Clipper")?;
        key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
        key.set_value("Publisher", &"Jeremy Klootwijk")?;
        key.set_value("DisplayIcon", &exe)?;
        key.set_value("InstallLocation", &dir.display().to_string())?;
        key.set_value("UninstallString", &format!("\"{exe}\" --uninstall"))?;
        key.set_value("NoModify", &1u32)?;
        key.set_value("NoRepair", &1u32)?;
        key.set_value("EstimatedSize", &(std::fs::metadata(&target).map(|m| m.len() / 1024).unwrap_or(0) as u32))?;
        // With the old version still running, the single-instance plugin hands
        // this start to it: "--replace" tells it to quit and start the new one.
        let mut c = Command::new(&target);
        c.arg("--installed").current_dir(&dir);
        if replaced {
            c.arg("--replace");
        }
        c.spawn()?;
        Ok(true)
    }

    /// The version Windows lists for the installed Clipper (kept current by
    /// refresh_shortcuts since 0.6.4).
    fn installed_version() -> Option<semver::Version> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(UNINSTALL_KEY).ok()?;
        let v: String = key.get_value("DisplayVersion").ok()?;
        semver::Version::parse(v.trim()).ok()
    }

    /// The clips folder from settings.json (empty = the default, Videos\Clipper).
    fn clips_folder_text() -> String {
        // %APPDATA%\Clipper since 0.8.2, the app-id folder before (not renamed yet).
        let picked = std::env::var_os("APPDATA")
            .and_then(|a| ["Clipper", "nl.jeremyklootwijk.clipper"].iter()
                .find_map(|d| std::fs::read_to_string(PathBuf::from(&a).join(d).join("settings.json")).ok()))
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v["clips_dir"].as_str().map(str::to_string))
            .filter(|d| !d.is_empty());
        picked.unwrap_or_else(|| "Videos\\Clipper".into())
    }

    pub fn uninstall() {
        if !message(&format!("Remove Clipper from this PC?\n\nYour clips stay in {}.", clips_folder_text()), true) {
            return;
        }
        let remove_data = message(
            "Also remove Clipper's settings and its downloaded OBS and ffmpeg (about 500 MB)?\n\nThe videos you made in the editor and your camera recordings stay.",
            true,
        );
        // Stop the installed Clipper (and with it, its OBS), not a portable copy elsewhere.
        if let Some(dir) = install_dir() {
            let exe = dir.join("clipper.exe");
            powershell(
                &format!(
                    "Get-Process clipper -ErrorAction SilentlyContinue | \
                     Where-Object {{ $_.Id -ne {} -and $_.Path -eq $env:CLIPPER_EXE }} | Stop-Process -Force",
                    std::process::id()
                ),
                &[("CLIPPER_EXE", &exe)],
            );
        }
        for lnk in shortcut_paths() {
            let _ = std::fs::remove_file(lnk);
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run) = hkcu.open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", winreg::enums::KEY_WRITE) {
            let _ = run.delete_value("Clipper");
        }
        let _ = hkcu.delete_subkey_all(UNINSTALL_KEY);
        let mut dirs: Vec<PathBuf> = install_dir().into_iter().collect();
        let mut kept = String::new();
        if remove_data {
            let mut remove = |dir: PathBuf| if super::remove_data(&dir) { kept += &format!("\n\nYour videos are still in {}.", dir.display()) };
            if let Some(a) = std::env::var_os("APPDATA") {
                // Only ours: data_folder leaves another program's "Clipper" folder alone, so must we.
                let ours = PathBuf::from(&a).join("Clipper");
                if ours.join("settings.json").exists() || ours.join("logs").join("clipper.log").exists() {
                    remove(ours);
                }
                let old = PathBuf::from(a).join("nl.jeremyklootwijk.clipper"); // before 0.8.2
                if old.exists() { remove(old) }
            }
            if let Some(a) = std::env::var_os("LOCALAPPDATA") {
                // The window's WebView2 data, %LOCALAPPDATA%\Clipper since 0.8.3 (only ours: it has EBWebView).
                let ours = PathBuf::from(&a).join("Clipper");
                if ours.join("EBWebView").exists() {
                    dirs.push(ours);
                }
                dirs.push(PathBuf::from(a).join("nl.jeremyklootwijk.clipper"));
            }
        }
        // This exe is in the install folder: delete it after we've exited.
        let rm: Vec<String> = dirs.iter().map(|d| format!("rmdir /s /q \"{}\"", d.display())).collect();
        // Show the message first: while it is open this exe still runs from the install folder.
        message(&format!("Clipper has been removed.{kept}"), false);
        let _ = Command::new("cmd")
            .raw_arg(format!("/c ping 127.0.0.1 -n 3 > nul & {}", rm.join(" & ")))
            .creation_flags(NO_WINDOW)
            .spawn();
    }
}
