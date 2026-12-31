//! Detects a running game: from the Steam, Epic, GOG, Ubisoft, EA, Battle.net,
//! Riot and Xbox libraries (by install folder), Minecraft or Lunar Client.

use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub name: String,
    pub pid: u32,
    /// OBS window string "title:class:exe" (Windows only; empty elsewhere).
    pub obs_window: String,
    /// An app the user added (not a game): captured as a window, not hooked.
    pub custom: bool,
}

/// Steam folders that live in steamapps/common but are not games.
const NOT_GAMES: &[&str] = &["steamworks shared", "steam controller configs", "proton", "steamlinuxruntime",
                              "steamvr", "wallpaper_engine", "soundpad"];

struct SteamGame {
    /// The install folder ("<library>/steamapps/common/<installdir>/" for
    /// Steam), lowercase, forward slashes, ending in "/".
    dir: String,
    name: String,
    /// Steam only (for its library icon); empty for other stores.
    appid: String,
    /// Where it comes from, shown in Settings → Games.
    store: &'static str,
    /// The program file its store names (for the icon), when it names one.
    exe: Option<PathBuf>,
}

fn norm(s: &str) -> String {
    s.replace('\\', "/").to_lowercase()
}

/// Last quoted value on a `"key"  "value"` VDF line.
fn vdf_value(line: &str, key: &str) -> Option<String> {
    let t = line.trim();
    let rest = t.strip_prefix(&format!("\"{key}\""))?;
    let v = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(v.replace("\\\\", "\\"))
}

fn steam_roots() -> Vec<PathBuf> {
    let mut roots = vec![];
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(p) = k.get_value::<String, _>("SteamPath") {
                roots.push(PathBuf::from(p));
            }
        }
        roots.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".steam/steam"));
    }
    roots
}

fn library_paths() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut libs = vec![];
    for root in steam_roots() {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        let mut found: Vec<PathBuf> = fs::read_to_string(&vdf)
            .map(|s| s.lines().filter_map(|l| vdf_value(l, "path")).map(PathBuf::from).collect())
            .unwrap_or_default();
        found.push(root);
        for lib in found {
            let key = fs::canonicalize(&lib).unwrap_or(lib.clone());
            if lib.join("steamapps").is_dir() && seen.insert(key) {
                libs.push(lib);
            }
        }
    }
    libs
}

/// Every game Clipper can record on this PC (installed Steam games + Minecraft),
/// sorted by name.
/// Name and store of each.
pub fn installed_games() -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = index_all().into_iter().map(|g| (g.name, g.store.to_string())).collect();
    names.push(("Minecraft".into(), "Java Edition".into()));
    if fixed_icon_exe("Lunar Client").is_some() {
        names.push(("Lunar Client".into(), "Minecraft client".into()));
    }
    names.sort_by_key(|n| n.0.to_lowercase());
    names.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    names
}

/// Games of every store, the deepest folders first (a game inside another's folder wins).
fn index_all() -> Vec<SteamGame> {
    let mut all = index_steam();
    all.extend(index_other());
    // A folder like "C:/Games/" would claim every program under it.
    all.retain(|g| g.dir.trim_end_matches('/').split('/').filter(|s| !s.is_empty()).count() >= 3);
    all.sort_by_key(|g| std::cmp::Reverse(g.dir.len()));
    all
}

/// A store's exe or icon path ("C:\\x\\game.exe,0", quoted or not) as a path, if the file is there.
#[cfg_attr(not(windows), allow(dead_code))]
fn icon_path(raw: &str) -> Option<PathBuf> {
    let t = raw.trim().trim_matches('"');
    let t = match t.rsplit_once(',') {
        Some((p, n)) if n.trim().trim_start_matches('-').chars().all(|c| c.is_ascii_digit()) => p.trim().trim_matches('"'),
        _ => t,
    };
    // Epic writes "/" inside its relative paths; Windows' icon API wants "\\".
    let t = if cfg!(windows) { t.replace('/', "\\") } else { t.to_string() };
    let p = PathBuf::from(&t);
    (!t.is_empty() && p.is_file()).then_some(p)
}

#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows stores (and the tests)
fn lib_game(name: &str, dir: &str, store: &'static str) -> Option<SteamGame> {
    let (name, dir) = (name.trim(), dir.trim().trim_matches('"'));
    if name.is_empty() || dir.is_empty() {
        return None;
    }
    let dir = norm(dir);
    Some(SteamGame { dir: format!("{}/", dir.trim_end_matches('/')), name: name.to_string(), appid: String::new(), store, exe: None })
}

/// Games from the other launchers (Windows only).
fn index_other() -> Vec<SteamGame> {
    #[cfg(windows)]
    {
        let mut out = index_epic();
        out.extend(index_registry());
        out.extend(index_xbox());
        out
    }
    #[cfg(not(windows))]
    {
        let Some(config) = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")) else { return vec![] };
        ["legendary/installed.json", "heroic/legendaryConfig/legendary/installed.json"].iter()
            .filter_map(|f| fs::read_to_string(config.join(f)).ok())
            .flat_map(|t| legendary_games(&t))
            .collect()
    }
}

/// Epic Games: one JSON manifest per installed item.
#[cfg(windows)]
fn index_epic() -> Vec<SteamGame> {
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\ProgramData"));
    let dir = base.join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests");
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().extension().is_none_or(|x| x != "item") {
            continue;
        }
        let Ok(v) = fs::read_to_string(e.path()).map_err(|_| ()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|_| ())) else { continue };
        // Engines and tools are items too: only "games".
        if let Some(cats) = v["AppCategories"].as_array() {
            if !cats.iter().any(|c| c.as_str().is_some_and(|c| c.contains("games"))) {
                continue;
            }
        }
        if let (Some(n), Some(d)) = (v["DisplayName"].as_str(), v["InstallLocation"].as_str()) {
            // LaunchExecutable is relative ("FortniteGame/Binaries/Win64/FortniteLauncher.exe").
            let exe = v["LaunchExecutable"].as_str().and_then(|x| icon_path(&PathBuf::from(d).join(x).to_string_lossy()));
            out.extend(lib_game(n, d, "Epic Games").map(|g| SteamGame { exe, ..g }));
        }
    }
    out
}

