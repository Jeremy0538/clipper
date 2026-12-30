//! Clips straight from PC to PC (0.10): the connection and what is said over it.
//! iroh finds the other PC by its public key (the editor's code), makes a direct
//! encrypted connection and falls back to a slow public relay. Nothing is stored
//! online. The sender's queue is outbox.rs, what the editor keeps is inbox.rs.
//!
//! One connection: the first stream is Hello → Gate (may this friend send?), then a
//! stream per clip: Offer → Reply → the bytes → Done.

use crate::inbox::{Inbox, Taken};
use anyhow::{bail, Context, Result};
use iroh::{
    endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream},
    Endpoint, EndpointAddr, EndpointId, RelayMap, RelayMode, SecretKey,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::HashMap, path::Path, sync::{Arc, Mutex}, time::Duration};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

const ALPN: &[u8] = b"clipper/clips/1";
/// iroh's free servers, without the one in the east of America. A server does two things:
/// it passes on data, and it tells a PC its own internet address (UDP 7842), without which
/// there is no direct connection. Measured 2026-12-23: us-east could not be reached at all
/// (a Dutch editor sat on it: requests never arrived), and Frankfurt and Asia passed on data
/// but told no address, so with Frankfurt alone (test.5) every clip went the slow way. More
/// than one, so one that is half broken doesn't matter; iroh takes the nearest that answers.
fn relay() -> RelayMode {
    use iroh::defaults::prod::{default_ap_relay, default_eu_relay, default_na_west_relay};
    RelayMode::Custom(RelayMap::from_iter([default_eu_relay(), default_na_west_relay(), default_ap_relay()]))
}
const CHUNK: usize = 256 * 1024;
/// Biggest message (an offer with the game's picture in it).
const MAX_MSG: usize = 1024 * 1024;
const ANSWER: Duration = Duration::from_secs(20);
/// Checking a huge file on a slow drive takes a while; the connection is kept alive meanwhile.
const CHECKING: Duration = Duration::from_secs(20 * 60);

#[derive(Serialize, Deserialize)]
struct Hello {
    name: String,
    /// The editor brings a finished video to a clipper, instead of a friend with clips.
    #[serde(default)]
    video: bool,
    /// Finished videos (their sha) this friend has put on YouTube.
    #[serde(default)]
    uploaded: Vec<String>,
    /// The six digits this friend sees while the editor hasn't allowed them (`new_check`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    check: String,
}

/// The second step of connecting: six digits on the friend's screen, which the friend tells the
/// editor outside Clipper and the editor types in. So the editor knows that the PC asking is
/// that friend's, and not someone who found the editor's code and uses the friend's name.
pub fn new_check() -> String {
    let b = SecretKey::generate().to_bytes();
    format!("{:06}", u64::from_le_bytes(b[..8].try_into().unwrap()) % 1_000_000)
}

/// What the editor says to a friend who connects.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Gate {
    Allowed,
    /// The editor hasn't clicked Allow yet.
    Waiting,
    Refused,
    /// This Clipper is not an editor (any more).
    Closed,
}

/// A clip the sender has ready. The receiver makes its own file name from it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Offer {
    pub sha: String,
    pub size: u64,
    pub ext: String,
    pub game: String,
    /// When it was made (seconds since epoch).
    pub made: u64,
    /// The game's picture, a small PNG (base64), so the editor needs no games.
    pub icon: Option<String>,
    /// This file is the camera of a clip that went before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraOf>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CameraOf {
    /// The clip's sha256.
    pub clip: String,
    /// Its first frame, in seconds from the clip's start.
    pub offset: f64,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "say", rename_all = "lowercase")]
enum Reply {
    Send { offset: u64 },
    Have,
    Wait { why: String },
}

#[derive(Serialize, Deserialize)]
struct Done {
    ok: bool,
}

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
    if n > MAX_MSG {
        bail!("message too long");
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b).await?;
    Ok(serde_json::from_slice(&b)?)
}

pub fn sha_of(p: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let (mut f, mut h, mut buf) = (std::fs::File::open(p)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The editor's code as pasted (spaces and line breaks don't matter).
pub fn parse_code(s: &str) -> Option<EndpointId> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (s.len() == 64).then(|| s.to_ascii_lowercase().parse().ok()).flatten()
}

