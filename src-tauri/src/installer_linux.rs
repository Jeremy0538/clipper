//! Self-install on Linux, for one user and without root: the downloaded file
//! copies itself to ~/.local/lib/clipper/clipper (a folder of its own, so the
//! updater can swap the file) and adds an entry to the app menu.

use super::Action;
use std::{fs, os::unix::fs::PermissionsExt, path::{Path, PathBuf}, process::Command};

const ICON: &[u8] = include_bytes!("../icons/128x128.png");

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(home()?.join(".local/share")))
}

pub fn install_dir() -> Option<PathBuf> {
    Some(home()?.join(".local/lib/clipper"))
}

pub fn installed_exe() -> Option<PathBuf> {
    install_dir().map(|d| d.join("clipper"))
}

pub fn handle_start() -> Action {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--uninstall") {
        uninstall();
        return Action::Exit;
    }
    // Development builds and packages (/usr, /opt, /nix) stay where they are.
    let me = std::env::current_exe().unwrap_or_default();
    let packaged = ["/usr/", "/opt/", "/nix/", "/app/"].iter().any(|p| me.starts_with(p));
    if cfg!(debug_assertions) || packaged || args.iter().any(|a| a == "--no-install") {
        return Action::Run;
    }
    match install_if_needed(&me) {
        Ok(true) => Action::Exit,
        Ok(false) => Action::Run,
        Err(e) => {
            eprintln!("Clipper could not install itself ({e}); it runs from this location instead.");
            Action::Run
        }
    }
}

fn install_if_needed(me: &Path) -> std::io::Result<bool> {
    let none = || std::io::Error::other("no HOME");
    let target = installed_exe().ok_or_else(none)?;
    if fs::canonicalize(&target).is_ok_and(|t| Some(t) == fs::canonicalize(me).ok()) {
        let _ = menu_entry(&target); // also after an update
        return Ok(false);
    }
    // An older download never replaces a newer installed Clipper.
    if version_of(&target).is_some_and(|v| v > crate::updater::current()) {
        Command::new(&target).spawn()?;
        return Ok(true);
    }
    let replaced = target.is_file();
    fs::create_dir_all(target.parent().ok_or_else(none)?)?;
    // A running program can't be written to, but its name can go to a new file.
    let part = target.with_extension("part");
    fs::copy(me, &part)?;
    fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
    fs::rename(&part, &target)?;
    menu_entry(&target)?;
    let mut c = Command::new(&target);
    c.arg("--installed");
    if replaced {
        c.arg("--replace");
    }
    c.spawn()?;
    Ok(true)
}

/// The version a Clipper program says it is (`--version`); None if it can't run here.
pub fn version_of(exe: &Path) -> Option<semver::Version> {
    if !exe.is_file() {
        return None;
    }
    let out = Command::new(exe).arg("--version").output().ok()?;
    semver::Version::parse(String::from_utf8_lossy(&out.stdout).trim().strip_prefix("clipper ")?).ok()
}

fn menu_entry(exe: &Path) -> std::io::Result<()> {
    let data = data_home().ok_or_else(|| std::io::Error::other("no HOME"))?;
    let icon = data.join("icons/hicolor/128x128/apps/clipper.png");
    write_if_changed(&icon, ICON)?;
    write_if_changed(&data.join("applications/clipper.desktop"), desktop_entry(exe, "").as_bytes())?;
    // `clipper --save` for a key. Another program with that name stays.
    if let Some(link) = command_link() {
        if fs::symlink_metadata(&link).is_err() {
            if let Some(d) = link.parent() {
                fs::create_dir_all(d)?;
            }
            std::os::unix::fs::symlink(exe, &link)?;
        }
    }
    Ok(())
}

fn command_link() -> Option<PathBuf> {
    Some(home()?.join(".local/bin/clipper"))
}

fn write_if_changed(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if fs::read(p).is_ok_and(|b| b == bytes) {
        return Ok(());
    }
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(p, bytes)
}