/// GOG and Ubisoft keep their own registry keys; EA, Battle.net and Riot
/// games are found by publisher among the installed programs.
#[cfg(windows)]
fn index_registry() -> Vec<SteamGame> {
    use winreg::{enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE}, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = vec![];
    let subkeys = |root: &RegKey, path: &str| -> Vec<RegKey> {
        root.open_subkey(path).map(|k| k.enum_keys().flatten().filter_map(|n| k.open_subkey(n).ok()).collect()).unwrap_or_default()
    };
    const UNINSTALL: &str = "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let val = |k: &RegKey, n: &str| k.get_value::<String, _>(n).unwrap_or_default();
    for k in subkeys(&hklm, "SOFTWARE\\WOW6432Node\\GOG.com\\Games") {
        let exe = icon_path(&val(&k, "exe"));
        out.extend(lib_game(&val(&k, "gameName"), &val(&k, "path"), "GOG").map(|g| SteamGame { exe, ..g }));
    }
    let installs = hklm.open_subkey("SOFTWARE\\WOW6432Node\\Ubisoft\\Launcher\\Installs");
    for (id, k) in installs.iter().flat_map(|i| i.enum_keys().flatten().filter_map(|n| Some((n.clone(), i.open_subkey(&n).ok()?)))) {
        let d = val(&k, "InstallDir");
        // The game's own picture, as Windows' list of programs shows it; many of the exe files have none.
        let exe = hklm.open_subkey(format!("{UNINSTALL}\\Uplay Install {id}")).ok().and_then(|u| icon_path(&val(&u, "DisplayIcon")));
        // Ubisoft stores no name: the folder's own name ("Assassin's Creed Valhalla").
        let name = d.replace('\\', "/").trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
        out.extend(lib_game(&name, &d, "Ubisoft Connect").map(|g| SteamGame { exe, ..g }));
    }
    const PUBLISHERS: &[(&str, &str)] = &[("electronic arts", "EA"), ("blizzard", "Battle.net"), ("riot games", "Riot")];
    // The launchers themselves are no games.
    const NOT: &[&str] = &["ea app", "origin", "battle.net", "riot client", "ea desktop"];
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for (root, path) in [(&hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
                         (&hklm, UNINSTALL),
                         (&hkcu, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall")] {
        for k in subkeys(root, path) {
            let publisher = val(&k, "Publisher").to_lowercase();
            let Some((_, store)) = PUBLISHERS.iter().find(|(p, _)| publisher.contains(p)) else { continue };
            let name = val(&k, "DisplayName");
            if NOT.iter().any(|n| name.to_lowercase().starts_with(n)) {
                continue;
            }
            let exe = icon_path(&val(&k, "DisplayIcon"));
            out.extend(lib_game(&name, &val(&k, "InstallLocation"), store).map(|g| SteamGame { exe, ..g }));
        }
    }
    out
}

/// Xbox app / Game Pass: "<drive>:\\XboxGames\\<Game>\\Content".
#[cfg(windows)]
fn index_xbox() -> Vec<SteamGame> {
    let mut out = vec![];
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    for drive in b'C'..=b'Z' {
        // Only local fixed drives: an offline network drive or a sleeping
        // USB/optical drive can block read_dir for many seconds.
        let letter: Vec<u16> = format!("{}:\\", drive as char).encode_utf16().chain([0]).collect();
        if unsafe { GetDriveTypeW(PCWSTR(letter.as_ptr())) } != DRIVE_FIXED { continue; }
        let root = PathBuf::from(format!("{}:\\XboxGames", drive as char));
        for e in fs::read_dir(&root).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let content = e.path().join("Content");
            if name.to_lowercase().contains("launcher") || name.eq_ignore_ascii_case("GameSave") || !content.is_dir() {
                continue;
            }
            out.extend(lib_game(&name, &content.to_string_lossy(), "Xbox"));
        }
    }
    out
}

/// Each installed Steam game's small library icon, as Steam caches it:
/// `appcache/librarycache/<appid>_icon.jpg` (older Steam) or a file named by its
/// 40-character hash in `appcache/librarycache/<appid>/` (newer Steam).
pub fn steam_icons() -> Vec<(String, PathBuf)> {
    let caches: Vec<PathBuf> = steam_roots().into_iter().map(|r| r.join("appcache").join("librarycache")).filter(|c| c.is_dir()).collect();
    let mut out = vec![];
    for g in index_steam() {
        if g.appid.is_empty() {
            continue;
        }
        let found = caches.iter().find_map(|c| {
            let old = c.join(format!("{}_icon.jpg", g.appid));
            if old.is_file() {
                return Some(old);
            }
            fs::read_dir(c.join(&g.appid)).ok()?.flatten().map(|e| e.path()).find(|p| is_hash_icon(p))
        });
        if let Some(p) = found {
            out.push((g.name, p));
        }
    }
    out
}

fn is_hash_icon(p: &std::path::Path) -> bool {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    (ext == "jpg" || ext == "png") && stem.len() == 40 && stem.chars().all(|c| c.is_ascii_hexdigit())
}

fn index_steam() -> Vec<SteamGame> {
    let mut games = vec![];
    for lib in library_paths() {
        let apps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&apps) else { continue };
        for e in rd.flatten() {
            let fname = e.file_name().to_string_lossy().into_owned();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(e.path()) else { continue };
            let (mut name, mut dir, mut appid) = (None, None, None);
            for l in text.lines() {
                name = name.or_else(|| vdf_value(l, "name"));
                dir = dir.or_else(|| vdf_value(l, "installdir"));
                appid = appid.or_else(|| vdf_value(l, "appid"));
            }
            let (Some(name), Some(dir)) = (name, dir) else { continue };
            let lower = dir.to_lowercase();
            if NOT_GAMES.iter().any(|n| lower.starts_with(n)) {
                continue;
            }
            let full = apps.join("common").join(&dir);
            games.push(SteamGame { dir: format!("{}/", norm(&full.to_string_lossy())), name, appid: appid.unwrap_or_default(), store: "Steam", exe: None });
        }
    }
    games
}

pub struct Detector {
    sys: System,
    steam: Vec<SteamGame>,
    indexed: Option<Instant>,
}

impl Detector {
    pub fn new() -> Self {
        Self { sys: System::new(), steam: vec![], indexed: None }
    }

    fn steam_name(&self, haystacks: &[String]) -> Option<&str> {
        self.steam
            .iter()
            .find(|g| haystacks.iter().any(|h| h.contains(&g.dir)))
            .map(|g| g.name.as_str())
    }

