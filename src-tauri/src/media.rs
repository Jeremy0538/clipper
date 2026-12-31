//! Linux: clips for the page's <video>. WebKitGTK can't seek in files from the
//! asset protocol, so they come from a small HTTP server with byte ranges. Only on
//! 127.0.0.1, under a random path, and only files the asset scope allows.

use std::{io::SeekFrom, path::PathBuf};
use tauri::{AppHandle, Manager};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

/// Starts the server and gives the address files are under.
pub fn start(app: &AppHandle) -> std::io::Result<String> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let token = format!("{:032x}", rand::random::<u128>());
    let (app, prefix) = (app.clone(), format!("/{token}"));
    tauri::async_runtime::spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
        loop {
            match listener.accept().await {
                Ok((s, _)) => {
                    let (app, prefix) = (app.clone(), prefix.clone());
                    tauri::async_runtime::spawn(async move { let _ = serve(app, prefix, s).await; });
                }
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(200)).await,
            }
        }
    });
    Ok(format!("http://127.0.0.1:{port}/{token}"))
}

async fn serve(app: AppHandle, prefix: String, stream: TcpStream) -> std::io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read.take(16 * 1024)).lines();
    let first = lines.next_line().await?.unwrap_or_default();
    let mut range = None;
    while let Some(l) = lines.next_line().await? {
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.eq_ignore_ascii_case("range") {
                range = Some(v.trim().to_string());
            }
        }
    }
    let mut words = first.split(' ');
    let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let path = target.strip_prefix(&prefix).and_then(decode).and_then(|p| std::fs::canonicalize(p).ok())
        .filter(|p| p.is_file() && app.asset_protocol_scope().is_allowed(p));
    let Some(path) = path.filter(|_| matches!(method, "GET" | "HEAD")) else {
        return write.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    };
    let mut file = tokio::fs::File::open(&path).await?;
    let len = file.metadata().await?.len();
    let kind = match path.extension().and_then(|e| e.to_str()) { Some("mkv") => "video/x-matroska", Some("mp3") => "audio/mpeg", Some("wav") => "audio/wav", Some("ogg" | "opus") => "audio/ogg", Some("flac") => "audio/flac", _ => "video/mp4" };
    let part = match range.as_deref().map(|r| parse_range(r, len)) {
        Some(None) => {
            return write.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
        }
        Some(p) => p,
        None => None,
    };
    let (start, end) = part.unwrap_or((0, len.saturating_sub(1)));
    let size = if len == 0 { 0 } else { end - start + 1 };
    let status = if part.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {start}-{end}/{len}") } else { "200 OK".into() };
    write.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {size}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").as_bytes()).await?;
    if method == "GET" {
        file.seek(SeekFrom::Start(start)).await?;
        tokio::io::copy(&mut file.take(size), &mut write).await?;
    }
    Ok(())
}

/// "bytes=5-9", "bytes=5-" or "bytes=-5" as first and last byte.
fn parse_range(s: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = s.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (start, end) = match (a.is_empty(), b.is_empty()) {
        (true, _) => (len.saturating_sub(b.parse().ok()?), len.checked_sub(1)?),
        (false, true) => (a.parse().ok()?, len.checked_sub(1)?),
        _ => (a.parse().ok()?, b.parse::<u64>().ok()?.min(len.checked_sub(1)?)),
    };
    (start <= end).then_some((start, end))
}

pub fn decode(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ranges_and_names() {
        use super::*;
        assert_eq!(parse_range("bytes=0-", 10), Some((0, 9)));
        assert_eq!(parse_range("bytes=2-50", 10), Some((2, 9)));
        assert_eq!(parse_range("bytes=-3", 10), Some((7, 9)));
        assert_eq!(parse_range("bytes=10-", 10), None);
        assert_eq!(parse_range("bytes=0-", 0), None);
        assert_eq!(decode("/a%20b/%C3%A9.mp4"), Some(PathBuf::from("/a b/é.mp4")));
        assert_eq!(decode("/a%2"), None);
    }
}
