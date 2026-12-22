//! "Start with Windows": a Run entry that starts Clipper, hidden in the tray
//! (`--hidden`) or with its window open.

/// Errors when Windows refused the change, so the caller doesn't store a
/// setting that disagrees with the Run entry.
#[cfg(windows)]
pub fn apply(on: bool, tray: bool) -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY).map_err(|e| {
        crate::clog!("ERROR autostart: {e}");
        format!("Windows did not accept the startup setting: {e}")
    })?;
    let r = if on {
        match std::env::current_exe() {
            Ok(exe) => run.set_value("Clipper", &command(&exe.display().to_string(), tray)),
            Err(e) => Err(e),
        }
    } else {
        match run.delete_value("Clipper") {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    };
    match r {
        Ok(()) => {
            crate::clog!("autostart {}", if !on { "off" } else if tray { "on (tray)" } else { "on (window)" });
            Ok(())
        }
        Err(e) => {
            crate::clog!("ERROR autostart: {e}");
            Err(crate::i18n::tf("Windows did not accept the startup setting: {error}", &[("error", &e)]))
        }
    }
}

#[cfg(not(windows))]
pub fn apply(on: bool, tray: bool) -> Result<(), String> {
    // A copy with its own data folder (a test build next to the real one) leaves the real one's entry alone.
    if std::env::var_os("CLIPPER_DATA_DIR").is_some() {
        return Ok(());
    }
    // XDG autostart: desktops, and Hyprland started through uwsm/systemd, run it.
    let write = || -> std::io::Result<()> {
        let dir = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
            .ok_or_else(|| std::io::Error::other("no HOME"))?.join("autostart");
        let file = dir.join("clipper.desktop");
        if !on {
            return match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&file, crate::installer::desktop_entry(&std::env::current_exe()?, if tray { "--hidden" } else { "" }))
    };
    write().map_err(|e| {
        crate::clog!("ERROR autostart: {e}");
        crate::i18n::tf("Could not change the startup setting: {error}", &[("error", &e)])
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
fn command(exe: &str, tray: bool) -> String {
    if tray { format!("\"{exe}\" --hidden") } else { format!("\"{exe}\"") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn run_entry() {
        assert_eq!(super::command(r"C:\A b\clipper.exe", true), r#""C:\A b\clipper.exe" --hidden"#);
        assert_eq!(super::command(r"C:\A b\clipper.exe", false), r#""C:\A b\clipper.exe""#);
    }
}