    /// One scan of the process list.
    /// `disabled`: game names the user switched off (case-insensitive).
    /// `custom`: apps the user added as clip applications (matched by exe name).
    pub fn detect(&mut self, disabled: &[String], custom: &[AppRef]) -> Option<Game> {
        if self.indexed.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.steam = index_all();
            self.indexed = Some(Instant::now());
        }
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );

        let mut candidates: Vec<(String, u32, bool)> = vec![];
        for (pid, p) in self.sys.processes() {
            if p.thread_kind().is_some() {
                continue; // Linux threads show up as processes
            }
            let pname = p.name().to_string_lossy().to_lowercase();
            let exe = p.exe().map(|e| norm(&e.to_string_lossy())).unwrap_or_default();
            let cmd = norm(&p.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" "));

            // Real games first: one the user also added as an app still counts
            // as a game (a game always wins over added apps).
            let game = if matches!(pname.as_str(), "java" | "javaw" | "java.exe" | "javaw.exe")
                && (cmd.contains("minecraft") || is_lunar(&cmd))
                && !is_minecraft_server(&cmd)
            {
                // Lunar Client runs Minecraft too: a game (and folder) of its own.
                Some(if is_lunar(&cmd) { "Lunar Client" } else { "Minecraft" })
            } else if pname == "minecraft.windows.exe" {
                // Bedrock: its own game, under the name the Xbox app gives it.
                Some("Minecraft for Windows")
            } else {
                // Windows: the exe sits in the game folder. Linux/Proton: wine's process names
                // the game's program first. Not the rest of the command line: an editor with
                // a mod folder open is no game.
                let program = p.cmd().first().map(|a| norm(&a.to_string_lossy())).unwrap_or_default();
                if cfg!(windows) { self.steam_name(&[exe]) } else { self.steam_name(&[exe, program]) }
            };
            let custom_name = || custom.iter().find(|c| {
                let e = c.exe.to_lowercase();
                pname == e || pname == e.trim_end_matches(".exe")
            });
            let is_custom = game.is_none() && custom_name().is_some();
            let name = game.or_else(|| custom_name().map(|c| c.name.as_str()));
            if let Some(n) = name {
                if !disabled.iter().any(|d| d.eq_ignore_ascii_case(n)) {
                    candidates.push((n.to_string(), pid.as_u32(), is_custom));
                }
            }
        }
        // Proton games: Steam gives them their app id, also when the path says nothing.
        #[cfg(not(windows))]
        for w in crate::hypr::windows().unwrap_or_default() {
            if w.class.eq_ignore_ascii_case("steam") || candidates.iter().any(|c| c.1 == w.pid && !c.2) {
                continue;
            }
            let Some(id) = steam_app_id(&fs::read(format!("/proc/{}/environ", w.pid)).unwrap_or_default()) else { continue };
            if let Some(g) = self.steam.iter().find(|g| g.appid == id) {
                if !disabled.iter().any(|d| d.eq_ignore_ascii_case(&g.name)) {
                    candidates.push((g.name.clone(), w.pid, false));
                }
            }
        }
        candidates.sort_by_key(|c| c.1);
        pick(candidates)
    }
}

/// An application picked by the user: a clip application or an extra audio source.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct AppRef {
    pub name: String,
    /// Executable file name, e.g. "Spotify.exe".
    pub exe: String,
    /// OBS window string ("title:class:exe") seen when it was picked (Windows).
    #[serde(default)]
    pub window: String,
}

/// A program the app picker offers: the app plus its icon (data: URL), if any.
#[derive(serde::Serialize, Clone, Debug)]
pub struct RunningApp {
    #[serde(flatten)]
    pub app: AppRef,
    pub icon: Option<String>,
    #[serde(skip)]
    pub pid: u32,
}

/// Programs that are never offered in the "add an app" lists.
const NOT_APPS: &[&str] = &["clipper.exe", "obs64.exe", crate::obs::RECORDER, "explorer.exe", "textinputhost.exe",
    "applicationframehost.exe", "systemsettings.exe", "shellexperiencehost.exe",
    "searchhost.exe", "startmenuexperiencehost.exe", "lockapp.exe", "msedgewebview2.exe",
    // Background helpers with a (hidden or helper) window, nothing to clip (tester, 0.6.6).
    "steamwebhelper.exe", "nvidia overlay.exe", "nvcontainer.exe", "gamebar.exe", "gamebarftserver.exe",
    "widgets.exe", "crashpad_handler.exe", "rundll32.exe", "dwm.exe", "ctfmon.exe"];

/// Not offered as an app to add: background helpers (PowerToys' modules are separate exes).
fn not_an_app(exe: &str) -> bool {
    let e = exe.to_lowercase();
    NOT_APPS.contains(&e.as_str()) || e.starts_with("powertoys") || e.starts_with("clipper.exe")
}

fn pretty_name(exe: &str) -> String {
    let stem = match exe.len().checked_sub(4) {
        Some(i) if exe.is_char_boundary(i) && exe[i..].eq_ignore_ascii_case(".exe") => &exe[..i],
        _ => exe,
    };
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => exe.to_string(),
    }
}

/// Programs with a visible window right now, one entry per exe, sorted by name.
#[cfg(windows)]
pub fn running_apps() -> Vec<RunningApp> {
    let mut wins: Vec<_> = win::all_windows()
        .into_iter()
        .filter(|w| !not_an_app(&w.exe) && !w.title.trim().is_empty())
        .collect();
    wins.sort_by_key(|w| pretty_name(&w.exe).to_lowercase());
    wins.dedup_by(|a, b| a.exe.eq_ignore_ascii_case(&b.exe));
    wins.into_iter()
        .map(|w| RunningApp {
            icon: icon_png(w.pid).map(|p| data_url(&p, "image/png")),
            pid: w.pid,
            app: AppRef { name: pretty_name(&w.exe), exe: w.exe.clone(), window: w.obs_string() },
        })
        .collect()
}

/// The icon of a running program, by exe name (an added app's icon when it has none yet).
#[cfg(windows)]
pub fn running_icon(exe: &str) -> Option<Vec<u8>> {
    win::all_windows().into_iter().find(|w| w.exe.eq_ignore_ascii_case(exe)).and_then(|w| icon_png(w.pid))
}
#[cfg(not(windows))]
pub fn running_icon(exe: &str) -> Option<Vec<u8>> {
    let class = crate::hypr::windows().unwrap_or_default().into_iter().find(|w| comm(w.pid).as_deref() == Some(exe)).map(|w| w.class);
    crate::desktop::Icons::load().png(&[class.as_deref().unwrap_or_default(), exe])
}
/// The names a program may play sound under: its own, its window's class and its desktop entry's.
#[cfg(not(windows))]
pub fn sound_names(pid: u32) -> Vec<String> {
    let class = crate::hypr::windows().unwrap_or_default().into_iter().find(|w| w.pid == pid).map(|w| w.class);
    let mut v: Vec<String> = comm(pid).into_iter().chain(class).collect();
    let more = crate::desktop::Icons::load().names_with(&v);
    v.extend(more);
    v
}
/// The same for programs known by their process name, running or not: (program, its names).
#[cfg(not(windows))]
pub fn sound_names_of(exes: &[&str]) -> Vec<(String, Vec<String>)> {
    if exes.is_empty() {
        return vec![];
    }
    let icons = crate::desktop::Icons::load();
    let windows: Vec<_> = crate::hypr::windows().unwrap_or_default().into_iter().filter_map(|w| Some((comm(w.pid)?, w.class))).collect();
    exes.iter().map(|exe| {
        let mut v = vec![exe.to_string()];
        v.extend(windows.iter().filter(|(c, _)| c.eq_ignore_ascii_case(exe)).map(|(_, class)| class.clone()));
        let more = icons.names_with(&v);
        v.extend(more);
        (exe.to_string(), v)
    }).collect()
}
#[cfg(not(windows))]
fn comm(pid: u32) -> Option<String> {
    Some(fs::read_to_string(format!("/proc/{pid}/comm")).ok()?.trim().to_string())
}

