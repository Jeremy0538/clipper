//! Clips on their way to the group's editor (0.10). They wait on this PC until the
//! editor's Clipper is there, go on where they were cut off and pause during a game.
//! `<data>/outbox.json` keeps the editor, this user's name and the queue.

use crate::{clips, inbox::{load_json, save_json}, share_p2p::{self, Gate, Given, Node, Offer}};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard},
    time::Duration,
};

/// A clip deleted from the library before it was sent stays here until it has arrived.
const LEAVING: &str = ".outgoing";
/// Sent clips that are remembered (for the mark on their card).
const REMEMBER: usize = 3000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Editor {
    pub id: String,
    pub gate: Gate,
    /// The digits to tell the editor, until they allow this PC ("" = none needed).
    #[serde(default)]
    pub check: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    Sent,
    /// Can't be sent: `why` is "gone" or "damaged".
    Failed,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: u64,
    pub path: String,
    pub game: String,
    pub made: u64,
    pub size: u64,
    /// Worked out when it is its turn.
    #[serde(default)]
    pub sha: String,
    pub state: State,
    #[serde(default)]
    pub why: String,
    /// Deleted from the library: goes to the recycle bin once it has arrived.
    #[serde(default)]
    pub leaving: bool,
    /// The clip's camera, when it goes along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<crate::camera::Cam>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Data {
    name: String,
    editor: Option<Editor>,
    items: Vec<Item>,
    next: u64,
    /// The editor hasn't heard the new name yet, or which videos are on YouTube.
    renamed: bool,
    uploaded: Vec<String>,
    /// The editor before the link was removed: what was sent went to that one.
    last: String,
}

/// What is happening now; not kept.
#[derive(Serialize, Clone, Default, PartialEq)]
pub struct Live {
    /// The clip being sent, and how far.
    pub sending: Option<u64>,
    pub sent: u64,
    /// Bytes per second.
    pub speed: u64,
    /// "direct", "relay" or "".
    pub route: String,
    /// Why nothing goes: "" | "connecting" | "offline" | "game" | "disk" | "busy" | "network".
    pub wait: String,
}

#[derive(Serialize)]
pub struct View {
    pub name: String,
    pub editor: Option<Editor>,
    pub items: Vec<Item>,
    pub live: Live,
}

/// What the queue needs from the rest of Clipper.
pub struct Helpers {
    /// Told after every change.
    pub changed: Box<dyn Fn() + Send + Sync>,
    /// The game's picture (PNG).
    pub icon: Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>,
    /// A clip that isn't at its path any more (the clips folder was moved), by name and size.
    pub find: Box<dyn Fn(&str, u64) -> Option<PathBuf> + Send + Sync>,
}

pub struct Outbox {
    file: PathBuf,
    data: Mutex<Data>,
    live: Mutex<Live>,
    wake: tokio::sync::Notify,
    /// A game runs: sending would make it lag.
    gaming: AtomicBool,
    /// The editor's finished videos, on their way to a clipper.
    videos: bool,
    help: Helpers,
}

