//! "Report a problem": one zip, sent from the app to Clipper's own address (`server/reports`,
//! a Cloudflare Worker that keeps it for 90 days). Nothing to do for the user: no browser, no account
//! (until 0.10.0-test.23 it was a GitHub issue to finish by hand).
//! In the zip: what the user wrote, a status summary with an "Audio check" (per audio source: active,
//! muted, target, loudest level), clipper.log, the newest OBS logs and crash reports, and pictures and videos (made smaller to fit).
//! Personal details are taken out of the texts first (`redact`).
//! (0.9.0: the owner's Todoist route was removed, owner 2026-12-21; `forget_todoist`
//!   deletes a token left by older versions.)

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

/// Older versions kept the owner's Todoist token here.
pub fn forget_todoist(data_dir: &Path) {
    let _ = std::fs::remove_file(data_dir.join("todoist-token"));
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

/// The end of clipper.log. It starts empty again at 2 MB: then the one before it goes along too.
fn clipper_log(path: &Path, max: usize) -> Option<String> {
    let new = tail(path, max)?;
    let old = if new.len() < max / 2 { tail(&path.with_extension("old.log"), max - new.len()) } else { None };
    Some(old.unwrap_or_default() + &new)
}

/// What OBS's audio capture (win-wasapi) wrote in its newest log: the last lines about it,
/// with their indented detail lines. Window titles are left out (they can be personal).
#[cfg_attr(not(windows), allow(dead_code))]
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
#[cfg_attr(not(windows), allow(dead_code))]
fn newest_obs_log(data_dir: &Path) -> Option<PathBuf> {
    let dir = crate::obs::config::ObsPaths::resolve(data_dir).config.join("logs");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Released versions keep sending here: this address must stay.
const SERVER: &str = "https://clipper.jeremyklootwijk.nl/report";

/// Remove what must not end up in a report: the Windows user name in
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
            // The same in Clipper's own lines (`window "…")`, `Game Capture → …`): any title, also with quotes, and an exe with spaces.
            (Regex::new(r#"(?m)(window "|→ )[^\n]*:([^:\n]+):([^:\n]+\.(?i:exe))("\)|$)"#).unwrap(), "${1}<window>:${2}:${3}${4}"),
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

/// Pictures and videos a report may carry. The server takes 25 MB, logs included.
pub const FILES_MAX: usize = 6;
const FILES_MB: f64 = 20.0;

pub fn is_video(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["mp4", "mkv", "mov"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Pictures pasted in a report, in the data folder until it is sent.
pub const PASTED: &str = "report-pasted";

pub fn takes(p: &Path) -> bool {
    is_video(p) || p.extension().is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Checks the picked files: existing pictures and videos, not too many, the pictures not too big.
/// Also gives the MB that each video may take: what the pictures leave, shared equally.
pub fn check_files(paths: &[String]) -> Result<(Vec<PathBuf>, f64)> {
    if paths.len() > FILES_MAX {
        bail!("{}", crate::i18n::tf("At most {n} files", &[("n", &FILES_MAX)]));
    }
    let (mut pictures, mut videos) = (0.0, 0.0);
    let files = paths.iter().map(|p| {
        let p = PathBuf::from(p);
        anyhow::ensure!(takes(&p), "{}", crate::i18n::tf("{name} is not a picture or a video", &[("name", &p.display())]));
        let size = std::fs::metadata(&p).with_context(|| crate::i18n::tf("{name} is gone", &[("name", &p.display())]))?.len() as f64 / 1e6;
        if is_video(&p) { videos += 1.0 } else { pictures += size }
        Ok(p)
    }).collect::<Result<Vec<_>>>()?;
    let left = ((FILES_MB - pictures) / f64::max(videos, 1.0)).floor();
    anyhow::ensure!(pictures <= FILES_MB && (videos == 0.0 || left >= 1.0), "{}", crate::i18n::t("The pictures are bigger than 20 MB together"));
    Ok((files, left))
}

/// Everything of a report in one zip, texts redacted.
pub fn report_zip(data_dir: &Path, text: &str, summary: &str, files: &[PathBuf]) -> Result<Vec<u8>> {
    use std::io::Write;
    let obs = crate::obs::config::ObsPaths::resolve(data_dir).config;
    let mut parts: Vec<(String, String)> = vec![("report.txt".into(), redact(text)), ("status.txt".into(), redact(summary))];
    if let Some(log) = crate::log::path().and_then(|p| clipper_log(p, 2_000_000)) {
        parts.push(("clipper.log".into(), redact(&log)));
    }
    for (folder, name) in [("logs", "obs-logs"), ("crashes", "obs-crashes")] {
        for p in newest(&obs.join(folder), "txt", 3) {
            if let Some(t) = tail(&p, 1_000_000) {
                parts.push((format!("{name}/{}", p.file_name().unwrap_or_default().to_string_lossy()), redact(&t)));
            }
        }
    }
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in &parts {
        zip.start_file(name.as_str(), opts)?;
        zip.write_all(text.as_bytes())?;
    }
    for (n, p) in files.iter().enumerate() {
        // Not the file's own name: that can be personal too.
        zip.start_file(format!("file-{}.{}", n + 1, p.extension().unwrap_or_default().to_string_lossy().to_lowercase()), opts)?;
        zip.write_all(&std::fs::read(p).with_context(|| crate::i18n::tf("{name} is gone", &[("name", &p.display())]))?)?;
    }
    Ok(zip.finish()?.into_inner())
}

pub async fn send(text: &str, zip: Vec<u8>) -> Result<()> {
    // The test with the real app (scripts/linux-test.py) has a server of its own.
    let own = if cfg!(debug_assertions) { std::env::var("CLIPPER_DEV_REPORTS").ok() } else { None };
    send_to(own.as_deref().unwrap_or(SERVER), text, zip).await
}

async fn send_to(url: &str, text: &str, zip: Vec<u8>) -> Result<()> {
    let start: String = redact(text).chars().take(200).collect();
    let r = reqwest::Client::builder()
        .user_agent(concat!("Clipper/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(300)) // 20 MB of files on a slow line
        .build()?
        .post(url)
        .header("x-clipper-version", format!("{}%20{}", env!("CARGO_PKG_VERSION"), std::env::consts::OS))
        .header("x-clipper-text", url_encode(&start))
        .body(zip)
        .send()
        .await
        .map_err(|e| {
            crate::clog!("ERROR problem report: {e:?}");
            anyhow::anyhow!(crate::i18n::t("no connection"))
        })?;
    if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        bail!("{}", crate::i18n::t("Too many reports at once. Try again in a minute."));
    }
    r.error_for_status().map_err(|e| {
        crate::clog!("ERROR problem report: {e}");
        anyhow::anyhow!(crate::i18n::t("try again later"))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_log_that_just_started_again_brings_the_old_one() {
        let d = crate::testutil::TempDir::new("report-log");
        let log = d.join("clipper.log");
        assert_eq!(super::clipper_log(&log, 100), None);
        std::fs::write(&log, "new\n").unwrap();
        assert_eq!(super::clipper_log(&log, 100).unwrap(), "new\n");
        std::fs::write(d.join("clipper.old.log"), "first\nold\n").unwrap();
        assert_eq!(super::clipper_log(&log, 100).unwrap(), "first\nold\nnew\n");
        assert_eq!(super::clipper_log(&log, 10).unwrap(), "old\nnew\n");
    }

    #[test]
    fn redacts_awkward_titles() {
        let log = "a game detected: X (pid 1, window \"Chat with \"Bob\" now:Some[Class;1]:My App.exe\")\nb Game Capture → Bob: hi:Class:My App.exe\nc renamed a → b.mp4\n";
        assert_eq!(super::redact(log), "a game detected: X (pid 1, window \"<window>:Some[Class;1]:My App.exe\")\nb Game Capture → <window>:Class:My App.exe\nc renamed a → b.mp4\n");
    }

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
    fn files_are_checked() {
        let dir = std::env::temp_dir().join(format!("clipper-pics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.PNG");
        std::fs::write(&png, b"x").unwrap();
        let exe = dir.join("b.exe");
        std::fs::write(&exe, b"x").unwrap();
        let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let sized = |name: &str, mb: u64| { let p = dir.join(name); std::fs::File::create(&p).unwrap().set_len(mb * 1_000_000).unwrap(); s(&p) };
        let (clip, half, full) = (sized("c.mp4", 300), sized("half.png", 10), sized("full.jpg", 20));
        assert_eq!(super::check_files(&[s(&png)]).unwrap().0.len(), 1);
        assert!(super::check_files(&[s(&exe)]).is_err());
        assert!(super::check_files(&[s(&dir.join("gone.png"))]).is_err());
        assert!(super::check_files(&vec![s(&png); super::FILES_MAX + 1]).is_err());
        assert_eq!(super::check_files(&[clip.clone()]).unwrap().1, 20.0);
        assert_eq!(super::check_files(&[clip.clone(), clip.clone(), half]).unwrap().1, 5.0);
        assert!(super::check_files(&[full.clone()]).is_ok());
        assert!(super::check_files(&[full.clone(), clip]).is_err());
        assert!(super::check_files(&[full.clone(), full]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn report_zip_holds_redacted_texts_and_files() {
        let d = crate::testutil::TempDir::new("report-zip");
        let pic = d.join("stann.PNG");
        std::fs::write(&pic, b"pixels").unwrap();
        let z = report_zip(&d.join("data"), r"it broke in C:\Users\stann\x", r"clips in C:\Users\stann\Videos", &[pic]).unwrap();
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        let mut read = |n: &str| { let mut s = String::new(); std::io::Read::read_to_string(&mut a.by_name(n).unwrap(), &mut s).unwrap(); s };
        assert_eq!(read("report.txt"), r"it broke in C:\Users\<user>\x");
        assert_eq!(read("status.txt"), r"clips in C:\Users\<user>\Videos");
        assert_eq!(read("file-1.png"), "pixels");
    }

    /// A server that gives one answer; returns what it was sent.
    async fn sent(answer: &'static str) -> (Result<()>, String) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/report", l.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut c, _) = l.accept().await.unwrap();
            let mut got = vec![];
            while !got.ends_with(b"THE-ZIP") {
                let mut b = [0; 4096];
                let n = c.read(&mut b).await.unwrap();
                assert!(n > 0, "closed too early");
                got.extend_from_slice(&b[..n]);
            }
            c.write_all(format!("HTTP/1.1 {answer}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").as_bytes()).await.unwrap();
            String::from_utf8_lossy(&got).into_owned()
        });
        (send_to(&url, "Één\nprobleem", b"THE-ZIP".to_vec()).await, server.await.unwrap())
    }

    #[tokio::test]
    async fn report_is_sent() {
        let (r, got) = sent("201 Created").await;
        r.unwrap();
        assert!(got.contains("content-length: 7") && got.contains("x-clipper-text: %C3%89%C3%A9n%0Aprobleem"), "{got}");
        assert!(sent("429 Too Many Requests").await.0.unwrap_err().to_string().contains("minute"));
        assert!(sent("500 Oops").await.0.is_err());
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