/// A .desktop file that starts `exe` (also used by autostart).
pub fn desktop_entry(exe: &Path, args: &str) -> String {
    let mut quoted = String::new();
    for c in exe.to_string_lossy().chars() {
        match c {
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    format!("[Desktop Entry]\nType=Application\nName=Clipper\nComment=Clip recorder for games\nExec=\"{quoted}\"{}{args}\nIcon=clipper\nTerminal=false\nCategories=AudioVideo;Recorder;Game;\nStartupWMClass=clipper\n",
        if args.is_empty() { "" } else { " " })
}

fn uninstall() {
    let _ = crate::autostart::apply(false, false);
    if let Some(d) = data_home() {
        let _ = fs::remove_file(d.join("applications/clipper.desktop"));
        let _ = fs::remove_file(d.join("icons/hicolor/128x128/apps/clipper.png"));
    }
    if let Some(link) = command_link().filter(|l| fs::read_link(l).ok() == installed_exe()) {
        let _ = fs::remove_file(link);
    }
    if let (Some(exe), Some(dir)) = (installed_exe(), install_dir()) {
        for f in [exe.clone(), exe.with_extension("exe.old"), exe.with_extension("exe.new")] {
            let _ = fs::remove_file(f);
        }
        let _ = fs::remove_dir(dir); // only when nothing else is in it
    }
    println!("Clipper is removed. Your clips and settings are kept.");
}

#[cfg(test)]
mod tests {
    #[test]
    fn menu_entry_quotes_the_path() {
        let e = super::desktop_entry(std::path::Path::new("/home/a b/100%/clipper"), "--hidden");
        assert!(e.contains("Exec=\"/home/a b/100%%/clipper\" --hidden\n"), "{e}");
    }

    /// Installing, updating and removing in a home of its own. HOME counts for a whole process,
    /// so this test starts itself once more with another one.
    #[test]
    fn installs_and_removes_itself() {
        use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
        if std::env::var_os("CLIPPER_TEST_HOME").is_none() {
            let home = crate::testutil::TempDir::new("install-linux");
            let out = Command::new(std::env::current_exe().unwrap()).args(["--exact", "installer::linux::tests::installs_and_removes_itself", "--nocapture"])
                .env("CLIPPER_TEST_HOME", "1").env("HOME", &*home).env_remove("XDG_DATA_HOME").env_remove("XDG_CONFIG_HOME").env_remove("CLIPPER_DATA_DIR").output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
            return assert!(out.status.success() && said.contains("1 passed"), "{said}");
        }
        let home = super::home().unwrap();
        // A "Clipper" that says its version and does nothing else.
        let program = |at: &Path, version: &str| {
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, format!("#!/bin/sh\necho clipper {version}\n")).unwrap();
            fs::set_permissions(at, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let now = crate::updater::current().to_string();
        let (download, target) = (home.join("Downloads/clipper"), super::installed_exe().unwrap());
        let (menu, link) = (home.join(".local/share/applications/clipper.desktop"), home.join(".local/bin/clipper"));
        let autostart = home.join(".config/autostart/clipper.desktop");

        program(&download, &now);
        assert!(super::install_if_needed(&download).unwrap());
        assert_eq!(super::version_of(&target).unwrap().to_string(), now);
        assert!(fs::read_to_string(&menu).unwrap().contains(&*target.to_string_lossy()));
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert!(!super::install_if_needed(&target).unwrap()); // the installed one just runs

        program(&target, "0.0.1"); // an older one is replaced, a newer one stays
        assert!(super::install_if_needed(&download).unwrap());
        assert_eq!(super::version_of(&target).unwrap().to_string(), now);
        program(&target, "999.0.0");
        assert!(super::install_if_needed(&download).unwrap());
        assert_eq!(super::version_of(&target).unwrap().major, 999);

        crate::autostart::apply(true, true).unwrap();
        assert!(fs::read_to_string(&autostart).unwrap().contains("--hidden"));
        super::uninstall();
        assert!([&target, &menu, &link, &autostart].iter().all(|p| fs::symlink_metadata(p).is_err()));
        assert!(download.is_file());

        // Someone else's `clipper` command is never taken over or removed.
        program(&link, "1.0.0");
        super::install_if_needed(&download).unwrap();
        super::uninstall();
        assert!(link.is_file());
    }
}