impl Outbox {
    pub fn new(data_dir: &Path, help: Helpers) -> Arc<Self> {
        let file = data_dir.join("outbox.json");
        Arc::new(Self { data: Mutex::new(load_json(&file)), file, live: Default::default(), wake: Default::default(), gaming: AtomicBool::new(false), videos: data_dir.ends_with("videos"), help })
    }

    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, d: MutexGuard<'_, Data>) {
        save_json(&self.file, &*d);
        drop(d);
        (self.help.changed)();
    }

    fn live(&self, f: impl FnOnce(&mut Live)) {
        let changed = {
            let mut l = self.live.lock().unwrap();
            let was = l.clone();
            f(&mut l);
            *l != was
        };
        if changed {
            (self.help.changed)();
        }
    }

    fn waiting(&self, why: &str) {
        self.live(|l| *l = Live { wait: why.into(), route: std::mem::take(&mut l.route), ..Default::default() });
    }

    pub fn view(&self) -> View {
        let d = self.data();
        View { name: d.name.clone(), editor: d.editor.clone(), items: d.items.clone(), live: self.live.lock().unwrap().clone() }
    }

    // ---------- what the user does ----------

    /// The editor's code, and the name he sees. The same code again asks again.
    pub fn pair(&self, id: String, name: &str) {
        let mut d = self.data();
        d.name = name.trim().chars().take(40).collect();
        // Another editor has none of the clips the one before got.
        let before = d.editor.as_ref().map(|e| e.id.clone()).unwrap_or_else(|| d.last.clone());
        if !self.videos && !before.is_empty() && before != id { d.items.retain(|i| i.state != State::Sent) }
        d.editor = Some(Editor { id, gate: Gate::Waiting, check: if self.videos { String::new() } else { share_p2p::new_check() } });
        self.save(d);
        self.wake.notify_one();
    }

    /// Another name; the editor hears it at once, or when his PC is on.
    pub fn rename(&self, name: &str) {
        let mut d = self.data();
        (d.name, d.renamed) = (name.trim().chars().take(40).collect(), true);
        self.save(d);
        self.wake.notify_one();
    }

    /// The editor hears that this video is on YouTube.
    pub fn tell_uploaded(&self, sha: &str) {
        let mut d = self.data();
        if !d.uploaded.iter().any(|x| x == sha) { d.uploaded.push(sha.into()) }
        d.renamed = true;
        self.save(d);
        self.wake.notify_one();
    }

    /// (The editor's side.) A clipper has put these on YouTube.
    pub fn mark_uploaded(&self, shas: &[String]) {
        let mut d = self.data();
        d.items.iter_mut().filter(|i| shas.contains(&i.sha)).for_each(|i| (i.state, i.why) = (State::Sent, "uploaded".into()));
        self.save(d);
    }

    /// No editor any more. Clips that were still waiting are not sent.
    pub fn unpair(&self) {
        let left: Vec<u64> = self.data().items.iter().filter(|i| i.state != State::Sent).map(|i| i.id).collect();
        for id in left {
            self.cancel(id);
        }
        let mut d = self.data();
        if let Some(e) = d.editor.take() { d.last = e.id }
        self.save(d);
        self.waiting("");
        self.wake.notify_one();
    }

    /// False when it was in the queue already.
    pub fn add(&self, path: &Path, game: String, made: u64) -> Result<bool> { self.add_with(path, game, made, None) }

    pub fn add_with(&self, path: &Path, game: String, made: u64, camera: Option<crate::camera::Cam>) -> Result<bool> {
        let size = std::fs::metadata(path)?.len();
        let p = path.to_string_lossy().into_owned();
        let mut d = self.data();
        if d.items.iter().any(|i| i.path == p && i.state == State::Waiting) {
            return Ok(false);
        }
        d.items.retain(|i| i.path != p); // sent or failed before: once more (the editor keeps it once)
        d.next += 1;
        let id = d.next;
        d.items.push(Item { id, path: p, game, made, size, sha: String::new(), state: State::Waiting, why: String::new(), leaving: false, camera });
        self.save(d);
        self.wake.notify_one();
        Ok(true)
    }

    /// Out of the queue (or off the list of failed ones).
    pub fn cancel(&self, id: u64) {
        let mut d = self.data();
        let Some(n) = d.items.iter().position(|i| i.id == id && i.state != State::Sent) else { return };
        let i = d.items.remove(n);
        self.save(d);
        if i.leaving {
            let _ = clips::trash(Path::new(&i.path));
        }
    }

    pub fn renamed(&self, from: &Path, to: &Path) {
        let (from, to) = (from.to_string_lossy(), to.to_string_lossy());
        let mut d = self.data();
        let mut any = false;
        for i in d.items.iter_mut().filter(|i| i.path == from) {
            (i.path, any) = (to.clone().into_owned(), true);
        }
        if any {
            self.save(d);
        }
    }

    /// Deleted from the library. True when the queue still needs it: it left the library, and
    /// goes to the recycle bin after it has arrived.
    pub fn keep_deleted(&self, path: &Path, clips_dir: &Path) -> bool {
        let p = path.to_string_lossy();
        let mut d = self.data();
        let Some(i) = d.items.iter_mut().find(|i| i.path == p && i.state == State::Waiting) else { return false };
        let dir = clips_dir.join(LEAVING);
        let (stem, ext) = (path.file_stem().unwrap_or_default().to_string_lossy(), path.extension().map(|e| e.to_string_lossy().into_owned()));
        if std::fs::create_dir_all(&dir).is_err() {
            return false;
        }
        let to = clips::free_name(&dir, &stem, ext.as_deref());
        // (Other drive: an earlier clips folder. Then it is deleted, and the queue says so.)
        if std::fs::rename(path, &to).is_err() {
            return false;
        }
        (i.path, i.leaving) = (to.to_string_lossy().into_owned(), true);
        self.save(d);
        true
    }

    /// Camera files that still have to go.
    pub fn cameras(&self) -> Vec<PathBuf> {
        self.data().items.iter().filter(|i| i.state == State::Waiting).filter_map(|i| Some(i.camera.as_ref()?.file.clone())).collect()
    }

    /// The storage limit leaves these alone.
    pub fn waiting_paths(&self) -> Vec<PathBuf> {
        self.data().items.iter().filter(|i| i.state == State::Waiting).map(|i| PathBuf::from(&i.path)).collect()
    }

    pub fn set_gaming(&self, on: bool) {
        if self.gaming.swap(on, Ordering::SeqCst) != on {
            self.wake.notify_one();
        }
    }

    /// Try again now ("Try again", a new network).
    pub fn poke(&self) {
        self.wake.notify_one();
    }

    // ---------- sending ----------

    /// The editor to talk to, when there is a reason to.
    fn wanted(&self) -> Option<(Editor, String)> {
        let d = self.data();
        let e = d.editor.clone()?;
        let clips = d.items.iter().any(|i| i.state == State::Waiting);
        let yes = match e.gate {
            Gate::Waiting => true,
            Gate::Allowed => clips || d.renamed,
            Gate::Closed => clips,
            Gate::Refused => false,
        };
        yes.then(|| (e, d.name.clone()))
    }

    pub async fn run(self: Arc<Self>, node: Arc<Node>) {
        let mut failures = 0u32;
        loop {
            let Some((editor, name)) = self.wanted() else {
                self.waiting("");
                self.wake.notified().await;
                continue;
            };
            let pause = if self.gaming.load(Ordering::SeqCst) && editor.gate != Gate::Waiting {
                self.waiting("game");
                3600
            } else {
                match self.session(&node, &editor, &name).await {
                    Ok(secs) => {
                        failures = 0;
                        secs
                    }
                    Err(e) => {
                        failures += 1;
                        crate::log::once("clips to the editor", &format!("the editor can't be reached: {e:#}"));
                        // Is it the editor, or this PC's own internet or firewall?
                        let why = if failures == 2 && !node.online().await { "network" } else { "offline" };
                        if !(failures > 2 && self.live.lock().unwrap().wait == "network") {
                            self.waiting(why);
                        }
                        (5u64 << failures.min(5)).min(90)
                    }
                }
            };
            if pause > 0 {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(pause)) => {}
                    _ = self.wake.notified() => {}
                }
            }
        }
    }

    fn set_gate(&self, id: &str, gate: Gate) {
        let mut d = self.data();
        let Some(e) = d.editor.as_mut().filter(|e| e.id == id && e.gate != gate) else { return };
        e.gate = gate;
        match gate {
            Gate::Allowed => e.check.clear(),
            // The editor doesn't know this PC any more: from the start.
            Gate::Waiting if e.check.is_empty() && !self.videos => e.check = share_p2p::new_check(),
            _ => {}
        }
        crate::clog!("editor: {gate:?}");
        self.save(d);
    }

    /// One connection: every waiting clip. Gives the seconds until the next try (0 = look again now).
    async fn session(&self, node: &Arc<Node>, editor: &Editor, name: &str) -> Result<u64> {
        let Some(id) = share_p2p::parse_code(&editor.id) else { anyhow::bail!("bad code") };
        self.live(|l| if l.wait != "offline" && l.wait != "network" { l.wait = "connecting".into() });
        let c = node.connect(id).await?;
        let uploaded = self.data().uploaded.clone();
        // (Connected by a version without the digits, and still waiting.)
        let check = if editor.check.is_empty() && editor.gate == Gate::Waiting && !self.videos {
            let mut d = self.data();
            let new = share_p2p::new_check();
            if let Some(e) = d.editor.as_mut().filter(|e| e.id == editor.id) { e.check = new.clone() }
            self.save(d);
            new
        } else { editor.check.clone() };
        let gate = share_p2p::greet(&c, name, &check, self.videos, uploaded.clone()).await?;
        crate::log::clear("clips to the editor");
        self.set_gate(&editor.id, gate);
        {
            let mut d = self.data();
            if d.renamed && d.name == name && d.uploaded == uploaded && gate == Gate::Allowed {
                d.renamed = false;
                d.uploaded.clear();
                self.save(d);
            }
        }
        let r = self.send_all(&c, editor, gate).await;
        c.close(0u32.into(), b"done");
        r
    }

    async fn send_all(&self, c: &iroh::endpoint::Connection, editor: &Editor, gate: Gate) -> Result<u64> {
        match gate {
            Gate::Allowed => {}
            Gate::Waiting => { self.waiting(""); return Ok(20) }
            Gate::Refused => { self.waiting(""); return Ok(0) }
            Gate::Closed => { self.waiting(""); return Ok(600) }
        }
        // A direct way is found within a moment; until then it goes through the server.
        for _ in 0..20 {
            if share_p2p::route(c) == "direct" { break }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        crate::log::once("route out", &format!("clips go {}", share_p2p::ways(c)));
        let (mut busy, mut broken) = (std::collections::HashSet::new(), 0);
        loop {
            if self.gaming.load(Ordering::SeqCst) {
                return Ok(0);
            }
            let next = {
                let d = self.data();
                if d.editor.as_ref().is_none_or(|e| e.id != editor.id) { return Ok(0) }
                d.items.iter().find(|i| i.state == State::Waiting && !busy.contains(&i.id)).cloned()
            };
            let Some(item) = next else {
                self.waiting(if busy.is_empty() { "" } else { "busy" });
                return Ok(if busy.is_empty() { 0 } else { 30 });
            };
            let Some((item, file)) = self.ready(item).await else { continue };
            self.live(|l| *l = Live { sending: Some(item.id), route: share_p2p::route(c).into(), ..Default::default() });
            let icon = (self.help.icon)(&item.game).and_then(|b| crate::inbox::small_png(&b)).map(|b| {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.encode(b)
            });
            let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let offer = Offer { sha: item.sha.clone(), size: item.size, ext, game: item.game.clone(), made: item.made, icon, camera: None };
            let last = Mutex::new((std::time::Instant::now(), None::<u64>));
            let go_on = || !self.gaming.load(Ordering::SeqCst) && self.data().items.iter().any(|i| i.id == item.id);
            let given = share_p2p::give(c, &offer, &file, go_on, |at| {
                let mut l = last.lock().unwrap();
                let from = *l.1.get_or_insert(at);
                let secs = l.0.elapsed().as_secs_f64();
                if secs >= 0.5 {
                    *l = (std::time::Instant::now(), Some(at));
                    let speed = ((at - from) as f64 / secs) as u64;
                    let route = share_p2p::route(c).to_string();
                    self.live(|v| {
                        v.sent = at;
                        v.speed = if v.speed == 0 { speed } else { (v.speed * 3 + speed) / 4 };
                        v.route = route;
                    });
                }
            }).await?;
            match given {
                Given::Arrived => match self.give_camera(c, &item).await? {
                    Given::Stopped => {}
                    Given::Wait(why) if why == "busy" => { busy.insert(item.id); }
                    Given::Wait(_) => {
                        self.waiting("disk");
                        return Ok(300);
                    }
                    _ => self.arrived(item.id),
                },
                Given::Stopped => {}
                Given::Wait(why) if why == "busy" => { busy.insert(item.id); }
                Given::Wait(_) => {
                    self.waiting("disk");
                    return Ok(300);
                }
                Given::Broken => {
                    // Changed since it was measured, or damaged on the way: measured anew, twice.
                    broken += 1;
                    let mut d = self.data();
                    if let Some(i) = d.items.iter_mut().find(|i| i.id == item.id) {
                        i.sha.clear();
                        if broken > 2 {
                            (i.state, i.why) = (State::Failed, "damaged".into());
                            broken = 0;
                        }
                    }
                    self.save(d);
                }
            }
        }
    }

    /// The camera follows its clip. Cut off in between: next time the editor has the clip, and only this goes.
    async fn give_camera(&self, c: &iroh::endpoint::Connection, item: &Item) -> Result<Given> {
        let Some(cam) = item.camera.as_ref().filter(|c| c.file.is_file()) else { return Ok(Given::Arrived) };
        let f = cam.file.clone();
        let Ok((sha, size)) = tokio::task::spawn_blocking(move || Ok::<_, std::io::Error>((share_p2p::sha_of(&f)?, std::fs::metadata(&f)?.len()))).await? else {
            crate::clog!("ERROR a camera for the editor can't be read; the clip went without");
            return Ok(Given::Arrived);
        };
        let offer = Offer { sha, size, ext: "mp4".into(), game: item.game.clone(), made: item.made, icon: None,
            camera: Some(share_p2p::CameraOf { clip: item.sha.clone(), offset: cam.offset }) };
        let go_on = || !self.gaming.load(Ordering::SeqCst) && self.data().items.iter().any(|i| i.id == item.id);
        let given = share_p2p::give(c, &offer, &cam.file, go_on, |_| {}).await?;
        if given == Given::Broken { crate::clog!("ERROR a camera for the editor arrived damaged; the clip went without"); }
        Ok(given)
    }

    /// The clip with its content measured, and where it is now. None: it can't be sent (any more).
    async fn ready(&self, item: Item) -> Option<(Item, PathBuf)> {
        let mut file = PathBuf::from(&item.path);
        if !file.is_file() {
            let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let Some(p) = (self.help.find)(&name, item.size) else {
                let mut d = self.data();
                if let Some(i) = d.items.iter_mut().find(|i| i.id == item.id) {
                    (i.state, i.why) = (State::Failed, "gone".into());
                }
                self.save(d);
                return None;
            };
            file = p;
        }
        let known = !item.sha.is_empty() && std::fs::metadata(&file).is_ok_and(|m| m.len() == item.size);
        let (sha, size) = if known { (item.sha, item.size) } else {
            let f = file.clone();
            let r = tokio::task::spawn_blocking(move || Ok::<_, std::io::Error>((share_p2p::sha_of(&f)?, std::fs::metadata(&f)?.len()))).await.ok()?;
            match r {
                Ok(r) => r,
                Err(e) => {
                    crate::clog!("ERROR a clip for the editor can't be read: {e}");
                    let mut d = self.data();
                    if let Some(i) = d.items.iter_mut().find(|i| i.id == item.id) {
                        (i.state, i.why) = (State::Failed, "gone".into());
                    }
                    self.save(d);
                    return None;
                }
            }
        };
        let mut d = self.data();
        let i = d.items.iter_mut().find(|i| i.id == item.id)?;
        (i.sha, i.size, i.path) = (sha, size, file.to_string_lossy().into_owned());
        let i = i.clone();
        self.save(d);
        Some((i, file))
    }

    fn arrived(&self, id: u64) {
        let mut d = self.data();
        let Some(i) = d.items.iter_mut().find(|i| i.id == id) else { return };
        i.state = State::Sent;
        let leaving = i.leaving.then(|| i.path.clone());
        if leaving.is_some() {
            d.items.retain(|i| i.id != id);
        }
        let sent = d.items.iter().filter(|i| i.state == State::Sent).count();
        for _ in REMEMBER..sent {
            if let Some(n) = d.items.iter().position(|i| i.state == State::Sent) { d.items.remove(n); }
        }
        self.save(d);
        crate::clog!("{}", if self.videos { "the video arrived at the clipper" } else { "a clip arrived at the editor" });
        if let Some(p) = leaving {
            let _ = clips::trash(Path::new(&p));
        }
    }
}