/// Programs with a window, and programs that play sound under another name.
#[cfg(not(windows))]
pub fn running_apps() -> Vec<RunningApp> {
    let windows = crate::hypr::windows().unwrap_or_default();
    let mut out: Vec<(u32, AppRef)> = windows.iter()
        .filter_map(|w| Some((w.pid, comm(w.pid)?)))
        .filter(|(_, n)| !n.is_empty() && !not_an_app(n) && n != "clipper")
        .map(|(pid, n)| (pid, AppRef { name: pretty_name(&n), exe: n, window: String::new() }))
        .collect();
    if let Ok(o) = std::process::Command::new(crate::gsr::EXE).arg("--list-application-audio").output() {
        out.extend(String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty())
            .map(|l| (0, AppRef { name: pretty_name(l), exe: l.to_string(), window: String::new() })));
    }
    out.sort_by_key(|(pid, a)| (a.name.to_lowercase(), *pid == 0));
    out.dedup_by(|a, b| a.1.name.eq_ignore_ascii_case(&b.1.name));
    let icons = crate::desktop::Icons::load();
    out.into_iter().map(|(pid, app)| {
        let class = windows.iter().find(|w| w.pid == pid).map(|w| w.class.as_str()).unwrap_or_default();
        RunningApp { icon: icons.png(&[class, &app.exe]).map(|p| data_url(&p, "image/png")), app, pid }
    }).collect()
}

/// Windows: prefer the process with the biggest window (skips launchers' helper
/// processes, crash handlers, anti-cheat services). A game whose window is
/// minimized or hidden (alt-tab, other app focused) still counts: the buffer
/// must keep running until the process exits.
#[cfg(windows)]
fn pick(candidates: Vec<(String, u32, bool)>) -> Option<Game> {
    best(candidates
        .into_iter()
        .map(|(name, pid, custom)| match win::main_window(pid) {
            Some(w) => (w.area, Game { name, pid, obs_window: w.obs_string(), custom }),
            None => (-1, Game { name, pid, obs_window: String::new(), custom }),
        })
        .collect())
}

#[cfg(not(windows))]
fn pick(candidates: Vec<(String, u32, bool)>) -> Option<Game> {
    // Only programs with a window: Steam's and Proton's helpers name the game too.
    let windows = crate::hypr::windows();
    best(candidates
        .into_iter()
        .filter_map(|(name, pid, custom)| {
            let area = match &windows {
                Some(w) => w.iter().filter(|w| w.pid == pid).map(|w| w.area).max()?,
                None => 0,
            };
            Some((area, Game { name, pid, obs_window: String::new(), custom }))
        })
        .collect())
}

/// SteamAppId (or SteamGameId) in a process's environment.
#[cfg(not(windows))]
fn steam_app_id(environ: &[u8]) -> Option<String> {
    let vars: Vec<_> = environ.split(|b| *b == 0).filter_map(|v| std::str::from_utf8(v).ok()?.split_once('=')).collect();
    ["SteamAppId", "SteamGameId"].iter()
        .find_map(|k| vars.iter().find(|(n, v)| n == k && !v.is_empty() && *v != "0"))
        .map(|(_, v)| v.to_string())
}

/// Epic games installed with Heroic or Legendary (`installed.json`).
#[cfg(not(windows))]
fn legendary_games(json: &str) -> Vec<SteamGame> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v.as_object().into_iter().flatten()
        .filter(|(_, g)| g["is_dlc"] != true)
        .filter_map(|(_, g)| lib_game(g["title"].as_str()?, g["install_path"].as_str()?, "Epic"))
        .collect()
}

/// A real game always wins over an added app (Discord, Chrome…): those are
/// only clipped while no game runs. Then the biggest window (area, -1 = none).
fn best(candidates: Vec<(i64, Game)>) -> Option<Game> {
    candidates.into_iter().max_by_key(|(area, g)| (!g.custom, *area)).map(|(_, g)| g)
}

/// The window in front (see `win::active_window`).
#[derive(Debug, Clone)]
pub struct Active {
    /// OBS window string ("title:class:exe").
    pub window: String,
    /// The screen it is on: x, y, width, height in desktop pixels.
    pub monitor: (i32, i32, u32, u32),
    /// Its client area in pixels.
    pub size: (u32, u32),
}

/// A program's biggest visible window: (OBS window string, exe name).
#[cfg(windows)]
pub fn window_of(pid: u32) -> Option<(String, String)> {
    win::main_window(pid).map(|w| (w.obs_string(), w.exe))
}

/// The full path of a running program.
#[cfg(windows)]
pub fn path_of(pid: u32) -> Option<String> {
    win::exe_path(pid)
}

/// The program's icon as PNG (None if it has none).
#[cfg(windows)]
pub fn icon_png(pid: u32) -> Option<Vec<u8>> {
    win::icon_png(pid)
}

/// Image bytes as a data: URL for the page.
pub fn data_url(bytes: &[u8], mime: &str) -> String {
    use base64::Engine;
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(windows)]
pub fn active_window() -> Option<Active> {
    win::active_window()
}

/// Development stand-in: a window on the first fake screen.
#[cfg(not(windows))]
pub fn active_window() -> Option<Active> {
    Some(Active { window: "Dev window:dev:dev.exe".into(), monitor: (0, 0, 3440, 1440), size: (1600, 900) })
}