/// For the log: how a clip travels, and how many direct ways were tried.
pub fn ways(c: &Connection) -> String {
    let direct = c.paths().iter().filter(|p| !p.is_relay()).count();
    match route(c) {
        "direct" => "directly".into(),
        "relay" => format!("through the slow server, {direct} direct way(s) known"),
        _ => "no way yet".into(),
    }
}

/// "direct", "relay" (iroh's slow free server) or "" (not known yet).
pub fn route(c: &Connection) -> &'static str {
    let paths = c.paths();
    let r = match paths.iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => "relay",
        Some(_) => "direct",
        None => "",
    };
    r
}

/// This PC's end. The network is only touched once something uses it.
pub struct Node {
    key: SecretKey,
    ep: tokio::sync::Mutex<Option<Endpoint>>,
    inbox: Arc<Inbox>,
    /// Finished videos from this clipper's editor.
    videos: Arc<Inbox>,
    /// Told which videos a friend has uploaded.
    pub uploaded: std::sync::OnceLock<Box<dyn Fn(Vec<String>) + Send + Sync>>,
    /// Tests: no servers, addresses given by hand.
    local: bool,
    known: Mutex<HashMap<EndpointId, EndpointAddr>>,
}

impl Node {
    /// The key is this PC's identity: friends keep the editor's code, the editor keeps his friends.
    pub fn new(data_dir: &Path, inbox: Arc<Inbox>, videos: Arc<Inbox>) -> Result<Arc<Self>> {
        let f = data_dir.join("share-key");
        let have = match std::fs::read(&f) {
            // Not a new key when the file is there but can't be read: that loses every friend.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).context("this PC's key for sharing can't be read"),
            r => r.ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok()),
        };
        let key = match have {
            Some(b) => SecretKey::from_bytes(&b),
            None => {
                let k = SecretKey::generate();
                std::fs::write(&f, k.to_bytes())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600));
                }
                k
            }
        };
        Ok(Self::with(key, inbox, videos, false))
    }

    fn with(key: SecretKey, inbox: Arc<Inbox>, videos: Arc<Inbox>, local: bool) -> Arc<Self> {
        Arc::new(Self { key, ep: Default::default(), inbox, videos, uploaded: Default::default(), local, known: Default::default() })
    }

    /// The code friends paste.
    pub fn code(&self) -> String {
        self.key.public().to_string()
    }

    /// The connection to the network, made at the first use. From then on friends can reach this PC.
    pub async fn open(self: &Arc<Self>) -> Result<Endpoint> {
        let mut slot = self.ep.lock().await;
        if let Some(ep) = slot.as_ref().filter(|e| !e.is_closed()) {
            return Ok(ep.clone());
        }
        let t = QuicTransportConfig::builder()
            .keep_alive_interval(Duration::from_secs(5))
            .max_idle_timeout(Some(Duration::from_secs(20).try_into()?))
            .build();
        let b = if self.local { Endpoint::builder(presets::Minimal) } else { Endpoint::builder(presets::N0).relay_mode(relay()) };
        // The test between two PCs, with only the slow server in between.
        let b = if cfg!(test) && std::env::var_os("P2P_RELAY").is_some() { b.clear_ip_transports() } else { b };
        let ep = b.transport_config(t).alpns(vec![ALPN.to_vec()]).secret_key(self.key.clone()).bind().await?;
        *slot = Some(ep.clone());
        if !self.local {
            let ep = ep.clone();
            tokio::spawn(async move {
                let ok = tokio::time::timeout(Duration::from_secs(20), ep.online()).await.is_ok();
                crate::clog!("clips from PC to PC: {}", if ok { "connected to the server" } else { "ERROR the server can't be reached" });
                // Why a direct connection may fail, without addresses. The first report comes
                // before the answers are in.
                use iroh::Watcher;
                tokio::time::sleep(Duration::from_secs(10)).await;
                let known = ep.net_report().get().is_some_and(|r| r.global_v4.is_some() || r.global_v6.is_some());
                crate::clog!("clips from PC to PC: {}", if known { "this PC's internet address is known, direct connections are possible" }
                    else { "ERROR no server told this PC's internet address (UDP blocked by a VPN or firewall, or the servers fail)" });
            });
        }
        let (me, server) = (self.clone(), ep.clone());
        tokio::spawn(async move {
            // Strangers can connect too: only so many at once, and never in the place of a friend.
            let (slots, strangers) = (Arc::new(tokio::sync::Semaphore::new(64)), Arc::new(tokio::sync::Semaphore::new(16)));
            while let Some(inc) = server.accept().await {
                let Ok(slot) = slots.clone().try_acquire_owned() else { inc.refuse(); continue };
                let (me, strangers) = (me.clone(), strangers.clone());
                tokio::spawn(async move {
                    let Ok(Ok(c)) = tokio::time::timeout(ANSWER, async { inc.await }).await else { return };
                    drop(slot);
                    let id = c.remote_id().to_string();
                    let _place = if me.inbox.may_send(&id) || me.videos.may_send(&id) { None } else {
                        let Ok(p) = strangers.try_acquire_owned() else { return c.close(0u32.into(), b"busy") };
                        Some(p)
                    };
                    if let Err(e) = me.serve(&c).await {
                        // A friend's PC going to sleep is normal: only the reason, once in a while.
                        crate::log::once("clips from friends", &format!("a friend's connection ended: {e:#}"));
                    }
                });
            }
        });
        Ok(ep)
    }

    /// Whether iroh's server can be reached (it is how the PCs find each other).
    pub async fn online(self: &Arc<Self>) -> bool {
        let Ok(ep) = self.open().await else { return false };
        tokio::time::timeout(Duration::from_secs(15), ep.online()).await.is_ok()
    }

    pub async fn connect(self: &Arc<Self>, id: EndpointId) -> Result<Connection> {
        let ep = self.open().await?;
        let to = self.known.lock().unwrap().get(&id).cloned().unwrap_or_else(|| id.into());
        Ok(tokio::time::timeout(ANSWER, ep.connect(to, ALPN)).await.context("no answer")??)
    }

    // ---------- the editor's side ----------

    async fn serve(&self, c: &Connection) -> Result<()> {
        let from = c.remote_id().to_string();
        let (gate, inbox) = tokio::time::timeout(ANSWER, async {
            let (mut tx, mut rx) = c.accept_bi().await?;
            let hello: Hello = get(&mut rx).await?;
            // A video only comes from the editor this clipper chose: nobody can ask.
            let inbox = if hello.video { &self.videos } else { &self.inbox };
            let gate = if hello.video && !inbox.may_send(&from) { Gate::Closed } else { inbox.greet(&from, &hello.name, &hello.check) };
            put(&mut tx, &gate).await?;
            tx.finish()?;
            if gate == Gate::Allowed && !hello.uploaded.is_empty() {
                if let Some(f) = self.uploaded.get() { f(hello.uploaded) }
            }
            anyhow::Ok((gate, inbox))
        })
        .await
        .context("no hello")??;
        if gate != Gate::Allowed {
            let _ = tokio::time::timeout(ANSWER, c.closed()).await; // until the answer has arrived
            return Ok(());
        }
        let conn = c.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = conn.closed() => {}
                _ = tokio::time::sleep(Duration::from_secs(10)) => crate::log::once("route in", &format!("clips come in {}", ways(&conn))),
            }
        });
        // Until the friend has nothing more to send.
        while let Ok((tx, rx)) = c.accept_bi().await {
            self.take(inbox, &from, tx, rx).await?;
        }
        Ok(())
    }

    async fn take(&self, inbox: &Arc<Inbox>, from: &str, mut tx: SendStream, mut rx: RecvStream) -> Result<()> {
        let o: Offer = get(&mut rx).await?;
        let mut part = match inbox.offer(from, &o)? {
            Taken::Have => {
                put(&mut tx, &Reply::Have).await?;
                return Ok(tx.finish()?);
            }
            Taken::Wait(why) => {
                put(&mut tx, &Reply::Wait { why: why.into() }).await?;
                return Ok(tx.finish()?);
            }
            Taken::Take(p) => p,
        };
        let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(&part.file).await?;
        let mut at = f.metadata().await?.len();
        if at > o.size {
            f.set_len(0).await?;
            at = 0;
        }
        put(&mut tx, &Reply::Send { offset: at }).await?;
        let mut buf = vec![0; CHUNK];
        while at < o.size {
            let Some(n) = rx.read(&mut buf).await? else { bail!("cut off") };
            if at + n as u64 > o.size {
                bail!("more than was offered");
            }
            f.write_all(&buf[..n]).await?;
            at += n as u64;
            part.progress(at);
            if !inbox.may_send(from) {
                bail!("removed as a friend");
            }
        }
        f.flush().await?;
        f.sync_all().await?;
        drop(f);
        let ok = tokio::task::spawn_blocking(move || part.finish()).await??;
        put(&mut tx, &Done { ok }).await?;
        Ok(tx.finish()?)
    }
}

