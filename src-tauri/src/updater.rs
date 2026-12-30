//! In-app updates from the GitHub releases of the Clipper repo.
//! A release tagged vX.Y.Z with this system's program (`ASSET`) is an update when X.Y.Z is
//! newer than this build. The download is checked against GitHub's SHA-256
//! digest, then swapped in next to the running exe and Clipper restarts.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const REPO: &str = "Jeremy0538/clipper";
/// The program in a release: each system looks only for its own.
#[cfg(windows)]
const ASSET: &str = "clipper.exe";
#[cfg(not(windows))]
const ASSET: &str = "clipper-linux-x86_64";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
}

pub fn current() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("crate version is semver")
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("Clipper/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()?)
}

/// One check at a time: clicks during a check wait for its answer.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Newest release newer than this build, if any.
///
/// GitHub's API allows only 60 requests an hour per internet connection, so
/// checks don't use it: they read github.com itself (no such limit), so
/// "Check for updates" can be clicked as often as anyone likes:
/// - the release feed (`releases.atom`, the 10 newest releases of any kind),
/// - the "latest" redirect (`releases/latest` → `releases/tag/vX.Y.Z`), so a
///   release behind more than 10 test builds is still found,
/// - `clipper.exe.sha256` next to the exe (release.sh uploads it), which also
///   proves the release has its exe.
/// Only a newer release without that file (made by hand) falls back to one API
/// request. Test builds are told apart by their `-test.N` suffix.
pub async fn check(include_test_builds: bool) -> Result<Option<Update>> {
    let _one = ONE.lock().await;
    // An update from another channel must not stay installable, also when this check fails.
    // One from this channel stays: the page still shows its Install button.
    FOUND.lock().unwrap().take_if(|u| !include_test_builds && u.version.contains('-'));
    let found = find(include_test_builds).await?;
    *FOUND.lock().unwrap() = found.clone();
    Ok(found)
}

async fn find(include_test_builds: bool) -> Result<Option<Update>> {
    let web = client()?;
    let (feed, latest) = tokio::join!(
        async { anyhow::Ok(web.get(format!("https://github.com/{REPO}/releases.atom")).send().await?.error_for_status()?.text().await?) },
        latest_tag(),
    );
    let mut versions = match &feed {
        Ok(text) => feed_versions(text),
        Err(_) => vec![],
    };
    // Not "nothing new" when a page didn't answer: the feed's ten can all be test builds, with the
    // release only on the other page.
    let failed = feed.err().or(latest.as_ref().err().map(|e| anyhow::anyhow!("{e:#}")));
    versions.extend(latest.ok().flatten());
    let newer = candidates(versions, &current(), include_test_builds);
    if let (true, Some(e)) = (newer.is_empty(), failed) {
        bail!("{}", crate::i18n::tf("Could not reach GitHub: {error}", &[("error", &e)]));
    }
    // Only the newest: an older one is no update for someone who can get this.
    if let Some(v) = newer.first() {
        let url = format!("https://github.com/{REPO}/releases/download/v{v}/{ASSET}");
        let resp = web.get(format!("{url}.sha256")).send().await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            // No checksum file: made by hand, or its exe isn't uploaded yet.
            crate::log::once("update sha", &format!("update check: v{v} has no {ASSET}.sha256; asking the API"));
            return api_check(include_test_builds).await;
        }
        let text = resp.error_for_status()?.text().await?;
        let Some(sha) = parse_sha(&text) else { bail!("v{v}: unreadable {ASSET}.sha256") };
        return Ok(Some(Update { version: v.to_string(), notes: String::new(), url, sha256: sha }));
    }
    Ok(None)
}

