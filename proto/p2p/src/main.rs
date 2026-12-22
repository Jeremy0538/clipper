//! Proof for Clipper 0.10: clips straight from PC to PC, several senders to one receiver.
//! The code is the receiver's public key; the connection is encrypted end to end.
//! A sender waits until the receiver is there and goes on where it was cut off.
use std::{collections::HashSet, io::Write, path::{Path, PathBuf}, sync::{Arc, Mutex}, time::{Duration, Instant}};

use anyhow::{bail, Context, Result};
use iroh::{endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream}, Endpoint, EndpointId, SecretKey};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

#[cfg(windows)]
mod camera;

const ALPN: &[u8] = b"clipper/send-test/1";
const CHUNK: usize = 256 * 1024;

#[derive(Serialize, Deserialize)]
struct Offer { name: String, size: u64, sha: String }
#[derive(Serialize, Deserialize)]
struct Answer { offset: u64, have: bool }
#[derive(Serialize, Deserialize)]
struct Done { ok: bool }

async fn put<T: Serialize>(s: &mut SendStream, v: &T) -> Result<()> {
    let b = serde_json::to_vec(v)?;
    s.write_all(&(b.len() as u32).to_be_bytes()).await?;
    s.write_all(&b).await?;
    Ok(())
}
async fn get<T: DeserializeOwned>(r: &mut RecvStream) -> Result<T> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n).await?;
    let n = u32::from_be_bytes(n) as usize;
    if n > 64 * 1024 { bail!("message too long") }
    let mut b = vec![0; n];
    r.read_exact(&mut b).await?;
    Ok(serde_json::from_slice(&b)?)
}

fn say(s: impl AsRef<str>) { println!("{}", s.as_ref()); let _ = std::io::stdout().flush(); }

