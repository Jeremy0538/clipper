//! "Report a problem".
//! - Everyone: a GitHub issue on the Clipper repo, opened in the browser with the
//!   description and a status summary filled in. The logs (clipper.log, the
//!   newest OBS logs, OBS crash reports) go into a zip in `<data>/logs/reports`, shown in
//!   Explorer to drag into the issue; the end of clipper.log is also on the clipboard. The
//!   status summary carries an "Audio check" (per audio source: active, muted,
//!   target, loudest level), because the log is often not attached. Issues
//!   are public, so personal details are removed first (`redact`).
//! - The owner: with a Todoist API token set, the report (with the full log
//!   tails) goes to their Todoist Inbox instead. The repo is public, so no key
//!   is built in: the token is kept in `<data>/todoist-token` (not in
//!   settings.json, so it never reaches the UI or the log).

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const API: &str = "https://api.todoist.com/api/v1";
/// Todoist limits: description 16 383 chars, comment 15 000 chars.
const DESCRIPTION_MAX: usize = 15_000;
const COMMENT_MAX: usize = 14_000;

fn token_file(data_dir: &Path) -> PathBuf {
    data_dir.join("todoist-token")
}

pub fn token(data_dir: &Path) -> Option<String> {
    let t = std::fs::read_to_string(token_file(data_dir)).ok()?;
    let t = t.trim().to_string();
    (!t.is_empty()).then_some(t)
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("Clipper/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()?)
}

async fn post(token: &str, path: &str, body: Value) -> Result<Value> {
    let r = client()?
        .post(format!("{API}/{path}"))
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body.to_string())
        .send()
        .await
        .context("could not reach Todoist")?;
    let code = r.status();
    let text = r.text().await.unwrap_or_default();
    if code == reqwest::StatusCode::UNAUTHORIZED || code == reqwest::StatusCode::FORBIDDEN {
        bail!("{}", crate::i18n::t("Todoist did not accept the token. Paste it again in Settings → Help."));
    }
    if !code.is_success() {
        bail!("Todoist answered {code}: {}", text.chars().take(200).collect::<String>());
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// Check the token with a cheap call, then store it ("" removes it).
pub async fn set_token(data_dir: &Path, token: &str) -> Result<()> {
    let token = token.trim();
    if token.is_empty() {
        let _ = std::fs::remove_file(token_file(data_dir));
        return Ok(());
    }
    let r = client()?
        .get(format!("{API}/projects?limit=1"))
        .bearer_auth(token)
        .send()
        .await
        .context("could not reach Todoist")?;
    if !r.status().is_success() {
        bail!("{}", crate::i18n::tf("Todoist did not accept this token ({status}). Copy it again from Todoist → Settings → Integrations → Developer.", &[("status", &r.status())]));
    }
    std::fs::write(token_file(data_dir), token)?;
    Ok(())
}

/// The last `max` characters of a file, starting at a whole line.
fn tail(path: &Path, max: usize) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    if text.len() <= max {
        return Some(text.into_owned());
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let cut = &text[start..];
    Some(cut.split_once('\n').map(|(_, rest)| rest).unwrap_or(cut).to_string())
}

/// What OBS's audio capture (win-wasapi) wrote in its newest log: the last lines about it,
/// with their indented detail lines. Window titles are left out (they can be personal).
pub fn obs_audio_lines(data_dir: &Path, max: usize) -> String {
    let Some(text) = newest_obs_log(data_dir).and_then(|p| tail(&p, 400_000)) else { return "(no OBS log)".into() };
    let mut out: Vec<String> = vec![];
    let mut detail = false;
    for line in text.lines() {
        // OBS lines start with a time ("12:34:56.789: "); keep the message.
        let msg = line.split_once(": ").filter(|(t, _)| t.len() <= 13 && t.contains(':')).map(|(_, m)| m).unwrap_or(line);
        let low = msg.to_lowercase();
        // "User added source …" / "removed" lines only say a source exists: not why it is silent.
        if low.starts_with("user added source") || low.starts_with("user removed source") || low.contains("loading module") {
            detail = false;
            continue;
        }
        if low.contains("wasapi") || low.contains("process loopback") || low.contains("audio capture") {
            detail = true;
        } else if !(detail && msg.starts_with('\t')) {
            detail = false;
            continue;
        }
        if low.contains("title") { continue; }
        out.push(msg.trim_end().chars().take(160).collect());
    }
    let n = out.len();
    if n == 0 { return "(nothing from win-wasapi in the OBS log)".into(); }
    redact(&out[n.saturating_sub(max)..].join("\n"))
}

/// Newest OBS log (OBS writes one file per start).
fn newest_obs_log(data_dir: &Path) -> Option<PathBuf> {
    let dir = crate::obs::config::ObsPaths::resolve(data_dir).config.join("logs");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Upload a file to Todoist; returns the file object a comment can attach.
async fn upload(token: &str, path: &Path) -> Result<serde_json::Value> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "picture.png".into());
    let bytes = tokio::fs::read(path).await.with_context(|| format!("could not read {name}"))?;
    let mime = match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    let part = reqwest::multipart::Part::bytes(bytes).file_name(name).mime_str(mime)?;
    let r = client()?
        .post(format!("{API}/uploads"))
        .bearer_auth(token)
        .multipart(reqwest::multipart::Form::new().part("file", part))
        .send()
        .await
        .context("could not reach Todoist")?;
    let status = r.status();
    let body: serde_json::Value = serde_json::from_str(&r.text().await.unwrap_or_default()).unwrap_or_default();
    if !status.is_success() {
        bail!("Todoist upload failed ({status}): {body}");
    }
    Ok(body)
}

fn block(title: &str, body: &str) -> String {
    format!("**{title}**\n```\n{}\n```", body.trim_end())
}

/// Create the task and attach the logs as comments. Returns the task URL.
pub async fn send(data_dir: &Path, text: &str, summary: &str, pictures: &[PathBuf]) -> Result<String> {
    let Some(token) = token(data_dir) else {
        bail!("{}", crate::i18n::t("Add your Todoist token first (Settings → Help)."));
    };
    let text = text.trim();
    let first_line = text.lines().next().unwrap_or("").chars().take(120).collect::<String>();
    let title = if first_line.is_empty() { "problem report".to_string() } else { first_line };

    let description: String = format!("{text}\n\n{summary}").chars().take(DESCRIPTION_MAX).collect();
    let task = post(&token, "tasks", json!({
        "content": format!("Clipper {}: {title}", env!("CARGO_PKG_VERSION")),
        "description": description,
    }))
    .await?;
    let id = task["id"].as_str().context("Todoist did not return a task id")?.to_string();

    // Logs go in comments: each has its own size limit, so both fit whole-ish.
    let mut comments = vec![];
    if let Some(p) = crate::log::path() {
        match tail(p, COMMENT_MAX - 200) {
            Some(t) => comments.push(block("clipper.log (end)", &t)),
            None => comments.push("clipper.log could not be read.".into()),
        }
    }
    match newest_obs_log(data_dir).and_then(|p| Some((tail(&p, COMMENT_MAX - 300)?, p))) {
        Some((t, p)) => {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            comments.push(block(&format!("OBS log {name} (end)"), &t));
        }
        None => comments.push("No OBS log found.".into()),
    }
    for c in comments {
        // A failed comment shouldn't lose the report itself.
        if let Err(e) = post(&token, "comments", json!({ "task_id": id, "content": c })).await {
            crate::clog!("report: comment failed: {e:#}");
        }
    }
    // Pictures: uploaded, then each one a comment with it attached.
    for (i, p) in pictures.iter().enumerate() {
        let r = async {
            let file = upload(&token, p).await?;
            post(&token, "comments", json!({ "task_id": id, "content": format!("Picture {}", i + 1), "attachment": file })).await
        }.await;
        if let Err(e) = r {
            crate::clog!("report: picture {} failed: {e:#}", i + 1);
        }
    }
    Ok(task["url"].as_str().map(String::from).unwrap_or_else(|| format!("https://app.todoist.com/app/task/{id}")))
}

const ISSUES: &str = "https://github.com/Jeremy0538/clipper/issues/new";
/// Windows hands long URLs to the browser cut off (about 2 KB), and a URL cut
/// in the middle of a %-code made GitHub answer with an error page. The log
/// is therefore not put in the URL but on the clipboard.
const URL_MAX: usize = 1_900;
/// GitHub's limit for an issue body is 65 536 characters.
const LOG_MAX: usize = 50_000;

/// Remove what must not end up in a public issue: the Windows user name in
/// paths, window titles (Discord servers and DMs, browser tabs…) and IP
/// addresses. What stays is enough to debug: exe names, classes, times, errors.
pub fn redact(text: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;
    static RES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let res = RES.get_or_init(|| {
        vec![
            // C:\Users\name\…, C:/Users/name/…, /home/name/…; names can hold spaces
            // ("John Smith"), so up to the next separator, not the next space.
            (Regex::new(r#"(?i)([A-Z]:[\\/]+Users[\\/]+)[^\\/"\r\n]+"#).unwrap(), "${1}<user>"),
            (Regex::new(r#"(/home/)[^/"\r\n]+"#).unwrap(), "${1}<user>"),
            // OBS window strings "title:class:exe" (OBS writes ":" in a title as "#3A")
            (Regex::new(r#"[^\s":→][^":→\n]*:([A-Za-z0-9_.\- ]+):([^:\s"]+\.(?i:exe))"#).unwrap(), "<window>:${1}:${2}"),
            // OBS log "\ttitle: …" lines
            (Regex::new(r"(?m)^(\S*\s*title: ).*$").unwrap(), "${1}<window>"),
            // IPv4 addresses (OBS logs the LAN address)
            (Regex::new(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b").unwrap(), "<ip>"),
        ]
    });
    let mut out = text.to_string();
    for (re, with) in res {
        out = re.replace_all(&out, *with).into_owned();
    }
    out
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The last error lines of a log (newest last), each kept short: they go in
/// the issue itself, because the full log on the clipboard is often not pasted.
fn error_lines(log: &str, max_lines: usize) -> String {
    let errs: Vec<String> = log
        .lines()
        .filter(|l| l.contains("ERROR"))
        .map(|l| if l.chars().count() > 240 { format!("{}…", l.chars().take(240).collect::<String>()) } else { l.to_string() })
        .collect();
    errs[errs.len().saturating_sub(max_lines)..].join("\n")
}

/// The "new issue" URL (description, recent errors and status, redacted,
/// short enough for every browser) and the end of clipper.log (redacted) to
/// paste into it.
/// `pictures`: how many pictures are in the report folder next to the zip.
pub fn github_issue(text: &str, summary: &str, zip_name: Option<&str>, pictures: usize) -> (String, String) {
    let log = crate::log::path().and_then(|p| tail(p, LOG_MAX)).map(|t| redact(&t));
    github_issue_with(text, summary, log, zip_name, pictures)
}

fn github_issue_with(text: &str, summary: &str, log: Option<String>, zip_name: Option<&str>, pictures: usize) -> (String, String) {
    let text = redact(text.trim());
    let errors = log.as_deref().map(|l| error_lines(l, 8)).unwrap_or_default();
    let first = text.lines().next().unwrap_or("").chars().take(80).collect::<String>();
    let title = url_encode(&format!("{}: {}", env!("CARGO_PKG_VERSION"), if first.is_empty() { "problem report" } else { &first }));
    let summary = redact(summary);
    // The step people skip: say it plainly, and give the file as the easy way.
    let paste = match zip_name {
        Some(_) if pictures > 0 => format!("**Logs and pictures: please attach**\nClipper opened a folder with the logs and your {}. Select everything in it (Ctrl+A) and drag it into this box, then press Create.\n", if pictures == 1 { "picture".to_string() } else { format!("{pictures} pictures") }),
        Some(z) => format!("**Logs: please attach**\nDrag `{z}` (Clipper opened its log folder with it selected) into this box, then press Create.\nNo file? Click on this line and press Ctrl+V to paste the end of the log.\n"),
        None => "**End of clipper.log: please paste**\nClipper copied it to your clipboard: click on this line and press Ctrl+V.\n".to_string(),
    };
    // Never more than fits anyway (each char is at least 3 URL bytes when
    // encoded, often more), then shorten in big steps.
    let (mut text_len, mut summary_len) = (text.chars().count().min(URL_MAX / 2), summary.chars().count().min(URL_MAX / 2));
    // Errors are cut from the oldest end: the newest one matters most.
    let mut errors_len = errors.chars().count().min(URL_MAX / 2);
    let url = loop {
        let cut = |s: &str, n: usize| -> String {
            if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
        };
        let errs = if errors_len == 0 {
            String::new()
        } else {
            let n = errors.chars().count();
            let kept: String = errors.chars().skip(n - errors_len.min(n)).collect();
            format!("**Recent errors**\n```\n{}{kept}\n```\n\n", if errors_len < n { "…" } else { "" })
        };
        let body = format!("**What happened**\n{}\n\n{errs}**Details**\n```\n{}\n```\n\n{paste}", cut(&text, text_len), cut(&summary, summary_len));
        let url = format!("{ISSUES}?title={title}&body={}", url_encode(&body));
        if url.len() <= URL_MAX || (text_len == 0 && summary_len == 0 && errors_len == 0) {
            break url;
        }
        // Shorten the status first, then the errors, then the description.
        if summary_len > 0 {
            summary_len = (summary_len * 4 / 5).saturating_sub(20)
        } else if errors_len > 0 {
            errors_len = (errors_len * 4 / 5).saturating_sub(20)
        } else {
            text_len = (text_len * 4 / 5).saturating_sub(10)
        }
    };
    let log = log.unwrap_or_else(|| "(clipper.log could not be read)".into());
    let clip = format!("```\n{}\n```\n(names, paths and window titles removed)\n", log.trim_end());
    (url, clip)
}

/// The newest `n` files with extension `ext` in `dir`.
fn newest(dir: &Path, ext: &str, n: usize) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
        .filter_map(|e| Some((e.metadata().and_then(|m| m.modified()).ok()?, e.path())))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(n).map(|x| x.1).collect()
}

/// Everything a GitHub report needs in one zip, redacted like the issue:
/// the status, clipper.log, the 3 newest OBS logs and OBS crash reports.
/// Written to Clipper's own log folder (`logs/reports`), which Explorer then shows to drag from.
pub fn report_zip(data_dir: &Path, summary: &str) -> Result<PathBuf> {
    report_zip_in(&reports_dir(data_dir), data_dir, summary)
}

/// `<data>/logs/reports`; keeps the 10 newest reports (zips and picture folders).
fn reports_dir(data_dir: &Path) -> PathBuf {
    let dir = crate::log::dir(data_dir).join("reports");
    let _ = std::fs::create_dir_all(&dir);
    let mut old: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("Clipper report"))
        .collect();
    old.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    for e in old.into_iter().skip(9) {   // room for the one about to be written
        let p = e.path();
        let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
    dir
}

/// Pictures a report may carry: what GitHub takes in an issue (10 MB each).
pub const PICTURES_MAX: usize = 6;
pub const PICTURE_BYTES_MAX: u64 = 10 * 1024 * 1024;

/// Checks the picked pictures: existing image files, not too many or too big.
pub fn check_pictures(paths: &[String]) -> Result<Vec<PathBuf>> {
    if paths.len() > PICTURES_MAX {
        bail!("{}", crate::i18n::tf("At most {n} pictures", &[("n", &PICTURES_MAX)]));
    }
    paths.iter().map(|p| {
        let p = PathBuf::from(p);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        anyhow::ensure!(["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str()), "{} is not a picture", p.display());
        let size = std::fs::metadata(&p).with_context(|| format!("{} is gone", p.display()))?.len();
        anyhow::ensure!(size <= PICTURE_BYTES_MAX, "{} is bigger than 10 MB", p.file_name().unwrap_or_default().to_string_lossy());
        Ok(p)
    }).collect()
}

/// With pictures: a folder "Clipper report <date>" in the reports folder with the zip
/// and copies of the pictures, to drag into the issue in one go. Returns
/// (folder, zip).
pub fn report_folder(data_dir: &Path, summary: &str, pictures: &[PathBuf]) -> Result<(PathBuf, PathBuf)> {
    let dir = crate::clips::free_name(&reports_dir(data_dir), &format!("Clipper report {}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")), None);
    std::fs::create_dir_all(&dir)?;
    let zip = report_zip_in(&dir, data_dir, summary)?;
    for p in pictures {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "picture.png".into());
        let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "png"));
        std::fs::copy(p, crate::clips::free_name(&dir, stem, Some(ext))).with_context(|| format!("could not copy {name}"))?;
    }
    Ok((dir, zip))
}

fn report_zip_in(dir: &Path, data_dir: &Path, summary: &str) -> Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let file = dir.join(format!("Clipper report {}.zip", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
    let obs = crate::obs::config::ObsPaths::resolve(data_dir).config;
    let mut parts: Vec<(String, String)> = vec![("status.txt".into(), redact(summary))];
    if let Some(log) = crate::log::path().and_then(|p| tail(p, 2_000_000)) {
        parts.push(("clipper.log".into(), redact(&log)));
    }
    for p in newest(&obs.join("logs"), "txt", 3) {
        if let Some(t) = tail(&p, 1_000_000) {
            parts.push((format!("obs-logs/{}", p.file_name().unwrap_or_default().to_string_lossy()), redact(&t)));
        }
    }
    for p in newest(&obs.join("crashes"), "txt", 3) {
        if let Some(t) = tail(&p, 1_000_000) {
            parts.push((format!("obs-crashes/{}", p.file_name().unwrap_or_default().to_string_lossy()), redact(&t)));
        }
    }
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).with_context(|| format!("could not write {}", file.display()))?);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in &parts {
        zip.start_file(name.as_str(), opts)?;
        zip.write_all(text.as_bytes())?;
    }
    zip.finish()?;
    crate::clog!("report zip: {} files", parts.len());
    Ok(file)
}

/// Open a URL in the default browser (no shell, so "&" in the URL is safe).
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    // ShellExecute may hand the URL to COM shell extensions: it wants its own
    // thread with COM set up (STA), not an async worker.
    #[cfg(windows)]
    {
        let url = url.to_string();
        let code = std::thread::spawn(move || unsafe {
            use windows::core::{w, HSTRING};
            use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
            use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let r = ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL);
            if com.is_ok() {
                CoUninitialize();
            }
            r.0 as isize
        })
        .join()
        .unwrap_or(0);
        // Values above 32 mean success.
        if code <= 32 {
            return Err(std::io::Error::other(format!("ShellExecute failed ({code})")));
        }
    }
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn redacts_personal_details() {
        let log = "2026-11-02 12:14:00.127 game detected: Discord (pid 18452, window \"〔🪴〕Het Grote Wiet Schuurtje | Alwyn's funzige hoekje - Discord:Chrome_WidgetWin_1:Discord.exe\")\n\
                   2026-11-02 12:45:11.299 Window Capture → @Alwyn - Discord:Chrome_WidgetWin_1:Discord.exe\n\
                   2026-11-02 12:13:56 data C:\\Users\\jerkl\\AppData\\Roaming\\x | clips C:\\Users\\jerkl\\Videos\\Clipper\n\
                   OBS wrote C:/Users/jerkl/AppData/Roaming/x/incoming/Replay.mp4\n\
                   clips C:\\Users\\John Smith\\Videos\\Clipper and /home/Jane Doe/x\n\
                   12:13:58.981: \ttitle: 〔🪴〕Het Grote Wiet Schuurtje\n\
                   Server started successfully on port 4466. Possible connect address: 192.168.1.168\n\
                   ERROR Could not target Discord: SetInputSettings failed (code 600)";
        let r = super::redact(log);
        for gone in ["Wiet", "Alwyn", "jerkl", "192.168", "Smith", "Doe"] {
            assert!(!r.contains(gone), "{gone} still in:\n{r}");
        }
        for kept in ["Chrome_WidgetWin_1:Discord.exe", "pid 18452", "code 600", "port 4466", "Users\\<user>\\Videos", "Window Capture → <window>"] {
            assert!(r.contains(kept), "{kept} missing in:\n{r}");
        }
    }

    #[test]
    fn pictures_are_checked() {
        let dir = std::env::temp_dir().join(format!("clipper-pics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.PNG");
        std::fs::write(&png, b"x").unwrap();
        let exe = dir.join("b.exe");
        std::fs::write(&exe, b"x").unwrap();
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
        assert_eq!(super::check_pictures(&[s(&png)]).unwrap().len(), 1);
        assert!(super::check_pictures(&[s(&exe)]).is_err());
        assert!(super::check_pictures(&[s(&dir.join("gone.png"))]).is_err());
        assert!(super::check_pictures(&vec![s(&png); super::PICTURES_MAX + 1]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn issue_url_fits() {
        for (text, summary) in [("x".repeat(20_000), "Version 1".to_string()), ("é".repeat(3000), "s".repeat(5000)), ("short".into(), "Version 1".into())] {
            let (u, _) = super::github_issue(&text, &summary, Some("Clipper report 2026-12-13 15-30-54.zip"), 3);
            assert!(u.len() <= super::URL_MAX, "{}", u.len());
            assert!(u.starts_with("https://github.com/Jeremy0538/clipper/issues/new?title="));
            assert!(u.contains("3%20pictures"), "the issue says to drag the pictures too");
        }
        let (u, _) = super::github_issue("short", "Version 1", None, 0);
        assert!(u.contains("short") && u.contains("Version%201"));
    }

    #[test]
    fn issue_has_recent_errors() {
        let log = "a ok\nb ERROR old one\nc fine\nd ERROR could not move x to the recycle bin\n".to_string();
        let (u, _) = super::github_issue_with("it won't delete", "Version 1", Some(log), Some("Clipper report 2026-12-13 15-30-54.zip"), 0);
        assert!(u.contains(&super::url_encode("Recent errors")));
        assert!(u.contains(&super::url_encode("could not move x to the recycle bin")));
        assert!(!u.contains(&super::url_encode("a ok")));
        // A huge error list still fits, keeping the newest error.
        let many = (0..200).map(|i| format!("{i} ERROR {}", "y".repeat(200))).collect::<Vec<_>>().join("\n") + "\nZ ERROR newest";
        let (u, _) = super::github_issue_with("x", &"s".repeat(3000), Some(many), None, 0);
        assert!(u.len() <= super::URL_MAX, "{}", u.len());
        assert!(u.contains(&super::url_encode("newest")), "newest error dropped");
    }

    use super::*;

    #[test]
    fn report_zip_holds_redacted_status() {
        let d = crate::testutil::TempDir::new("report-zip");
        let z = super::report_zip_in(&d.join("out"), &d.join("data"), r"clips in C:\Users\stann\Videos").unwrap();
        let mut a = zip::ZipArchive::new(std::fs::File::open(&z).unwrap()).unwrap();
        let mut status = String::new();
        std::io::Read::read_to_string(&mut a.by_name("status.txt").unwrap(), &mut status).unwrap();
        assert!(status.contains(r"C:\Users\<user>\Videos") && !status.contains("stann"), "{status}");
    }

    #[test]
    fn issue_asks_for_the_zip() {
        let (u, _) = super::github_issue_with("x", "Version 1", None, Some("Clipper report 1.zip"), 0);
        assert!(u.contains("Clipper%20report%201.zip"));
        assert!(u.len() <= super::URL_MAX);
    }

    #[test]
    fn obs_audio_lines_pick_wasapi() {
        let d = crate::testutil::TempDir::new("obs-audio");
        let logs = crate::obs::config::ObsPaths::resolve(&d).config.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("2026-12-16 21-00-00.txt"), "21:00:00.001: Loading module: win-wasapi.dll\n\
21:00:01.002: [win-wasapi: 'Discord'] update settings:\n21:00:01.002: \texecutable: Discord.exe\n21:00:01.002: \ttitle: secret\n\
21:00:01.003: something else\n21:00:02.000: [WASAPISource::TryInitialize]:[Discord] Failed to activate: 0x80070005\n").unwrap();
        let s = super::obs_audio_lines(&d, 10);
        assert!(s.contains("update settings") && s.contains("executable: Discord.exe") && s.contains("0x80070005"), "{s}");
        assert!(!s.contains("secret") && !s.contains("something else"), "{s}");
    }

    #[test]
    fn tail_starts_at_a_line() {
        let dir = std::env::temp_dir().join(format!("clipper-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.log");
        std::fs::write(&f, "first line\nsecond line\nthird é line\n").unwrap();
        assert_eq!(tail(&f, 1000).unwrap(), "first line\nsecond line\nthird é line\n");
        assert_eq!(tail(&f, 20).unwrap(), "third é line\n");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