/// The tag GitHub's "latest" release redirects to (stable releases only).
async fn latest_tag() -> Result<Option<semver::Version>> {
    let resp = reqwest::Client::builder()
        .user_agent(concat!("Clipper/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .get(format!("https://github.com/{REPO}/releases/latest"))
        .send()
        .await?
        .error_for_status()?;
    Ok(resp.headers().get("location").and_then(|l| l.to_str().ok()).and_then(tag_version))
}

/// `…/releases/tag/v0.8.2` or `tag:github.com,2008:Repository/1/v0.8.2` → 0.8.2.
fn tag_version(s: &str) -> Option<semver::Version> {
    semver::Version::parse(s.rsplit('/').next()?.trim().trim_start_matches('v')).ok()
}

/// The release versions in the feed (newest first, at most 10).
fn feed_versions(atom: &str) -> Vec<semver::Version> {
    atom.split("<entry>").skip(1)
        .filter_map(|e| tag_version(e.split("<id>").nth(1)?.split('<').next()?))
        .collect()
}

/// Versions newer than `mine`, newest first. Test builds (`-test.N`) only for
/// testers; any other pre-release suffix never.
fn candidates(mut versions: Vec<semver::Version>, mine: &semver::Version, include_test_builds: bool) -> Vec<semver::Version> {
    versions.retain(|v| v > mine && (v.pre.is_empty() || (include_test_builds && v.pre.as_str().starts_with("test."))));
    versions.sort_by(|a, b| b.cmp(a));
    versions.dedup();
    versions
}

/// The hash in a `sha256sum`-style file (`<64 hex>  clipper.exe`, or just the hash).
fn parse_sha(text: &str) -> Option<String> {
    let h = text.split_whitespace().next()?.to_lowercase();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

/// The old way, for a release without a checksum file: one API request.
async fn api_check(include_test_builds: bool) -> Result<Option<Update>> {
    let url = if include_test_builds {
        format!("https://api.github.com/repos/{REPO}/releases?per_page=50")
    } else {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    };
    let resp = client()?.get(&url).header("Accept", "application/vnd.github+json").send().await?;
    let status = resp.status();
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let reset = resp.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()?.parse::<i64>().ok());
        bail!("{}", match reset.and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
            Some(d) => crate::i18n::tf("GitHub is busy; try again after {time}", &[("time", &d.with_timezone(&chrono::Local).format("%H:%M"))]),
            None => crate::i18n::t("GitHub is busy; try again later"),
        });
    }
    if status == reqwest::StatusCode::NOT_FOUND && !include_test_builds {
        return Ok(None); // no stable release yet
    }
    let body: serde_json::Value = serde_json::from_slice(&resp.error_for_status()?.bytes().await?)?;
    Ok(pick_release(body, &current(), include_test_builds))
}

/// The newest usable release in a GitHub API answer (one release object or a
/// list) that is newer than `mine`. Drafts never count, pre-releases only for
/// testers, and a release needs a `clipper.exe` asset with a sha256 digest.
fn pick_release(body: serde_json::Value, mine: &semver::Version, include_test_builds: bool) -> Option<Update> {
    let releases = if body.is_array() { body } else { serde_json::Value::Array(vec![body]) };
    let mut best: Option<(semver::Version, Update)> = None;
    for r in releases.as_array().into_iter().flatten() {
        if r["draft"].as_bool() == Some(true)
            || (!include_test_builds && r["prerelease"].as_bool() == Some(true))
        {
            continue;
        }
        let Some(v) = r["tag_name"].as_str().and_then(|t| semver::Version::parse(t.trim_start_matches('v')).ok())
        else { continue };
        if &v <= mine || best.as_ref().is_some_and(|(b, _)| &v <= b) {
            continue;
        }
        let Some(asset) = r["assets"].as_array().into_iter().flatten().find(|a| a["name"] == ASSET) else { continue };
        let (Some(url), Some(digest)) = (asset["browser_download_url"].as_str(), asset["digest"].as_str()) else { continue };
        let Some(sha) = digest.strip_prefix("sha256:") else { continue };
        best = Some((v.clone(), Update {
            version: v.to_string(),
            notes: r["body"].as_str().unwrap_or_default().to_string(),
            url: url.to_string(),
            sha256: sha.to_lowercase(),
        }));
    }
    best.map(|(_, u)| u)
}

/// The update the last check found, straight from GitHub. Installing only ever
/// uses this one, never a URL or hash handed in by the page.
static FOUND: std::sync::Mutex<Option<Update>> = std::sync::Mutex::new(None);

pub fn found(version: &str) -> Option<Update> {
    FOUND.lock().unwrap().clone().filter(|u| u.version == version)
}

/// When to look again. Often: a release came up to 6 hours late (0.10.0-test.21), and right after
/// a start there may be no internet yet.
pub fn next_check(worked: bool) -> std::time::Duration {
    std::time::Duration::from_secs(if worked { 60 * 60 } else { 5 * 60 })
}