#[cfg(windows)]
mod win {
    use windows::core::BOOL;
    use windows::Win32::{
        Foundation::{HWND, LPARAM, RECT},
        UI::WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible, GetWindow, GW_OWNER, IsIconic, GetWindowPlacement, WINDOWPLACEMENT,
        },
    };

    pub struct Win {
        pub title: String,
        pub class: String,
        pub exe: String,
        pub area: i64,
        pub pid: u32,
    }

    impl Win {
        /// OBS encodes ':' and '#' inside each part.
        pub fn obs_string(&self) -> String {
            let enc = |s: &str| s.replace('#', "#22").replace(':', "#3A");
            format!("{}:{}:{}", enc(&self.title), enc(&self.class), enc(&self.exe))
        }
    }

    struct Search {
        pid: u32,
        best: Option<(HWND, i64)>,
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let s = &mut *(lp.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == s.pid && IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).map(|o| o.0.is_null()).unwrap_or(true)
        {
            // A minimized window's rect is a tiny strip: use its restored size.
            let mut r = RECT::default();
            let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let got = if IsIconic(hwnd).as_bool() && GetWindowPlacement(hwnd, &mut wp).is_ok() {
                r = wp.rcNormalPosition;
                true
            } else {
                GetWindowRect(hwnd, &mut r).is_ok()
            };
            if got {
                let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                if area >= 320 * 240 && s.best.is_none_or(|(_, a)| area > a) {
                    s.best = Some((hwnd, area));
                }
            }
        }
        true.into()
    }

    fn exe_name(pid: u32) -> Option<String> {
        let full = exe_path(pid)?;
        full.rsplit(['\\', '/']).next().map(String::from)
    }

    pub fn exe_path(pid: u32) -> Option<String> {
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::Foundation::CloseHandle;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            ok.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// The program's own icon (the big one from its exe) as PNG.
    pub fn icon_png(pid: u32) -> Option<Vec<u8>> {
        exe_icon_png(&exe_path(pid)?)
    }

    /// The big icon of an exe file as PNG.
    pub fn exe_icon_png(path: &str) -> Option<Vec<u8>> {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ExtractIconExW;
        use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let mut large = HICON::default();
        let n = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut large as *mut HICON), None, 1) };
        if n == 0 || large.is_invalid() {
            return None;
        }
        let rgba = icon_rgba(large);
        unsafe {
            let _ = DestroyIcon(large);
        }
        let (w, h, px) = rgba?;
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().ok()?;
            wr.write_image_data(&px).ok()?;
        }
        Some(out)
    }

    fn icon_rgba(icon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<(u32, u32, Vec<u8>)> {
        use std::ffi::c_void;
        use windows::Win32::Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};
        let mut ii = ICONINFO::default();
        unsafe { GetIconInfo(icon, &mut ii) }.ok()?;
        let result = (|| {
            if ii.hbmColor.is_invalid() {
                return None; // monochrome icon
            }
            let mut bm = BITMAP::default();
            let got = unsafe { GetObjectW(ii.hbmColor.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut BITMAP as *mut c_void)) };
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            if got == 0 || !(1..=256).contains(&w) || !(1..=256).contains(&h) {
                return None;
            }
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let lines = unsafe {
                let dc = GetDC(None);
                let n = GetDIBits(dc, ii.hbmColor, 0, h as u32, Some(px.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
                ReleaseDC(None, dc);
                n
            };
            if lines == 0 {
                return None;
            }
            // BGRA → RGBA. Old icons without alpha keep their transparency in
            // the AND mask (white = see-through): without it their corners
            // came out black.
            let no_alpha = px.chunks(4).all(|p| p[3] == 0);
            let mask = if no_alpha && !ii.hbmMask.is_invalid() {
                let mut m = vec![0u8; (w * h * 4) as usize];
                let n = unsafe {
                    let dc = GetDC(None);
                    let n = GetDIBits(dc, ii.hbmMask, 0, h as u32, Some(m.as_mut_ptr() as *mut c_void), &mut bi, DIB_RGB_COLORS);
                    ReleaseDC(None, dc);
                    n
                };
                (n != 0).then_some(m)
            } else {
                None
            };
            for (i, p) in px.chunks_mut(4).enumerate() {
                p.swap(0, 2);
                if no_alpha {
                    let see_through = mask.as_ref().is_some_and(|m| m[i * 4] != 0);
                    p[3] = if see_through { 0 } else { 255 };
                }
            }
            Some((w as u32, h as u32, px))
        })();
        unsafe {
            let _ = DeleteObject(ii.hbmColor.into());
            let _ = DeleteObject(ii.hbmMask.into());
        }
        result
    }

    struct All {
        found: Vec<(HWND, u32, i64)>,
    }

    unsafe extern "system" fn each_any(hwnd: HWND, lp: LPARAM) -> BOOL {
        let s = &mut *(lp.0 as *mut All);
        if IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).map(|o| o.0.is_null()).unwrap_or(true)
            && !hidden_kind(hwnd) {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_ok() || IsIconic(hwnd).as_bool() {
                let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                if area >= 200 * 150 || IsIconic(hwnd).as_bool() {
                    s.found.push((hwnd, pid, area));
                }
            }
        }
        true.into()
    }

    /// "Visible" windows nobody sees: cloaked ones (background store apps, flyouts such as
    /// PowerToys' Quick Access) and tool windows (helpers, not in the taskbar).
    unsafe fn hidden_kind(hwnd: HWND) -> bool {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW};
        let mut cloaked = 0u32;
        let c = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4).is_ok() && cloaked != 0;
        c || (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) != 0
    }

    /// Every visible top-level window (one per process: the biggest).
    pub fn all_windows() -> Vec<Win> {
        let mut s = All { found: vec![] };
        unsafe {
            let _ = EnumWindows(Some(each_any), LPARAM(&mut s as *mut _ as isize));
        }
        s.found.sort_by_key(|f| std::cmp::Reverse(f.2));
        let mut seen = std::collections::HashSet::new();
        s.found
            .into_iter()
            .filter(|f| seen.insert(f.1))
            .filter_map(|(hwnd, pid, area)| describe(hwnd, pid, area))
            .collect()
    }

    fn describe(hwnd: HWND, pid: u32, area: i64) -> Option<Win> {
        let mut t = [0u16; 512];
        let mut c = [0u16; 256];
        let (tn, cn) = unsafe { (GetWindowTextW(hwnd, &mut t), GetClassNameW(hwnd, &mut c)) };
        Some(Win {
            title: String::from_utf16_lossy(&t[..tn.max(0) as usize]),
            class: String::from_utf16_lossy(&c[..cn.max(0) as usize]),
            exe: exe_name(pid)?,
            area,
            pid,
        })
    }

    /// The window the user is working in, its screen (x, y, w, h) and its
    /// client size. When Clipper itself is in front (Record clicked in its
    /// window), the next real window below it counts instead.
    pub fn active_window() -> Option<super::Active> {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GW_HWNDNEXT};
        let own = std::process::id();
        let mut hwnd = unsafe { GetForegroundWindow() };
        // The window in front counts as it is (also a small one or a dialog);
        // only windows looked at behind Clipper need to be a real app window.
        let mut first = true;
        for _ in 0..500 {
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            let mut c = [0u16; 256];
            let cn = unsafe { GetClassNameW(hwnd, &mut c) };
            let class = String::from_utf16_lossy(&c[..cn.max(0) as usize]);
            let shell = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
            let mut r = RECT::default();
            let front = first && pid != own;
            first = false;
            let usable = pid != own && !shell
                && unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
                && (front || unsafe { GetWindow(hwnd, GW_OWNER) }.map(|o| o.0.is_null()).unwrap_or(true))
                && unsafe { GetClientRect(hwnd, &mut r) }.is_ok()
                && if front { r.right >= 16 && r.bottom >= 16 } else { r.right >= 200 && r.bottom >= 150 };
            if usable {
                let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let m = if unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() { mi.rcMonitor } else { RECT::default() };
                let win = describe(hwnd, pid, r.right as i64 * r.bottom as i64)?;
                return Some(super::Active {
                    window: win.obs_string(),
                    monitor: (m.left, m.top, (m.right - m.left).max(0) as u32, (m.bottom - m.top).max(0) as u32),
                    size: (r.right as u32, r.bottom as u32),
                });
            }
            hwnd = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }.unwrap_or_default();
        }
        None
    }

    pub fn main_window(pid: u32) -> Option<Win> {
        let mut s = Search { pid, best: None };
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut s as *mut _ as isize));
        }
        let (hwnd, area) = s.best?;
        let mut t = [0u16; 512];
        let mut c = [0u16; 256];
        let (tn, cn) = unsafe { (GetWindowTextW(hwnd, &mut t), GetClassNameW(hwnd, &mut c)) };
        Some(Win {
            title: String::from_utf16_lossy(&t[..tn.max(0) as usize]),
            class: String::from_utf16_lossy(&c[..cn.max(0) as usize]),
            exe: exe_name(pid)?,
            area,
            pid,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn linux_game_sources() {
        assert_eq!(super::steam_app_id(b"HOME=/x\0SteamAppId=0\0SteamGameId=1091500\0").as_deref(), Some("1091500"));
        assert_eq!(super::steam_app_id(b"HOME=/x\0"), None);
        let g = super::legendary_games(r#"{"a":{"title":"Hades","install_path":"/home/x/Games/Hades"},"b":{"title":"Pack","install_path":"/home/x/p","is_dlc":true}}"#);
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].name.as_str(), g[0].dir.as_str()), ("Hades", "/home/x/games/hades/"));
    }

    #[test]
    fn vdf_values() {
        assert_eq!(vdf_value("\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"", "path").as_deref(), Some("D:\\SteamLibrary"));
        assert_eq!(vdf_value("\t\"name\"\t\t\"STAR WARS Jedi: Survivor™\"", "name").as_deref(),
                   Some("STAR WARS Jedi: Survivor™"));
        assert_eq!(vdf_value("\t\"installdir\"\t\"X\"", "name"), None);
    }

    /// Prints what the scanner sees on this machine (run with --nocapture).
    #[test]
    fn scan_this_machine() {
        let games = index_steam();
        for g in &games {
            println!("steam: {} -> {}", g.name, g.dir);
        }
        println!("running: {:?}", Detector::new().detect(&[], &[]));
        for a in running_apps() {
            println!("app: {} ({})", a.app.name, a.app.exe);
        }
    }
}

/// Lunar Client's Minecraft: its own launcher folder or classes on the command line.
fn is_lunar(cmd: &str) -> bool {
    ["lunarclient", "lunar client", "moonsworth", ".lunarclient"].iter().any(|k| cmd.contains(k))
}

/// Programs whose process is not the one with the right icon (Minecraft runs as
/// javaw.exe): the icon comes from their launcher's exe instead.
pub fn fixed_icon_exe(name: &str) -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let candidates: Vec<PathBuf> = match name {
        "Minecraft" => [
            env("ProgramFiles(x86)").map(|p| p.join("Minecraft Launcher").join("MinecraftLauncher.exe")),
            env("ProgramFiles").map(|p| p.join("Minecraft Launcher").join("MinecraftLauncher.exe")),
            Some(PathBuf::from("C:\\XboxGames\\Minecraft Launcher\\Content\\Minecraft.exe")),
            env("LOCALAPPDATA").map(|p| p.join("Programs").join("Prism Launcher").join("prismlauncher.exe")),
        ].into_iter().flatten().collect(),
        "Lunar Client" => [
            env("LOCALAPPDATA").map(|p| p.join("Programs").join("lunarclient").join("Lunar Client.exe")),
            env("LOCALAPPDATA").map(|p| p.join("Programs").join("Lunar Client").join("Lunar Client.exe")),
        ].into_iter().flatten().collect(),
        _ => vec![],
    };
    candidates.into_iter().find(|p| p.is_file())
}

