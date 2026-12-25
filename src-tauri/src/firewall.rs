//! Windows Firewall (0.10): one rule for the group's editor, so clips of friends come in.
//! Making it needs one administrator prompt; Clipper starts itself for that
//! (`--allow-firewall`). Another firewall (a virus scanner's) can't be changed from here:
//! then the page explains it.

/// An "allow, coming in" rule named Clipper for this program, as Windows keeps it in the
/// registry: "v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=17|App=C:\\…\\clipper.exe|Name=Clipper|".
#[cfg(any(windows, test))]
fn is_ours(rule: &str, exe: &str) -> bool {
    let has = |k: &str, v: &str| rule.split('|').filter_map(|p| p.split_once('=')).any(|(a, b)| a == k && b.to_lowercase() == v.to_lowercase());
    has("Name", "Clipper") && has("Action", "Allow") && has("Active", "TRUE") && has("Dir", "In") && has("App", exe)
}

#[cfg(test)]
#[test]
fn finds_its_rule_whatever_the_user_is_called() {
    let r = r"v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=17|App=C:\Users\José\Clipper\clipper.exe|Name=Clipper|";
    assert!(is_ours(r, r"c:\users\JOSÉ\Clipper\clipper.exe"));
    assert!(!is_ours(r, r"C:\Users\Jose\Clipper\clipper.exe"));
    assert!(!is_ours(&r.replace("Allow", "Block"), r"C:\Users\José\Clipper\clipper.exe"));
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;

    fn netsh(args: &[&str]) -> Option<std::process::Output> {
        std::process::Command::new("netsh").args(["advfirewall", "firewall"]).args(args).creation_flags(crate::NO_WINDOW).output().ok()
    }
    fn exe() -> Option<String> {
        Some(std::env::current_exe().ok()?.to_string_lossy().trim_start_matches(r"\\?\").to_string())
    }

    /// There is a rule named Clipper for this very file.
    pub fn allowed() -> bool {
        let Some(exe) = exe() else { return false };
        // Not from netsh's text: that has no é or ö in the console's own letters.
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
            .open_subkey(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules")
            .is_ok_and(|k| k.enum_values().flatten().any(|(_, v)| super::is_ours(&v.to_string(), &exe)))
    }

    /// Asks once for administrator rights and makes the rule. False: declined or failed.
    pub fn allow() -> bool {
        use windows::{core::{w, HSTRING, PCWSTR}, Win32::{Foundation::CloseHandle, System::Threading::WaitForSingleObject, UI::Shell::*}};
        let Some(exe) = exe() else { return false };
        let exe = HSTRING::from(exe);
        let mut i = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: w!("--allow-firewall"),
            ..Default::default()
        };
        unsafe {
            if ShellExecuteExW(&mut i).is_err() {
                return false;
            }
            WaitForSingleObject(i.hProcess, 30_000);
            let _ = CloseHandle(i.hProcess);
        }
        allowed()
    }

    /// In the process with administrator rights. A "block" that Windows made when its own
    /// question was closed would win from an "allow", so the old rules of this file go first.
    pub fn make_rule() {
        let Some(exe) = exe() else { return };
        let program = format!("program={exe}");
        netsh(&["delete", "rule", "name=all", &program]);
        netsh(&["add", "rule", "name=Clipper", "dir=in", "action=allow", &program, "protocol=UDP", "profile=any", "enable=yes"]);
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn allowed() -> bool { true }
    pub fn allow() -> bool { true }
    pub fn make_rule() {}
}

pub use imp::*;