/// Tell about a version once, and once more after a game: that can hide the pop-up.
/// `told`: the version, and whether a game ran then.
pub fn tell(told: &mut Option<(String, bool)>, version: &str, game: bool) -> bool {
    let news = told.as_ref().is_none_or(|(v, in_game)| v != version || (*in_game && !game));
    if news { *told = Some((version.into(), game)) }
    news
}

fn exe_paths() -> Result<(PathBuf, PathBuf, PathBuf)> {
    let exe = std::env::current_exe()?;
    Ok((exe.with_extension("exe.new"), exe.with_extension("exe.old"), exe))
}

/// Remove the previous version left behind by an update.
pub fn cleanup() {
    if let Ok((new, old, _)) = exe_paths() {
        let _ = std::fs::remove_file(old);
        let _ = std::fs::remove_file(new);
    }
}

/// Download + verify, swap the exe, start the new one (it waits for us to exit).
/// `progress` gets whole percentages.
/// `hidden`: start the new version in the tray (the window was not open).
pub async fn install(u: &Update, hidden: bool, progress: impl Fn(u32)) -> Result<()> {
    let (new, old, exe) = exe_paths()?;
    crate::obs::download::download(&u.url, &u.sha256, &new, &progress)
        .await
        .with_context(|| crate::i18n::t("Could not download the update"))?;
    // Not every Linux can run a program built on a newer one: try it before the swap.
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
        let file = new.clone();
        let says = tokio::task::spawn_blocking(move || crate::installer::version_of(&file)).await?;
        if says.map(|v| v.to_string()).as_deref() != Some(&u.version) {
            let _ = std::fs::remove_file(&new);
            bail!("{}", crate::i18n::t("The new version doesn't run on this system, so nothing was changed"));
        }
    }
    // A running exe can be renamed on Windows, not overwritten.
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old)?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(e.into());
    }
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(["--wait-pid", &std::process::id().to_string()]);
    // Back in the tray only when the window wasn't open (an update clicked in
    // the window must show it again, also when Clipper autostarted --hidden).
    if hidden {
        cmd.arg("--hidden");
    }
    if let Err(e) = cmd.spawn() {
        // The new exe won't start (antivirus): put the running version back, so
        // the disk matches what runs and a retry can swap again.
        let _ = std::fs::rename(&exe, &new);
        let _ = std::fs::rename(&old, &exe);
        let _ = std::fs::remove_file(&new);
        return Err(anyhow::Error::from(e).context("the new version could not be started"));
    }
    Ok(())
}