/// Minecraft's own logo. Every launcher downloads the game's files, and the logo is one of them, so this
/// works for all of them; the program that runs is just Java. `args`: that Java's command line, if it runs.
fn minecraft_logo(args: &[String]) -> Option<Vec<u8>> {
    minecraft_assets(args).into_iter().chain(minecraft_folders().into_iter().map(|d| d.join("assets"))).find_map(|d| logo_in(&d))
}

/// Where the running game's files are: what the launcher says, or next to the libraries it loads
/// (Prism and MultiMC don't say it on the command line).
fn minecraft_assets(args: &[String]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = args.windows(2).filter(|w| w[0] == "--assetsDir").map(|w| w[1].clone().into()).collect();
    for a in args {
        for p in a.split(if cfg!(windows) { ';' } else { ':' }) {
            if let Some(n) = p.find("/libraries/").or_else(|| p.find("\\libraries\\")) {
                let d = PathBuf::from(&p[..n]).join("assets");
                if !v.contains(&d) { v.push(d) }
            }
        }
    }
    v
}

/// The folders of the launchers people use, for clips made before the logo was kept.
fn minecraft_folders() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (home, data) = if cfg!(windows) { (env("USERPROFILE"), env("APPDATA")) } else { (env("HOME"), env("HOME").map(|h| h.join(".local/share"))) };
    let mut v = vec![];
    if let Some(d) = data {
        v.extend([".minecraft", "PrismLauncher", "ModrinthApp/meta", "com.modrinth.theseus/meta", "ATLauncher", "gdlauncher_carbon/data"].map(|n| d.join(n)));
    }
    if let Some(h) = home {
        v.extend([".minecraft", "curseforge/minecraft/Install", "Documents/curseforge/minecraft/Install",
            ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher", ".var/app/com.mojang.Minecraft/.minecraft"].map(|n| h.join(n)));
    }
    v
}

/// The biggest logo in one assets folder. Files there are named after their content; `indexes` says which is which.
fn logo_in(assets: &std::path::Path) -> Option<Vec<u8>> {
    let mut indexes: Vec<PathBuf> = fs::read_dir(assets.join("indexes")).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    indexes.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    indexes.into_iter().find_map(|p| {
        let v: serde_json::Value = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
        [256, 128, 64, 48, 32].iter().find_map(|n| {
            let hash = v["objects"][format!("icons/icon_{n}x{n}.png")]["hash"].as_str().filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            fs::read(assets.join("objects").join(&hash[..2]).join(hash)).ok().filter(|b| b.starts_with(b"\x89PNG"))
        })
    })
}

/// A launcher/installer/crash-reporter exe next to a game. Long names match
/// anywhere ("UnityCrashHandler64"); short words only as a whole part of the
/// name ("EAC.exe", "game_helper.exe"), so "CrashBandicoot" or "HaloReach" are
/// not taken for helpers.
fn is_helper_exe(name: &str) -> bool {
    const ANYWHERE: &[&str] = &["unins", "setup", "redist", "dxsetup", "easyanticheat", "battleye", "be_service",
                                "cefprocess", "webhelper", "crashhandler", "crashreport", "crashpad", "updater"];
    const WORDS: &[&str] = &["crash", "dotnet", "report", "helper", "eac", "update"];
    let stem = name.to_lowercase();
    let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
    ANYWHERE.iter().any(|h| stem.contains(h))
        || stem.split(|c: char| !c.is_ascii_alphanumeric())
            .map(|t| t.trim_end_matches(|c: char| c.is_ascii_digit()))
            .any(|t| WORDS.contains(&t))
}

/// The exe in a Steam game's install folder (or one folder down) that most
/// likely is the game: the biggest one that isn't a helper.
fn steam_game_exe(dir: &std::path::Path) -> Option<PathBuf> {
    fn look(d: &std::path::Path, best: &mut Option<(u64, PathBuf)>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".exe") || is_helper_exe(&name) {
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if best.as_ref().is_none_or(|(s, _)| size > *s) {
                *best = Some((size, e.path()));
            }
        }
    }
    // The game's own folder first, then deeper, level by level (Unreal games keep
    // theirs in "<Game>/Binaries/Win64"), at most three folders down.
    const SKIP_DIRS: &[&str] = &["_commonredist", "redist", "directx", "support", "engine", "launcher", "installers", "__installer"];
    let mut best = None;
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..4 {
        for d in &level {
            look(d, &mut best);
        }
        if best.is_some() {
            break;
        }
        level = level.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten())
            .filter(|e| e.path().is_dir())
            .filter(|e| !SKIP_DIRS.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))
            .map(|e| e.path())
            .take(200)
            .collect();
    }
    best.map(|(_, p)| p)
}

