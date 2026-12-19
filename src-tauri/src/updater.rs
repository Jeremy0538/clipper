//! In-app updates from the GitHub releases of the Clipper repo.
//! A release tagged vX.Y.Z with a `clipper.exe` asset is an update when X.Y.Z is
//! newer than this build. The download is checked against GitHub's SHA-256
//! digest, then swapped in next to the running exe and Clipper restarts.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const REPO: &str = "Jeremy0538/clipper";
const ASSET: &str = "clipper.exe";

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

/// The last API answer per URL, with the release feed's fingerprint at that
/// time. GitHub's API allows 60 requests an hour per internet connection (a
/// 304 counts too); the feed on github.com doesn't count. So a check first
/// reads the feed, and asks the API only when a release was added or changed.
/// An answer is reused for at most `KEEP` (a check between a release being made
/// and its exe being uploaded must not stick), so spamming costs at most ~4 API
/// requests an hour.
static ANSWERS: std::sync::Mutex<Vec<(String, String, Vec<u8>, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
const KEEP: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// The last result and when it was made: within `FRESH` a check reuses it
/// without asking GitHub at all (spamming "Check for updates").
static LAST: std::sync::Mutex<Option<(std::time::Instant, bool, Option<Update>)>> = std::sync::Mutex::new(None);
const FRESH: std::time::Duration = std::time::Duration::from_secs(10);
/// One check at a time: clicks during a check wait for its answer.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Newest release newer than this build, if any.
pub async fn check(include_test_builds: bool) -> Result<Option<Update>> {
    let _one = ONE.lock().await;
    if let Some((at, test, found)) = LAST.lock().unwrap().clone() {
        if test == include_test_builds && at.elapsed() < FRESH {
            *FOUND.lock().unwrap() = found.clone();
            return Ok(found);
        }
    }
    // Forget an earlier result first: if this check fails or finds nothing, an
    // update from another channel must not stay installable.
    *FOUND.lock().unwrap() = None;
    // Stable users: GitHub's "latest" release, however many test builds came
    // after it. Testers: the newest releases of any kind.
    let url = if include_test_builds {
        format!("https://api.github.com/repos/{REPO}/releases?per_page=50")
    } else {
        format!("https://api.github.com/repos/{REPO}/releases/latest")
    };
    let kept = ANSWERS.lock().unwrap().iter().find(|(u, _, _, _)| *u == url).map(|(_, f, b, at)| (f.clone(), b.clone(), *at));
    let print = feed_fingerprint().await;
    // No release added or changed since the last API answer: use that one.
    if let (Some((was, body, at)), Some(now)) = (&kept, &print) {
        if was == now && at.elapsed() < KEEP {
            return finish(body, include_test_builds);
        }
    }
    let resp = client()?.get(&url).header("Accept", "application/vnd.github+json").send().await?;
    let status = resp.status();
    let bytes = if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        // GitHub's hourly limit (per internet connection, so other apps count too).
        let reset = resp.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()?.parse::<i64>().ok());
        match kept {
            Some((_, b, _)) => b, // the last known answer is better than an error
            None => bail!("GitHub allows only a few update checks an hour; try again {}", match reset {
                Some(t) => chrono::DateTime::from_timestamp(t, 0)
                    .map(|d| format!("after {}", d.with_timezone(&chrono::Local).format("%H:%M")))
                    .unwrap_or_else(|| "later".into()),
                None => "later".into(),
            }),
        }
    } else if status == reqwest::StatusCode::NOT_FOUND {
        if !include_test_builds {
            *LAST.lock().unwrap() = Some((std::time::Instant::now(), include_test_builds, None));
            return Ok(None); // no stable release yet
        }
        bail!("Update server not reachable (the release page is not public)");
    } else {
        let resp = resp.error_for_status()?;
        let b = resp.bytes().await?.to_vec();
        if let Some(print) = print {
            let mut a = ANSWERS.lock().unwrap();
            a.retain(|(u, _, _, _)| *u != url);
            a.push((url.clone(), print, b.clone(), std::time::Instant::now()));
        }
        b
    };
    finish(&bytes, include_test_builds)
}

fn finish(bytes: &[u8], include_test_builds: bool) -> Result<Option<Update>> {
    let body: serde_json::Value = serde_json::from_slice(bytes)?;
    let found = pick_release(body, &current(), include_test_builds);
    *FOUND.lock().unwrap() = found.clone();
    *LAST.lock().unwrap() = Some((std::time::Instant::now(), include_test_builds, found.clone()));
    Ok(found)
}

/// The newest entries of the release feed (tags and their update times): it
/// changes when a release is added or edited. None when the feed can't be read
/// (the API is asked then).
async fn feed_fingerprint() -> Option<String> {
    let resp = client().ok()?.get(format!("https://github.com/{REPO}/releases.atom")).send().await.ok()?;
    let text = resp.error_for_status().ok()?.text().await.ok()?;
    fingerprint(&text)
}

fn fingerprint(atom: &str) -> Option<String> {
    let mut parts = vec![];
    for entry in atom.split("<entry>").skip(1).take(10) {
        let field = |tag: &str| entry.split(&format!("<{tag}>")).nth(1)?.split('<').next().map(str::to_string);
        parts.push(format!("{}@{}", field("id")?, field("updated")?));
    }
    (!parts.is_empty()).then(|| parts.join("|"))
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
    if !cfg!(windows) {
        bail!("Updating is only supported on Windows");
    }
    let (new, old, exe) = exe_paths()?;
    crate::obs::download::download(&u.url, &u.sha256, &new, &progress)
        .await
        .context("could not download the update")?;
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
    for _ in 0..100 {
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
            "assets": [{ "name": "clipper.exe", "browser_download_url": format!("https://x/{tag}/clipper.exe"),
                         "digest": "sha256:ABCDEF" }],
        })
    }
    fn v(s: &str) -> semver::Version { semver::Version::parse(s).unwrap() }

    #[test]
    fn feed_fingerprint_follows_the_entries() {
        let feed = |t: &str| format!("<feed><id>x</id><updated>f</updated><entry><id>tag:v0.8.2</id><updated>{t}</updated></entry><entry><id>tag:v0.8.1</id><updated>a</updated></entry></feed>");
        assert_eq!(fingerprint(&feed("b")).unwrap(), "tag:v0.8.2@b|tag:v0.8.1@a");
        assert_ne!(fingerprint(&feed("b")), fingerprint(&feed("c")), "an edited release changes it");
        assert!(fingerprint("<feed></feed>").is_none());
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
        assert_eq!(u.url, "https://x/v0.5.1/clipper.exe");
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