fn sha_of(p: &Path) -> Result<String> {
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(p)?, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// How the two PCs reach each other now: straight, or through iroh's server.
fn route(c: &Connection) -> String {
    let paths = c.paths();
    let r = match paths.iter().find(|p| p.is_selected()) {
        Some(p) => format!("{}, {} ms", if p.is_relay() { "THROUGH THE SERVER" } else { "DIRECT" }, p.rtt().as_millis()),
        None => "no route yet".into(),
    };
    r
}

async fn endpoint(key: Option<SecretKey>, relay_only: bool) -> Result<Endpoint> {
    let t = QuicTransportConfig::builder()
        .keep_alive_interval(Duration::from_secs(5))
        .max_idle_timeout(Some(Duration::from_secs(20).try_into()?))
        .build();
    let mut b = Endpoint::builder(presets::N0).transport_config(t).alpns(vec![ALPN.to_vec()]);
    if let Some(k) = key { b = b.secret_key(k) }
    if relay_only { b = b.clear_ip_transports() }
    Ok(b.bind().await?)
}

fn my_key(dir: &Path) -> Result<SecretKey> {
    let f = dir.join("test-key");
    if let Ok(b) = std::fs::read(&f) {
        if let Ok(b) = <[u8; 32]>::try_from(b.as_slice()) { return Ok(SecretKey::from_bytes(&b)) }
    }
    let k = SecretKey::generate();
    std::fs::write(&f, k.to_bytes())?;
    Ok(k)
}

async fn receive(dir: PathBuf, relay_only: bool) -> Result<()> {
    std::fs::create_dir_all(&dir)?;
    let ep = endpoint(Some(my_key(&dir)?), relay_only).await?;
    if tokio::time::timeout(Duration::from_secs(20), ep.online()).await.is_err() { say("No contact with iroh's server yet; is the internet on?") }
    say(format!("Files arrive in: {}\n\nCODE: {}\n\nGive the code to the sender and keep this window open.", dir.display(), ep.id()));
    let busy: Arc<Mutex<HashSet<String>>> = Default::default();
    while let Some(inc) = ep.accept().await {
        let (dir, busy) = (dir.clone(), busy.clone());
        tokio::spawn(async move {
            let who = |c: &Connection| c.remote_id().to_string()[..6].to_string();
            let Ok(c) = inc.await else { return };
            let id = who(&c);
            if let Err(e) = take(&c, &dir, &busy, &id).await { say(format!("[{id}] stopped: {e:#}")) }
        });
    }
    Ok(())
}

/// Frees the file for the next try, also when the connection breaks.
struct Busy(Arc<Mutex<HashSet<String>>>, String);
impl Drop for Busy { fn drop(&mut self) { self.0.lock().unwrap().remove(&self.1); } }

async fn take(c: &Connection, dir: &Path, busy: &Arc<Mutex<HashSet<String>>>, id: &str) -> Result<()> {
    let (mut tx, mut rx) = c.accept_bi().await?;
    let o: Offer = get(&mut rx).await?;
    if o.sha.len() != 64 || !o.sha.bytes().all(|b| b.is_ascii_hexdigit()) { bail!("bad offer") }
    // the sender picks the name: keep only plain characters, never a path
    let name: String = o.name.chars().map(|c| if c.is_alphanumeric() || " .-_()".contains(c) { c } else { '_' }).take(120).collect();
    let name = name.trim_matches(['.', ' ']).to_string();
    let whole = dir.join(format!("{} {}", &o.sha[..8], name));
    if !busy.lock().unwrap().insert(o.sha.clone()) { bail!("this file is already coming in") }
    let _busy = Busy(busy.clone(), o.sha.clone());
    let known = dir.join(format!("{}.have", o.sha));   // by content: another name is still the same file
    if known.exists() {
        put(&mut tx, &Answer { offset: o.size, have: true }).await?;
        tx.finish()?;
        say(format!("[{id}] {name}: already here, not taken twice"));
        c.closed().await;
        return Ok(());
    }
    let part = dir.join(format!("{}.part", o.sha));
    let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(&part).await?;
    let mut at = f.metadata().await?.len();
    if at > o.size { f.set_len(0).await?; at = 0 }
    say(format!("[{id}] {name}, {} MB{}", o.size / 1_000_000, if at > 0 { format!(", going on at {} MB", at / 1_000_000) } else { String::new() }));
    put(&mut tx, &Answer { offset: at, have: false }).await?;
    let (from, t0, mut told) = (at, Instant::now(), Instant::now());
    let mut buf = vec![0; CHUNK];
    while at < o.size {
        let Some(n) = rx.read(&mut buf).await? else { bail!("cut off") };
        if at + n as u64 > o.size { bail!("more than was offered") }
        f.write_all(&buf[..n]).await?;
        at += n as u64;
        if told.elapsed() > Duration::from_secs(5) {
            told = Instant::now();
            say(format!("[{id}] {} % ({})", at * 100 / o.size, route(c)));
        }
    }
    f.flush().await?;
    f.sync_all().await?;
    drop(f);
    let secs = t0.elapsed().as_secs_f64();
    let p = part.clone();
    let ok = tokio::task::spawn_blocking(move || sha_of(&p)).await?? == o.sha;
    if ok { std::fs::rename(&part, &whole)?; std::fs::write(&known, name.as_bytes())? } else { std::fs::remove_file(&part)? }
    say(format!("[{id}] {} {name}: {:.1} MB/s, {}", if ok { "ARRIVED, content checked:" } else { "BROKEN, starting over:" }, (o.size - from) as f64 / 1e6 / secs, route(c)));
    put(&mut tx, &Done { ok }).await?;
    tx.finish()?;
    c.closed().await;
    Ok(())
}

async fn send(code: &str, file: &Path, relay_only: bool) -> Result<()> {
    let id: EndpointId = code.trim().parse().context("that is not a valid code")?;
    let size = std::fs::metadata(file).context("can't open the file")?.len();
    let p = file.to_path_buf();
    let sha = tokio::task::spawn_blocking(move || sha_of(&p)).await??;
    let ep = endpoint(None, relay_only).await?;
    let mut waiting = false;
    loop {
        match give(&ep, id, file, size, &sha).await {
            Ok(true) => break,
            Ok(false) => say("The content was wrong, sending it again"),
            Err(e) => {
                if !waiting { say(format!("Waiting for the other PC ({e:#})")) }
                waiting = true;
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
        }
        waiting = false;
    }
    ep.close().await;
    Ok(())
}

async fn give(ep: &Endpoint, id: EndpointId, file: &Path, size: u64, sha: &str) -> Result<bool> {
    let c = tokio::time::timeout(Duration::from_secs(15), ep.connect(id, ALPN)).await.context("no answer")??;
    let (mut tx, mut rx) = c.open_bi().await?;
    put(&mut tx, &Offer { name: file.file_name().unwrap_or_default().to_string_lossy().into(), size, sha: sha.into() }).await?;
    let a: Answer = get(&mut rx).await?;
    if a.have {
        say("ALREADY THERE: the other PC has this file, nothing sent");
        c.close(0u32.into(), b"done");
        return Ok(true);
    }
    say(format!("Connected ({}){}", route(&c), if a.offset > 0 { format!(", going on at {} MB", a.offset / 1_000_000) } else { String::new() }));
    let mut f = tokio::fs::File::open(file).await?;
    f.seek(std::io::SeekFrom::Start(a.offset)).await?;
    let (mut at, t0, mut told, mut then) = (a.offset, Instant::now(), Instant::now(), a.offset);
    let mut buf = vec![0; CHUNK];
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 { break }
        tx.write_all(&buf[..n]).await?;
        at += n as u64;
        let e = told.elapsed().as_secs_f64();
        if e > 5.0 {
            say(format!("{} %, {:.1} MB/s ({})", at * 100 / size.max(1), (at - then) as f64 / 1e6 / e, route(&c)));
            (told, then) = (Instant::now(), at);
        }
    }
    tx.finish()?;
    let d: Done = get(&mut rx).await?;
    let secs = t0.elapsed().as_secs_f64();
    if d.ok { say(format!("SENT: {} MB in {:.0} s = {:.1} MB/s, {}", (at - a.offset) / 1_000_000, secs, (at - a.offset) as f64 / 1e6 / secs, route(&c))) }
    c.close(0u32.into(), b"done");
    Ok(d.ok)
}

/// A file of random bytes, so nobody has to send a real clip for the test.
fn test_file(path: &Path, mb: u64) -> Result<()> {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos() as u64 | 1;
    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    for _ in 0..mb * 125_000 {
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        f.write_all(&x.to_le_bytes())?;
    }
    Ok(f.flush()?)
}

fn ask(q: &str) -> String {
    print!("{q} "); let _ = std::io::stdout().flush();
    let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s);
    s.trim().trim_matches('"').to_string()
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let relay = a.iter().any(|x| x == "--relay");
    a.retain(|x| x != "--relay");
    let here = std::env::current_exe()?.parent().unwrap().join("clip-send-test-files");
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["receive"] => receive(here, relay).await,
        ["receive", d] => receive(d.into(), relay).await,
        ["send", code, f] => send(code, Path::new(f), relay).await,
        ["testfile", f, mb] => test_file(Path::new(f), mb.parse()?),
        #[cfg(windows)]
        ["camera"] => tokio::task::spawn_blocking(camera::test).await?,
        _ => {
            say("Clipper test: sending clips straight from PC to PC, and reading the camera while Discord uses it\n");
            let pick = ask("1 = receive, 2 = send, 3 = camera test (Windows). Your choice:");
            #[cfg(windows)]
            if pick == "3" {
                let r = tokio::task::spawn_blocking(camera::test).await?;
                if let Err(e) = &r { say(format!("ERROR: {e:#}")) }
                ask("\nPress Enter to close.");
                return r;
            }
            let r = if pick == "2" {
                let code = ask("Paste the code of the other PC:");
                let f = ask("Path of a file, or just Enter for a test file of 1 GB:");
                let f = if f.is_empty() {
                    std::fs::create_dir_all(&here)?;
                    let p = here.join("test file 1 GB.bin");
                    say("Making the test file...");
                    test_file(&p, 1000)?;
                    p
                } else { PathBuf::from(f) };
                send(&code, &f, relay).await
            } else { receive(here, relay).await };
            if let Err(e) = &r { say(format!("ERROR: {e:#}")) }
            ask("\nPress Enter to close.");
            r
        }
    }
}