// ---------- the clipper's side ----------

pub async fn greet(c: &Connection, name: &str, check: &str, video: bool, uploaded: Vec<String>) -> Result<Gate> {
    tokio::time::timeout(ANSWER, async {
        let (mut tx, mut rx) = c.open_bi().await?;
        put(&mut tx, &Hello { name: name.into(), video, uploaded, check: check.into() }).await?;
        tx.finish()?;
        get(&mut rx).await
    })
    .await
    .context("no answer")?
}

#[derive(Debug, PartialEq)]
pub enum Given {
    Arrived,
    /// Not now: "disk" (the editor's drive is full) or "busy".
    Wait(String),
    /// `go_on` said no (a game started, taken out of the queue).
    Stopped,
    /// The content was not what was offered.
    Broken,
}

pub async fn give(c: &Connection, o: &Offer, file: &Path, go_on: impl Fn() -> bool, progress: impl Fn(u64)) -> Result<Given> {
    let mut f = tokio::fs::File::open(file).await?;
    let (mut tx, mut rx) = c.open_bi().await?;
    put(&mut tx, o).await?;
    let mut at = match tokio::time::timeout(ANSWER, get(&mut rx)).await.context("no answer")?? {
        Reply::Have => return Ok(Given::Arrived),
        Reply::Wait { why } => return Ok(Given::Wait(why)),
        Reply::Send { offset } => offset,
    };
    f.seek(std::io::SeekFrom::Start(at)).await?;
    let mut buf = vec![0; CHUNK];
    while at < o.size {
        if !go_on() {
            let _ = tx.reset(0u32.into());
            return Ok(Given::Stopped);
        }
        let n = f.read(&mut buf).await?;
        if n == 0 {
            bail!("the file is shorter than it was");
        }
        let n = n.min((o.size - at) as usize);
        tx.write_all(&buf[..n]).await?;
        at += n as u64;
        progress(at);
    }
    tx.finish()?;
    let d: Done = tokio::time::timeout(CHECKING, get(&mut rx)).await.context("no answer")??;
    Ok(if d.ok { Given::Arrived } else { Given::Broken })
}