/// Icons from program files for the games that Steam has no library icon for:
/// the game's exe in its install folder, or a fixed exe (Minecraft, Lunar Client).
pub fn exe_icons(skip: &std::collections::HashSet<String>) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    for name in ["Minecraft", "Lunar Client"] {
        let logo = if name == "Minecraft" { minecraft_logo(&[]) } else { None };
        if let Some(png) = logo.or_else(|| fixed_icon_exe(name).and_then(|p| exe_icon_png(&p))) {
            out.push((name.to_string(), png));
        }
    }
    for g in index_all() {
        if skip.contains(&g.name) {
            continue;
        }
        // What the store names first; without a picture in it, the game's own exe.
        let own = || steam_game_exe(std::path::Path::new(g.dir.trim_end_matches('/')));
        if let Some(png) = g.exe.as_deref().and_then(exe_icon_png).or_else(|| own().and_then(|p| exe_icon_png(&p))) {
            out.push((g.name, png));
        } else if cfg!(windows) {
            crate::log::once(&format!("icon {}", g.name), &format!("no icon for {} ({}): store says {:?}, exe {:?}", g.name, g.store, g.exe, own()));
        }
    }
    out
}

/// Why a library folder has no game icon, for the log (issue #32: Epic games lost their
/// logos): which store knows the game and which exe was tried, or that no store knows it.
pub fn icon_missing_reasons(folders: &[String]) -> Vec<String> {
    if folders.is_empty() {
        return vec![];
    }
    let all = index_all();   // once: it reads every store's manifests and scans drives
    folders.iter().map(|f| format!("{f} ({})", icon_missing_reason(&all, f))).collect()
}

fn icon_missing_reason(all: &[SteamGame], folder: &str) -> String {
    let Some(g) = all.iter().find(|g| crate::clips::sanitize(&g.name) == folder) else {
        return "not installed (no store knows it)".into();
    };
    let exe = g.exe.clone().or_else(|| steam_game_exe(std::path::Path::new(g.dir.trim_end_matches('/'))));
    match exe {
        Some(p) if !p.is_file() => format!("{}: exe {} is missing", g.store, p.display()),
        Some(p) => format!("{}: no icon in {}", g.store, p.display()),
        None => format!("{}: no exe found in {}", g.store, g.dir),
    }
}

/// The big icon of an exe file as PNG (always None off Windows).
pub fn exe_icon_png(path: &std::path::Path) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        win::exe_icon_png(&path.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// The icon to show for a detected game or app: the launcher's for Minecraft
/// and Lunar Client (their process is Java), otherwise the process's own.
pub fn icon_for(name: &str, pid: u32) -> Option<Vec<u8>> {
    if name == "Minecraft" {
        let mut sys = sysinfo::System::new();
        let pid = sysinfo::Pid::from_u32(pid);
        sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::Some(&[pid]), true, sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::Always));
        let args: Vec<String> = sys.process(pid).map(|p| p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect()).unwrap_or_default();
        if let Some(png) = minecraft_logo(&args) {
            return Some(png);
        }
    }
    if let Some(png) = fixed_icon_exe(name).and_then(|p| exe_icon_png(&p)) {
        return Some(png);
    }
    // Linux: a game has no icon of its own to read, so Steam's, or else the desktop's for its window.
    #[cfg(not(windows))]
    {
        let folder = crate::clips::sanitize(name);
        if let Some(b) = steam_icons().into_iter().find(|(n, _)| crate::clips::sanitize(n) == folder).and_then(|(_, p)| fs::read(p).ok()) {
            return Some(b);
        }
        let class = crate::hypr::windows().unwrap_or_default().into_iter().find(|w| w.pid == pid).map(|w| w.class);
        let exe = comm(pid);
        return crate::desktop::Icons::load().png(&[class.as_deref().unwrap_or_default(), exe.as_deref().unwrap_or_default()]);
    }
    // Unreal games: Steam's icon, their exe often has Unreal's own.
    #[cfg(windows)]
    if unreal_games().contains(name) {
        if let Some(b) = steam_icons().into_iter().find(|(n, _)| n == name).and_then(|(_, p)| fs::read(p).ok()) {
            return Some(b);
        }
    }
    #[cfg(windows)]
    icon_png(pid)
}

/// Games whose exe icon is most likely an engine's default, not their own:
/// Unreal games, and any icon that two or more different games share exactly
/// (Unity's, Godot's, GameMaker's… when a developer never set one).
pub fn engine_default_icons(icons: &[(String, Vec<u8>)]) -> std::collections::HashSet<String> {
    let mut seen: std::collections::HashMap<&[u8], Vec<&str>> = std::collections::HashMap::new();
    for (name, png) in icons {
        seen.entry(png.as_slice()).or_default().push(name);
    }
    let mut out = unreal_games();
    for names in seen.values().filter(|n| n.len() > 1) {
        out.extend(names.iter().map(|n| n.to_string()));
    }
    out
}