/// The game a clip is of: its folder, or for a recording the name in front of "recording".
pub fn game_of(p: &Path) -> String {
    let folder = p.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
    if folder != clips::RECORDINGS {
        return folder;
    }
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    stem.split_once(" recording").map(|(g, _)| g.to_string()).filter(|g| !g.is_empty()).unwrap_or_else(|| clips::DESKTOP.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inbox::Inbox, share_p2p::testing::*, testutil::TempDir};

    fn helpers() -> Helpers {
        Helpers { changed: Box::new(|| {}), icon: Box::new(|_| None), find: Box::new(|_, _| None) }
    }
    struct Pc { out: Arc<Outbox>, node: Arc<Node>, inbox: Arc<Inbox>, vout: Arc<Outbox>, vin: Arc<Inbox> }
    fn pc(d: &Path, name: &str, editor: bool) -> Pc {
        let d = d.join(name);
        std::fs::create_dir_all(&d).unwrap();
        let inbox = Inbox::new(&d, d.join("in"), editor, |_| {});
        let v = d.join("videos");
        std::fs::create_dir_all(&v).unwrap();
        let vin = Inbox::new(&v, d.join("yt"), false, |_| {});
        Pc { out: Outbox::new(&d, helpers()), node: node(inbox.clone(), vin.clone()), inbox, vout: Outbox::new(&v, helpers()), vin }
    }
    async fn until(what: &str, f: impl Fn() -> bool) {
        for _ in 0..600 {
            if f() { return }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("never: {what}");
    }
    fn sent(o: &Outbox) -> usize { o.view().items.iter().filter(|i| i.state == State::Sent).count() }

    #[test]
    fn games_of_clips() {
        assert_eq!(game_of(Path::new("/c/Rocket League/x.mp4")), "Rocket League");
        assert_eq!(game_of(Path::new("/c/Recordings/Portal 2 recording 2026-11-02 10-00-00.mp4")), "Portal 2");
    }

    /// Two friends, one editor: asking, allowing, both at once, the same clip twice, editor away.
    #[tokio::test(flavor = "multi_thread")]
    async fn two_friends_send_to_one_editor() {
        let d = TempDir::new("p2p-two");
        let (e, a, b) = (pc(&d, "editor", true), pc(&d, "a", false), pc(&d, "b", false));
        meet(&a.node, &e.node).await;
        meet(&b.node, &e.node).await;
        let clip = |n: &str, fill: u8, size: usize| { let p = d.join(n); std::fs::write(&p, vec![fill; size]).unwrap(); p };
        let (one, two, twin) = (clip("one.mp4", 1, 3_000_000), clip("two.mp4", 2, 5_000_000), clip("other name.mp4", 1, 3_000_000));
        for p in [&a, &b] {
            tokio::spawn(p.out.clone().run(p.node.clone()));
        }
        a.out.pair(e.node.code(), "Sem");
        b.out.pair(e.node.code(), "Noor");
        assert!(a.out.add(&one, "Rocket League".into(), 1_793_707_200).unwrap() && !a.out.add(&one, "".into(), 0).unwrap());
        b.out.add(&two, "Portal".into(), 1_793_707_300).unwrap();
        until("both ask", || e.inbox.view().friends.len() == 2).await;
        assert!(e.inbox.view().clips.is_empty());
        // Each with the digits on their own screen; the other's don't work.
        let digits = |p: &Pc| p.out.view().editor.unwrap().check;
        assert_eq!(e.inbox.set_friend(&a.node.code(), true, &digits(&b)), crate::inbox::Answer::WrongCode);
        for p in [&a, &b] { assert_eq!(e.inbox.set_friend(&p.node.code(), true, &digits(p)), crate::inbox::Answer::Done); }
        a.out.poke();
        b.out.poke();
        until("both arrived", || sent(&a.out) == 1 && sent(&b.out) == 1).await;
        assert_eq!(e.inbox.view().clips.len(), 2);
        assert_eq!((digits(&a), digits(&b)), (String::new(), String::new())); // not needed any more
        // The same content under another name isn't kept twice.
        b.out.add(&twin, "Rocket League".into(), 1_793_707_200).unwrap();
        until("twin", || sent(&b.out) == 2).await;
        assert_eq!(e.inbox.view().clips.len(), 2);
        // No sending during a game.
        a.out.set_gaming(true);
        let three = clip("three.mp4", 3, 1_000);
        let cam = clip("cam.mp4", 9, 5_000);
        a.out.add_with(&three, "Portal".into(), 1_793_707_400, Some(crate::camera::Cam { file: cam.clone(), offset: 0.25, place: None })).unwrap();
        assert_eq!(a.out.cameras(), [cam.clone()]);
        until("waits for the game", || a.out.view().live.wait == "game").await;
        assert_eq!(e.inbox.view().clips.len(), 2);
        // Deleted while it waits: it still goes, and then to the recycle bin (not in this test).
        a.out.set_gaming(false);
        until("after the game", || sent(&a.out) == 2).await;
        // Its camera came right behind it, and isn't a clip of its own.
        let v = e.inbox.view().clips;
        let with: Vec<_> = v.iter().filter(|c| c.clip.camera.is_some()).collect();
        assert_eq!((v.len(), with.len(), with[0].clip.camera.as_ref().unwrap().offset), (3, 1, 0.25));
        assert_eq!(std::fs::read(&with[0].camera_path).unwrap(), std::fs::read(&cam).unwrap());
        // Another name, without a clip to send.
        a.out.rename("Sem 2");
        until("new name", || e.inbox.view().friends.iter().any(|f| f.name == "Sem 2")).await;
        a.out.rename("Sem");
        until("old name", || e.inbox.view().friends.iter().any(|f| f.name == "Sem")).await;
        // Refused in the end.
        let id = e.inbox.view().friends.iter().find(|f| f.name == "Sem").unwrap().id.clone();
        e.inbox.set_friend(&id, false, "");
        let four = clip("four.mp4", 4, 1_000);
        a.out.add(&four, "Portal".into(), 0).unwrap();
        until("refused", || a.out.view().editor.unwrap().gate == Gate::Refused).await;
        assert_eq!(e.inbox.view().clips.len(), 3);
    }

    /// The finished video goes back to a clipper, only from his own editor, and the editor hears it is on YouTube.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_video_goes_back() {
        let d = TempDir::new("p2p-video");
        let (e, a, x) = (pc(&d, "editor", true), pc(&d, "a", false), pc(&d, "stranger", true));
        for (from, to) in [(&a, &e), (&e, &a), (&x, &a)] { meet(&from.node, &to.node).await; }
        e.inbox.greet(&a.node.code(), "Sem", "123456");
        e.inbox.set_friend(&a.node.code(), true, "123456");
        a.out.pair(e.node.code(), "Sem");
        a.vin.trust(&e.node.code());
        let out = e.vout.clone();
        let _ = e.node.uploaded.set(Box::new(move |s| out.mark_uploaded(&s)));
        tokio::spawn(a.out.clone().run(a.node.clone()));
        for p in [&e, &x] { tokio::spawn(p.vout.clone().run(p.node.clone())); }
        let v = d.join("Compilation of December.mp4");
        std::fs::write(&v, vec![7; 4_000_000]).unwrap();
        x.vout.pair(a.node.code(), "Sem");
        x.vout.add(&v, "Bad".into(), 1_793_707_200).unwrap();
        until("a stranger is turned away", || x.vout.view().editor.unwrap().gate == Gate::Closed).await;
        assert!(a.vin.view().clips.is_empty());
        e.vout.pair(a.node.code(), "Sem");
        e.vout.add(&v, "Compilation of December".into(), 1_793_707_200).unwrap();
        until("arrived", || sent(&e.vout) == 1).await;
        let got = a.vin.view().clips;
        assert!(got.len() == 1 && got[0].path.ends_with("Compilation of December.mp4"), "{:?}", got[0].path);
        assert!(a.inbox.view().clips.is_empty() && e.inbox.view().clips.is_empty());
        a.out.tell_uploaded(&got[0].clip.id);
        until("on YouTube", || e.vout.view().items[0].why == "uploaded").await;
        // Another editor chosen: the one before can't put anything here any more.
        a.vin.trust(&x.node.code());
        assert!(!a.vin.may_send(&e.node.code()) && a.vin.may_send(&x.node.code()));
    }

    /// Cut off halfway, the editor comes back, and it goes on where it was.
    #[tokio::test(flavor = "multi_thread")]
    async fn goes_on_after_a_cut() {
        let d = TempDir::new("p2p-cut");
        let (e, a) = (pc(&d, "editor", true), pc(&d, "a", false));
        meet(&a.node, &e.node).await;
        e.inbox.greet(&a.node.code(), "Sem", "123456");
        e.inbox.set_friend(&a.node.code(), true, "123456");
        let big = d.join("big.mp4");
        std::fs::write(&big, (0..40_000_000u32).map(|i| (i / 7) as u8).collect::<Vec<_>>()).unwrap();
        a.out.pair(e.node.code(), "Sem");
        a.out.add(&big, "Portal".into(), 1_793_707_200).unwrap();
        // The first 10 MB came in earlier.
        let sha = share_p2p::sha_of(&big).unwrap();
        let inc = d.join("editor/in/.incoming");
        std::fs::create_dir_all(&inc).unwrap();
        std::fs::write(inc.join(format!("{sha}.part")), &std::fs::read(&big).unwrap()[..10_000_000]).unwrap();
        unplug(&e.node).await;
        tokio::spawn(a.out.clone().run(a.node.clone()));
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(sent(&a.out), 0);
        meet(&a.node, &e.node).await; // back, on another port
        a.out.poke();
        until("arrived", || { a.out.poke(); sent(&a.out) == 1 }).await;
        let v = e.inbox.view();
        assert_eq!(share_p2p::sha_of(Path::new(&v.clips[0].path)).unwrap(), sha);
    }

    /// Someone who found the editor's code, and a friend who is sent away while sending.
    #[tokio::test(flavor = "multi_thread")]
    async fn strangers_get_nothing_in() {
        let d = TempDir::new("p2p-strangers");
        let (e, a, x) = (pc(&d, "editor", true), pc(&d, "a", false), pc(&d, "x", false));
        for p in [&a, &x] { meet(&p.node, &e.node).await; }
        let id = share_p2p::parse_code(&e.node.code()).unwrap();
        let file = d.join("x.mp4");
        std::fs::write(&file, vec![5; 30_000_000]).unwrap();
        let offer = Offer { sha: share_p2p::sha_of(&file).unwrap(), size: 30_000_000, ext: "mp4".into(), game: "Portal".into(), made: 5, ..Default::default() };
        // Not allowed, and offers a clip all the same; or says it is the editor with a video.
        for (video, gate) in [(false, Gate::Waiting), (true, Gate::Closed)] {
            let c = x.node.connect(id).await.unwrap();
            assert_eq!(share_p2p::greet(&c, "Sem", "123456", video, vec![]).await.unwrap(), gate);
            assert!(tokio::time::timeout(Duration::from_secs(2), share_p2p::give(&c, &offer, &file, || true, |_| {})).await.map_or(true, |r| r.is_err()));
        }
        // Holds every place a stranger can have: the friend still comes in.
        let mut held = vec![];
        for _ in 0..80 { if let Ok(c) = x.node.connect(id).await { held.push(c) } }
        e.inbox.greet(&a.node.code(), "Sem", "654321");
        e.inbox.set_friend(&a.node.code(), true, "654321");
        let c = tokio::time::timeout(Duration::from_secs(5), a.node.connect(id)).await.unwrap().unwrap();
        assert_eq!(share_p2p::greet(&c, "Sem", "", false, vec![]).await.unwrap(), Gate::Allowed);
        // Sent away halfway: nothing of it becomes a clip.
        let r = share_p2p::give(&c, &offer, &file, || true, |at| if at > 1_000_000 { e.inbox.set_friend(&a.node.code(), false, ""); }).await;
        assert!(r.is_err(), "{r:?}");
        assert!(e.inbox.view().clips.is_empty() && e.vin.view().clips.is_empty());
    }

    #[test]
    fn another_editor_can_get_the_same_clips() {
        let d = TempDir::new("outbox-editors");
        let o = Outbox::new(&d, helpers());
        let p = d.join("x.mp4");
        std::fs::write(&p, b"x").unwrap();
        o.pair("one".into(), "Sem");
        o.add(&p, "Portal".into(), 1).unwrap();
        o.data().items[0].state = State::Sent;
        o.unpair();
        o.pair("one".into(), "Sem");
        assert_eq!(o.view().items.len(), 1); // the same one still has it
        o.unpair();
        let o = Outbox::new(&d, helpers());
        o.pair("two".into(), "Sem");
        assert!(o.view().items.is_empty() && o.add(&p, "Portal".into(), 1).unwrap());
    }

    #[test]
    fn a_deleted_clip_waits_outside_the_library() {
        let d = TempDir::new("outbox-deleted");
        let o = Outbox::new(&d, helpers());
        let p = d.join("x.mp4");
        std::fs::write(&p, b"x").unwrap();
        assert!(!o.keep_deleted(&p, &d));
        o.add(&p, "Portal".into(), 1).unwrap();
        assert!(o.keep_deleted(&p, &d) && !p.exists());
        let o = Outbox::new(&d, helpers()); // after a restart
        let i = &o.view().items[0];
        assert!(i.leaving && Path::new(&i.path).is_file());
        assert_eq!(o.waiting_paths().len(), 1);
    }
}