/// Started by an update: wait until the old instance (and its OBS) are gone.
pub fn wait_for_previous() {
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = args.iter().position(|a| a == "--wait-pid").and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse::<u32>().ok())
    else { return };
    let pid = sysinfo::Pid::from_u32(pid);
    let mut sys = sysinfo::System::new();
    // Longer than the old one waits for a clip that is still being stored (30 s, `clips_busy`).
    for _ in 0..300 {
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        if sys.process(pid).is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    // Give its OBS a moment to release the websocket port.
    std::thread::sleep(std::time::Duration::from_secs(2));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, prerelease: bool) -> serde_json::Value {
        json!({
            "tag_name": tag, "draft": false, "prerelease": prerelease, "body": format!("notes {tag}"),
            "assets": [{ "name": ASSET, "browser_download_url": format!("https://x/{tag}/{ASSET}"),
                         "digest": "sha256:ABCDEF" }],
        })
    }
    fn v(s: &str) -> semver::Version { semver::Version::parse(s).unwrap() }

    #[test]
    fn feed_lists_release_versions() {
        let feed = "<feed><id>tag:github.com,2008:https://github.com/x/clipper/releases</id>\
            <entry><id>tag:github.com,2008:Repository/1/v0.8.2-test.4</id></entry>\
            <entry><id>tag:github.com,2008:Repository/1/v0.8.1</id></entry>\
            <entry><id>tag:github.com,2008:Repository/1/nightly</id></entry></feed>";
        assert_eq!(feed_versions(feed), vec![v("0.8.2-test.4"), v("0.8.1")]);
        assert_eq!(tag_version("https://github.com/x/clipper/releases/tag/v0.8.1"), Some(v("0.8.1")));
        assert!(feed_versions("<html>rate limited</html>").is_empty());
    }

    #[test]
    fn candidates_follow_the_channel() {
        let all = vec![v("0.8.2-test.4"), v("0.8.1"), v("0.8.2-beta.1"), v("0.8.0"), v("0.8.1")];
        assert_eq!(candidates(all.clone(), &v("0.8.0"), false), vec![v("0.8.1")]);
        assert_eq!(candidates(all.clone(), &v("0.8.0"), true), vec![v("0.8.2-test.4"), v("0.8.1")]);
        assert!(candidates(all, &v("0.8.2-test.4"), true).is_empty());
    }

    #[test]
    fn an_update_is_told_once_and_after_a_game() {
        let mut told = None;
        assert!(tell(&mut told, "1.0.0", true));
        assert!(!tell(&mut told, "1.0.0", true), "still in the game");
        assert!(tell(&mut told, "1.0.0", false), "the game is over");
        assert!(!tell(&mut told, "1.0.0", false));
        assert!(tell(&mut told, "1.0.1", false));
        assert!(!tell(&mut told, "1.0.1", true));
    }

    #[test]
    fn checksum_file_is_read() {
        let h = "ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
        assert_eq!(parse_sha(&format!("{h}  clipper.exe\n")).unwrap(), h.to_lowercase());
        assert_eq!(parse_sha(h).unwrap(), h.to_lowercase());
        assert!(parse_sha("Not Found").is_none());
    }

    #[test]
    fn test_builds_use_a_suffix() {
        // Since 2026-12-19: X.Y.Z is for everyone, X.Y.Z-test.N a test build.
        let list = json!([release("v0.8.2-test.1", true), release("v0.8.1", false)]);
        assert_eq!(pick_release(list.clone(), &v("0.8.0"), false).unwrap().version, "0.8.1");
        assert_eq!(pick_release(list.clone(), &v("0.8.1"), true).unwrap().version, "0.8.2-test.1");
        assert!(pick_release(list, &v("0.8.1"), false).is_none());
        // A tester on a test build moves on to the real release.
        let list = json!([release("v0.8.2", false), release("v0.8.2-test.2", true)]);
        assert_eq!(pick_release(list, &v("0.8.2-test.2"), true).unwrap().version, "0.8.2");
    }

    #[test]
    fn picks_the_newest_newer_release() {
        let list = json!([release("v0.4.0", false), release("v0.5.1", true), release("v0.5.0", false), release("v0.3.0", false)]);
        let u = pick_release(list.clone(), &v("0.4.0"), true).unwrap();
        assert_eq!(u.version, "0.5.1");
        assert_eq!(u.url, format!("https://x/v0.5.1/{ASSET}"));
        assert_eq!(u.sha256, "abcdef");
        assert_eq!(u.notes, "notes v0.5.1");
        // Stable users skip the pre-release.
        assert_eq!(pick_release(list, &v("0.4.0"), false).unwrap().version, "0.5.0");
    }

    #[test]
    fn nothing_when_up_to_date() {
        let list = json!([release("v0.4.0", false), release("v0.3.9", false)]);
        assert!(pick_release(list, &v("0.4.0"), true).is_none());
    }

    #[test]
    fn single_latest_object_works() {
        assert_eq!(pick_release(release("v1.0.0", false), &v("0.4.0"), false).unwrap().version, "1.0.0");
    }

    #[test]
    fn skips_unusable_releases() {
        let mut draft = release("v0.9.0", false);
        draft["draft"] = json!(true);
        let mut no_exe = release("v0.8.0", false);
        no_exe["assets"][0]["name"] = json!("clipper.zip");
        let mut no_digest = release("v0.7.0", false);
        no_digest["assets"][0].as_object_mut().unwrap().remove("digest");
        let mut md5 = release("v0.6.5", false);
        md5["assets"][0]["digest"] = json!("md5:123");
        let bad_tag = release("latest", false);
        let list = json!([draft, no_exe, no_digest, md5, bad_tag, release("v0.6.0", false)]);
        assert_eq!(pick_release(list, &v("0.4.0"), true).unwrap().version, "0.6.0");
    }
}