#[cfg(test)]
pub mod testing {
    use super::*;
    /// A node without servers that knows the others by address.
    pub fn node(inbox: Arc<Inbox>, videos: Arc<Inbox>) -> Arc<Node> {
        Node::with(SecretKey::generate(), inbox, videos, true)
    }
    pub async fn meet(a: &Arc<Node>, b: &Arc<Node>) {
        let addr = b.open().await.unwrap().addr();
        a.known.lock().unwrap().insert(b.key.public(), addr);
    }
    pub async fn unplug(n: &Arc<Node>) {
        if let Some(ep) = n.ep.lock().await.take() {
            ep.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn more_than_one_server_but_not_the_broken_one() {
        let iroh::RelayMode::Custom(m) = super::relay() else { panic!("not our own choice") };
        let urls: Vec<iroh::RelayUrl> = m.urls();
        assert!(urls.len() == 3 && !urls.iter().any(|u| u.to_string().contains("use1-1")), "{urls:?}");
    }

    use super::*;

    #[test]
    fn a_code_survives_pasting() {
        let id = SecretKey::generate().public();
        let s = id.to_string();
        assert_eq!(parse_code(&format!("  {}\n{} ", &s[..30], s[30..].to_uppercase())), Some(id));
        for bad in ["", "hello", &s[1..], &format!("{s}0"), &"zz".repeat(32)] {
            assert_eq!(parse_code(bad), None, "{bad}");
        }
    }
}