/// Games made with Unreal Engine (an "Engine" folder in the install folder).
/// Their exes often carry Unreal's default icon instead of the game's, so a
/// store's icon wins over the exe's for them.
pub fn unreal_games() -> std::collections::HashSet<String> {
    index_all().into_iter()
        .filter(|g| std::path::Path::new(g.dir.trim_end_matches('/')).join("Engine").is_dir())
        .map(|g| g.name)
        .collect()
}

/// A Minecraft server (run by the user, or a launcher tool) is Java with
/// "minecraft" on its command line too, but nothing to clip.
fn is_minecraft_server(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    ["nogui", "minecraft_server", "server.jar", "knotserver", "net.minecraft.server", "minecraftserver", "bundlerserver"]
        .iter()
        .any(|w| c.contains(w))
}

#[cfg(test)]
mod server_tests {
    #[test]
    fn servers_are_not_games() {
        assert!(super::is_minecraft_server("java -Xmx4G -jar minecraft_server.1.21.jar nogui"));
        assert!(super::is_minecraft_server("java -jar fabric-server-launch.jar net.fabricmc.loader.impl.launch.knot.KnotServer"));
        assert!(!super::is_minecraft_server("javaw -cp ... net.fabricmc.loader.impl.launch.knot.KnotClient --gameDir C:/minecraft"));
        assert!(!super::is_minecraft_server("javaw net.minecraft.client.main.Main --version 1.21"));
    }

    #[test]
    fn shared_icons_are_engine_defaults() {
        let icons = vec![("A".to_string(), vec![1u8, 2]), ("B".to_string(), vec![1, 2]), ("C".to_string(), vec![3])];
        let bad = super::engine_default_icons(&icons);
        assert!(bad.contains("A") && bad.contains("B") && !bad.contains("C"));
    }

    #[test]
    fn store_folders() {
        let g = super::lib_game(" Fortnite ", "\"D:\\Epic Games\\Fortnite\\\"", "Epic Games").unwrap();
        assert_eq!((g.name.as_str(), g.dir.as_str()), ("Fortnite", "d:/epic games/fortnite/"));
        assert!(super::lib_game("X", "", "GOG").is_none());
        assert!(super::icon_path("\"C:\\nope\\game.exe\",0").is_none());
        let me = std::env::current_exe().unwrap();
        assert_eq!(super::icon_path(&format!("\"{}\",0", me.display())), Some(me.clone()));
        assert_eq!(super::icon_path(&me.display().to_string()), Some(me));
    }

    #[test]
    fn helper_exes_by_whole_word() {
        for h in ["unins000.exe", "UnityCrashHandler64.exe", "EAC.exe", "game_helper.exe", "CrashReporter.exe", "vc_redist.x64.exe"] {
            assert!(super::is_helper_exe(h), "{h}");
        }
        for g in ["CrashBandicoot.exe", "HaloReach.exe", "Reporter Game.exe", "RocketLeague.exe"] {
            assert!(!super::is_helper_exe(g), "{g}");
        }
    }

    /// Whatever launcher: said on the command line, or next to the libraries.
    #[test]
    fn minecraft_has_its_logo_with_every_launcher() {
        let d = crate::testutil::TempDir::new("mc-logo");
        let root = d.join("AnyLauncher");
        let hash = "ab".repeat(20);
        for p in ["assets/indexes", "assets/objects/ab"] { std::fs::create_dir_all(root.join(p)).unwrap() }
        std::fs::write(root.join("assets/objects/ab").join(&hash), b"\x89PNG logo").unwrap();
        let index = |hash: &str| std::fs::write(root.join("assets/indexes/34.json"), format!(r#"{{"objects":{{"icons/icon_16x16.png":{{"hash":"x"}},"icons/icon_128x128.png":{{"hash":"{hash}"}}}}}}"#)).unwrap();
        index(&hash);
        let (r, sep) = (root.to_string_lossy().into_owned(), if cfg!(windows) { ';' } else { ':' });
        let slash = std::path::MAIN_SEPARATOR;
        let class_path = format!("/other/x.jar{sep}{r}{slash}libraries{slash}org{slash}lwjgl.jar{sep}{r}{slash}libraries{slash}b.jar");
        for args in [vec!["java".to_string(), "--assetsDir".into(), format!("{r}{slash}assets")], vec!["java".into(), "-cp".into(), class_path]] {
            let v = super::minecraft_assets(&args);
            assert_eq!(v, [root.join("assets")]);
            assert_eq!(super::logo_in(&v[0]).unwrap(), b"\x89PNG logo");
        }
        assert!(super::minecraft_assets(&["java".into(), "--assetsDir".into()]).is_empty());
        index("../../../../secret");   // not a file of the game
        assert!(super::logo_in(&root.join("assets")).is_none());
    }

    #[test]
    fn lunar_is_its_own_game() {
        assert!(super::is_lunar("javaw -djava.library.path=c:/users/x/.lunarclient/offline/multiver/natives com.moonsworth.lunar.genesis.genesis"));
        assert!(!super::is_lunar("javaw net.minecraft.client.main.main --gamedir c:/users/x/appdata/roaming/.minecraft"));
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn background_helpers_are_not_apps() {
        for exe in ["steamwebhelper.exe", "PowerToys.QuickAccess.exe", "PowerToys.exe", "Clipper.exe.old", "explorer.exe"] {
            assert!(not_an_app(exe), "{exe}");
        }
        for exe in ["Discord.exe", "chrome.exe", "Spotify.exe", "ChatGPT.exe"] {
            assert!(!not_an_app(exe), "{exe}");
        }
    }

    #[test]
    fn names() {
        assert_eq!(norm(r"D:\SteamLibrary\steamapps\Common\Game"), "d:/steamlibrary/steamapps/common/game");
        assert_eq!(pretty_name("spotify.exe"), "Spotify");
        assert_eq!(pretty_name("Discord.EXE"), "Discord");
        assert_eq!(pretty_name("Game.Exe"), "Game");
        assert_eq!(pretty_name("exe"), "Exe");
        assert_eq!(pretty_name(""), "");
    }

    #[test]
    fn real_game_beats_added_app() {
        let g = |name: &str, custom| Game { name: name.into(), pid: 1, obs_window: String::new(), custom };
        // A big added app loses to a game without a visible window.
        let won = best(vec![(4_000_000, g("Discord", true)), (-1, g("Elden Ring", false))]).unwrap();
        assert_eq!(won.name, "Elden Ring");
        // Between games, the biggest window wins.
        let won = best(vec![(100, g("Launcher", false)), (2_000_000, g("Elden Ring", false))]).unwrap();
        assert_eq!(won.name, "Elden Ring");
        assert!(best(vec![]).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn obs_window_string_escapes() {
        let w = win::Win { title: "A:B #1".into(), class: "Cls".into(), exe: "g.exe".into(), area: 1, pid: 0 };
        assert_eq!(w.obs_string(), "A#3AB #221:Cls:g.exe");
    }
}
