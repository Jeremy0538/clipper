//! What the editor of the group receives (0.10): his friends, and their clips by month
//! in "Clipper Editor/2026-11/". The files are named by date first, so any program sorts
//! them in the right order. `<data>/inbox.json` knows who sent what and what is new.

use crate::{clips, share_p2p::{Gate, Offer}};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard},
};

/// Room that always stays free on the drive.
const SPARE: u64 = 5_000_000_000;
/// A single clip or recording is never bigger than this.
const MAX_SIZE: u64 = 200_000_000_000;
/// Strangers who found the code can't fill the list.
const MAX_ASKING: usize = 20;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Friendship {
    Asking,
    Allowed,
    Refused,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub state: Friendship,
    /// Last seen (seconds since epoch).
    pub seen: u64,
    /// The digits on this friend's screen. Never for the page: the editor hears them from the friend.
    #[serde(default)]
    check: String,
    /// The digits were right once (or it was allowed before there were any).
    #[serde(default)]
    verified: bool,
}

/// A friend for the page.
#[derive(Serialize)]
pub struct FriendView {
    pub id: String,
    pub name: String,
    pub state: Friendship,
    pub seen: u64,
    /// To allow: "" = just a click, "code" = the friend's digits, "old" = their Clipper has none yet.
    pub needs: &'static str,
}

#[derive(Debug, PartialEq)]
pub enum Answer { Done, WrongCode, Unknown }

/// The friend's camera with a clip: a loose video beside it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Camera {
    pub id: String,
    pub file: String,
    /// Its first frame, in seconds from the clip's start.
    pub offset: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Clip {
    /// The content's sha256: the same clip under another name is the same clip.
    pub id: String,
    /// Below the inbox folder, "2026-11/2026-11-03 21-04-11 Rocket League (Sem).mp4".
    pub file: String,
    pub from: String,
    /// The sender's name then (a removed friend's clips keep it).
    pub who: String,
    pub game: String,
    pub made: u64,
    pub arrived: u64,
    pub size: u64,
    pub duration: f64,
    #[serde(default)]
    pub camera: Option<Camera>,
    #[serde(default)]
    pub seen: bool,
    /// In a compilation already (step 3).
    #[serde(default)]
    pub used: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Data {
    friends: Vec<Friend>,
    clips: Vec<Clip>,
}

#[derive(Serialize, Clone)]
pub struct Coming {
    pub who: String,
    pub game: String,
    pub size: u64,
    pub got: u64,
}

/// For the page.
#[derive(Serialize)]
pub struct View {
    pub friends: Vec<FriendView>,
    pub clips: Vec<ClipView>,
    pub coming: Vec<Coming>,
    pub dir: String,
    /// Clips wait at the friends because this drive is (almost) full.
    pub full: bool,
    pub icons: HashMap<String, String>,
}

#[derive(Serialize)]
pub struct ClipView {
    #[serde(flatten)]
    pub clip: Clip,
    pub path: String,
    /// "" = no camera.
    pub camera_path: String,
}

pub struct Inbox {
    file: PathBuf,
    icons: PathBuf,
    dir: Mutex<PathBuf>,
    /// The editor of the group: friends can ask and send.
    open: AtomicBool,
    /// Finished videos: the file is called what the video is called, for YouTube.
    videos: bool,
    full: AtomicBool,
    data: Mutex<Data>,
    coming: Mutex<HashMap<String, Coming>>,
    /// Told after every change (true = only progress).
    changed: Box<dyn Fn(bool) + Send + Sync>,
}

pub enum Taken {
    Have,
    Wait(&'static str),
    Take(Part),
}

/// A clip that is coming in; frees its place when the connection breaks.
pub struct Part {
    inbox: Arc<Inbox>,
    offer: Offer,
    from: String,
    who: String,
    pub file: PathBuf,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.inbox.coming.lock().unwrap().remove(&self.offer.sha);
        (self.inbox.changed)(false);
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Written next to it and renamed over it: a crash never leaves half a file.
fn write_json<T: Serialize>(file: &Path, v: &T) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = file.with_extension("json.tmp");
    let b = serde_json::to_vec_pretty(v)?;
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&b)?;
    f.sync_all()?;
    std::fs::rename(&tmp, file)
}
pub fn save_json<T: Serialize>(file: &Path, v: &T) {
    if let Err(e) = write_json(file, v) {
        crate::clog!("ERROR could not write {}: {e}", file.display());
    }
}

/// For a list that clips depend on (stars). Err: it can't be read now, so nothing may be
/// written over it or deleted because of it. Damaged: the copy from before the last change.
pub fn read_kept<T: Default + serde::de::DeserializeOwned>(file: &Path) -> std::io::Result<T> {
    for tries in 0.. {
        match std::fs::read(file) {
            Ok(b) => return serde_json::from_slice(&b).or_else(|e| {
                crate::log::once(&file.to_string_lossy(), &format!("ERROR {} is damaged ({e}); using the copy from before", file.display()));
                let _ = std::fs::copy(file, file.with_extension("broken.json"));
                Ok(serde_json::from_slice(&std::fs::read(file.with_extension("bak.json"))?)?)
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) if tries == 4 => return Err(e),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
    Ok(T::default())
}
/// Keeps what was there as "….bak.json", when that can be read.
pub fn save_kept<T: Serialize>(file: &Path, v: &T) -> std::io::Result<()> {
    if std::fs::read(file).is_ok_and(|b| serde_json::from_slice::<serde_json::Value>(&b).is_ok()) {
        std::fs::copy(file, file.with_extension("bak.json"))?;
    }
    write_json(file, v)
}

/// Unreadable: kept as "….broken.json" instead of being lost at the next save.
pub fn load_json<T: Default + serde::de::DeserializeOwned>(file: &Path) -> T {
    match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
        r => match r.map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => {
                crate::clog!("ERROR {} unreadable ({e}); a copy is kept", file.display());
                let _ = std::fs::copy(file, file.with_extension("broken.json"));
                T::default()
            }
        },
    }
}

/// A name from another PC: one short line, usable in a file name.
fn plain_name(s: &str, or: &str) -> String {
    let s: String = clips::sanitize(s).chars().take(40).collect();
    let s = s.trim_matches(['.', ' ']);
    if s.is_empty() { or.into() } else { s.into() }
}

fn stamp(secs: u64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(secs as i64, 0).single().unwrap_or_else(chrono::Local::now)
}

impl Inbox {
    pub fn new(data_dir: &Path, dir: PathBuf, open: bool, changed: impl Fn(bool) + Send + Sync + 'static) -> Arc<Self> {
        let file = data_dir.join("inbox.json");
        let me = Self {
            data: Mutex::new(load_json(&file)),
            file,
            icons: data_dir.join("inbox-icons"),
            dir: Mutex::new(dir),
            open: AtomicBool::new(open),
            videos: data_dir.ends_with("videos"),
            full: AtomicBool::new(false),
            coming: Default::default(),
            changed: Box::new(changed),
        };
        me.drop_old_parts();
        Arc::new(me)
    }

    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, d: MutexGuard<'_, Data>) {
        save_json(&self.file, &*d);
        drop(d);
        (self.changed)(false);
    }

    pub fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap().clone()
    }

    pub fn set_open(&self, on: bool) {
        self.open.store(on, Ordering::SeqCst);
    }

    /// Stops being the editor: nobody can send any more. The clips stay.
    pub fn forget_friends(&self) {
        let mut d = self.data();
        d.friends.clear();
        self.save(d);
    }

    fn incoming(&self) -> PathBuf {
        self.dir().join(clips::INCOMING)
    }

    /// Half a clip of a friend who never went on with it.
    fn drop_old_parts(&self) {
        for e in std::fs::read_dir(self.incoming()).into_iter().flatten().flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 30 * 86400);
            if old && e.path().extension().is_some_and(|x| x == "part") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    // ---------- friends ----------

    /// Someone connected with the code.
    pub fn greet(&self, id: &str, name: &str, check: &str) -> Gate {
        if !self.open.load(Ordering::SeqCst) {
            return Gate::Closed;
        }
        let name = plain_name(name, "Friend");
        let check = if check.len() == 6 && check.bytes().all(|b| b.is_ascii_digit()) { check } else { "" };
        let mut d = self.data();
        if let Some(f) = d.friends.iter_mut().find(|f| f.id == id) {
            let gate = match f.state {
                Friendship::Allowed => Gate::Allowed,
                Friendship::Asking => Gate::Waiting,
                Friendship::Refused => Gate::Refused,
            };
            // Someone still asking can't change into another name under the editor's finger.
            let renamed = f.state == Friendship::Allowed && f.name != name;
            let due = now().saturating_sub(f.seen) > 60;
            if renamed {
                f.name = name;
            }
            // Connected again: other digits on their screen.
            let anew = f.state != Friendship::Allowed && !check.is_empty() && f.check != check;
            if anew {
                f.check = check.into();
            }
            if due || renamed || anew {
                f.seen = now();
                self.save(d);
            }
            return gate;
        }
        if d.friends.iter().filter(|f| f.state == Friendship::Asking).count() >= MAX_ASKING {
            return Gate::Waiting;
        }
        crate::clog!("editor: {} asks to send clips", &id[..8.min(id.len())]);
        d.friends.push(Friend { id: id.into(), name, state: Friendship::Asking, seen: now(), check: check.into(), verified: false });
        self.save(d);
        Gate::Waiting
    }

    /// The one who may send, without asking: the editor this clipper chose.
    pub fn trust(&self, id: &str) {
        let mut d = self.data();
        d.friends = vec![Friend { id: id.into(), name: "Editor".into(), state: Friendship::Allowed, seen: now(), check: String::new(), verified: true }];
        self.save(d);
        self.set_open(true);
    }

    pub fn may_send(&self, id: &str) -> bool {
        self.open.load(Ordering::SeqCst) && self.data().friends.iter().any(|f| f.id == id && f.state == Friendship::Allowed)
    }

    /// Allow a friend (the first time only with the digits on their screen), or stop one.
    pub fn set_friend(&self, id: &str, allowed: bool, code: &str) -> Answer {
        let mut d = self.data();
        let Some(f) = d.friends.iter_mut().find(|f| f.id == id) else { return Answer::Unknown };
        if f.state == Friendship::Allowed {
            f.verified = true;
        }
        if allowed && !f.verified {
            let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
            if f.check.is_empty() || f.check != code {
                return Answer::WrongCode;
            }
            f.verified = true;
            f.check.clear();
        }
        f.state = if allowed { Friendship::Allowed } else { Friendship::Refused };
        self.save(d);
        Answer::Done
    }

    // ---------- clips ----------

    pub fn offer(self: &Arc<Self>, from: &str, o: &Offer) -> Result<Taken> {
        if o.sha.len() != 64 || !o.sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) || o.size == 0 || o.size > MAX_SIZE {
            bail!("a clip offered wrong");
        }
        if !["mp4", "mkv", "mov"].contains(&o.ext.as_str()) {
            bail!("not a video");
        }
        if o.camera.as_ref().is_some_and(|c| !c.offset.is_finite() || c.offset.abs() > 3600.0) {
            bail!("a camera offered wrong");
        }
        let dir = self.dir();
        let who = {
            let d = self.data();
            let Some(f) = d.friends.iter().find(|f| f.id == from && f.state == Friendship::Allowed) else { bail!("not a friend") };
            match &o.camera {
                None => if d.clips.iter().any(|c| c.id == o.sha && dir.join(&c.file).is_file()) { return Ok(Taken::Have) },
                // Have it, or the clip is gone here: nothing to do with it.
                Some(cam) => match d.clips.iter().find(|c| c.id == cam.clip && c.from == from) {
                    Some(c) if !c.camera.as_ref().is_some_and(|x| dir.join(&x.file).is_file()) => {}
                    _ => return Ok(Taken::Have),
                },
            }
            f.name.clone()
        };
        let incoming = self.incoming();
        std::fs::create_dir_all(&incoming)?;
        let file = incoming.join(format!("{}.part", o.sha));
        let have = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0).min(o.size);
        let mut coming = self.coming.lock().unwrap();
        if coming.contains_key(&o.sha) {
            return Ok(Taken::Wait("busy")); // two friends sent the same clip
        }
        // Also what the others are still sending has to fit.
        let promised: u64 = coming.values().map(|c| c.size - c.got.min(c.size)).sum();
        let full = free_space(&incoming).is_some_and(|f| f < (o.size - have) + promised + SPARE);
        if self.full.swap(full, Ordering::SeqCst) != full {
            crate::clog!("editor: {}", if full { "the drive is almost full, clips wait at the friends" } else { "room on the drive again" });
        }
        if full {
            drop(coming);
            (self.changed)(false);
            return Ok(Taken::Wait("disk"));
        }
        coming.insert(o.sha.clone(), Coming { who: who.clone(), game: plain_name(&o.game, "Clip"), size: o.size, got: have });
        drop(coming);
        (self.changed)(false);
        Ok(Taken::Take(Part { inbox: self.clone(), offer: o.clone(), from: from.into(), who, file }))
    }

    /// A camera goes beside its clip.
    fn adopt_camera(&self, p: &Part, of: &crate::share_p2p::CameraOf) -> Result<()> {
        let dir = self.dir();
        let mut d = self.data();
        let Some(c) = d.clips.iter_mut().find(|c| c.id == of.clip && c.from == p.from) else {
            return Ok(std::fs::remove_file(&p.file)?); // deleted meanwhile
        };
        let clip = dir.join(&c.file);
        let to = clips::free_name(clip.parent().unwrap_or(&dir), &format!("{} camera", clip.file_stem().unwrap_or_default().to_string_lossy()), Some("mp4"));
        std::fs::rename(&p.file, &to)?;
        let month = c.file.split('/').next().unwrap_or_default().to_string();
        c.camera = Some(Camera { id: p.offer.sha.clone(), file: format!("{month}/{}", to.file_name().unwrap_or_default().to_string_lossy()), offset: of.offset });
        self.save(d);
        crate::clog!("editor: the camera of a clip came in");
        Ok(())
    }

    fn adopt(&self, p: &Part) -> Result<()> {
        if let Some(of) = &p.offer.camera { return self.adopt_camera(p, of) }
        let (o, now) = (&p.offer, now());
        // A PC with a wrong clock: then the moment it came in.
        let made = if o.made == 0 || o.made > now + 86400 { now } else { o.made };
        let game = plain_name(&o.game, "Clip");
        let at = stamp(made);
        let month = at.format("%Y-%m").to_string();
        let dir = self.dir().join(&month);
        let mut d = self.data(); // held, so two clips never pick one name
        std::fs::create_dir_all(&dir)?;
        let dst = clips::free_name(&dir, &if self.videos { game.clone() } else { format!("{} {game} ({})", at.format("%Y-%m-%d %H-%M-%S"), p.who) }, Some(&o.ext));
        std::fs::rename(&p.file, &dst)?;
        if let Ok(f) = std::fs::File::options().append(true).open(&dst) {
            let _ = f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(made));
        }
        let name = dst.file_name().unwrap_or_default().to_string_lossy();
        d.clips.retain(|c| c.id != o.sha); // deleted before, sent again
        d.clips.push(Clip {
            id: o.sha.clone(), file: format!("{month}/{name}"), from: p.from.clone(), who: p.who.clone(), game: game.clone(), made, arrived: now,
            size: o.size, duration: clips::mp4_duration(&dst).unwrap_or(0.0), camera: None, seen: false, used: false,
        });
        self.save(d);
        self.keep_icon(&game, o.icon.as_deref());
        crate::clog!("editor: a clip of {game} came in for {month} ({} MB)", o.size / 1_000_000);
        Ok(())
    }

    /// The game's picture, drawn anew: what is kept is a small PNG whatever was sent.
    fn keep_icon(&self, game: &str, icon: Option<&str>) {
        use base64::Engine;
        let f = self.icons.join(format!("{game}.png"));
        let Some(b) = icon.filter(|_| !f.exists()).and_then(|i| base64::engine::general_purpose::STANDARD.decode(i).ok()) else { return };
        if let Some(png) = small_png(&b) {
            let _ = std::fs::create_dir_all(&self.icons).and_then(|_| std::fs::write(&f, png));
        }
    }

    pub fn view(&self) -> View {
        let dir = self.dir();
        let (friends, clips) = { let d = self.data(); (d.friends.clone(), d.clips.clone()) };
        let friends = friends.into_iter().map(|f| FriendView {
            needs: if f.verified || f.state == Friendship::Allowed { "" } else if f.check.is_empty() { "old" } else { "code" },
            id: f.id, name: f.name, state: f.state, seen: f.seen,
        }).collect();
        let clips: Vec<ClipView> = clips.into_iter()
            .map(|c| ClipView {
                path: dir.join(&c.file).to_string_lossy().into_owned(),
                camera_path: c.camera.as_ref().map(|x| dir.join(&x.file)).filter(|f| f.is_file()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                clip: c,
            })
            .filter(|c| Path::new(&c.path).is_file()) // deleted in Explorer
            .collect();
        let mut icons = HashMap::new();
        for c in &clips {
            if !icons.contains_key(&c.clip.game) {
                if let Ok(b) = std::fs::read(self.icons.join(format!("{}.png", c.clip.game))) {
                    icons.insert(c.clip.game.clone(), crate::games::data_url(&b, "image/png"));
                }
            }
        }
        let mut coming: Vec<Coming> = self.coming.lock().unwrap().values().cloned().collect();
        coming.sort_by(|a, b| (&a.who, &a.game).cmp(&(&b.who, &b.game)));
        View { friends, clips, coming, dir: dir.to_string_lossy().into_owned(), full: self.full.load(Ordering::SeqCst), icons }
    }

    /// The editor has seen these: no longer "new".
    pub fn mark_seen(&self, ids: &[String]) {
        let mut d = self.data();
        let mut any = false;
        for c in d.clips.iter_mut().filter(|c| !c.seen && ids.contains(&c.id)) {
            (c.seen, any) = (true, true);
        }
        if any {
            self.save(d);
        }
    }

    /// To the recycle bin. None: not one of the received clips.
    pub fn trash(&self, path: &Path) -> Option<Result<(), String>> {
        let dir = self.dir();
        let c = self.data().clips.iter().find(|c| dir.join(&c.file) == path).cloned()?;
        if path.exists() {
            if let Err(e) = clips::trash(path) {
                return Some(Err(e));
            }
        }
        if let Some(f) = c.camera.as_ref().map(|x| dir.join(&x.file)).filter(|f| f.is_file()) {
            if let Err(e) = clips::trash(&f) { crate::clog!("ERROR the camera of a deleted clip: {e}"); }
        }
        self.full.store(false, Ordering::SeqCst); // the next offer looks again
        let mut d = self.data();
        d.clips.retain(|x| x.id != c.id);
        self.save(d);
        Some(Ok(()))
    }
}

impl Part {
    pub fn progress(&self, got: u64) {
        if let Some(c) = self.inbox.coming.lock().unwrap().get_mut(&self.offer.sha) {
            c.got = got;
        }
        (self.inbox.changed)(true);
    }

    /// Everything is here: is it what was offered? Then it goes to its month.
    pub fn finish(&mut self) -> Result<bool> {
        let ok = crate::share_p2p::sha_of(&self.file)? == self.offer.sha;
        if ok {
            self.inbox.adopt(self)?;
        } else {
            crate::clog!("editor: a clip arrived damaged; it is sent again");
            std::fs::remove_file(&self.file)?;
        }
        Ok(ok)
    }
}

/// At most 128 px, as PNG. None for anything that isn't a small picture.
pub fn small_png(b: &[u8]) -> Option<Vec<u8>> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(2048), Some(2048));
    r.limits(limits);
    let i = r.decode().ok()?;
    let i = if i.width().max(i.height()) > 128 { i.resize(128, 128, image::imageops::FilterType::Lanczos3) } else { i };
    let mut out = std::io::Cursor::new(vec![]);
    i.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Whether two folders share their free space.
pub fn same_drive(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let drive = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
        drive(a) == drive(b)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &Path| std::fs::metadata(p).ok().map(|m| m.dev());
        dev(a) == dev(b)
    }
}

/// Bytes free for this user on the drive of `dir`.
pub fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn offer(b: &[u8], made: u64) -> Offer {
        use sha2::{Digest, Sha256};
        let sha = Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect();
        Offer { sha, size: b.len() as u64, ext: "mp4".into(), game: "Rocket: League".into(), made, icon: None, camera: None }
    }

    fn bring(i: &Arc<Inbox>, from: &str, b: &[u8], made: u64) {
        let o = offer(b, made);
        let Taken::Take(mut p) = i.offer(from, &o).unwrap() else { panic!("not taken") };
        std::fs::write(&p.file, b).unwrap();
        assert!(p.finish().unwrap());
    }

    #[test]
    fn only_allowed_friends_and_each_clip_once() {
        let d = TempDir::new("inbox-friends");
        let i = Inbox::new(&d, d.join("in"), true, |_| {});
        assert_eq!(i.greet("abc", "Sem\n/../x", "048213"), Gate::Waiting);
        assert!(i.offer("abc", &offer(b"one", 5)).is_err());
        // Only with the digits on the friend's screen, and the page never gets to see them.
        assert_eq!(i.view().friends[0].needs, "code");
        assert!(!serde_json::to_string(&i.view()).unwrap().contains("048213"));
        for bad in ["", "048214", "48213"] { assert_eq!(i.set_friend("abc", true, bad), Answer::WrongCode, "{bad}"); }
        assert!(!i.may_send("abc"));
        // Connected again: the digits of before are worth nothing.
        i.greet("abc", "Sem", "771002");
        assert_eq!(i.set_friend("abc", true, "048213"), Answer::WrongCode);
        assert_eq!(i.set_friend("nobody", true, "771002"), Answer::Unknown);
        assert_eq!(i.set_friend("abc", true, " 771 002 "), Answer::Done);
        // A Clipper without digits can't be allowed at all.
        i.greet("old", "Noor", "");
        assert_eq!((i.view().friends[1].needs, i.set_friend("old", true, "")), ("old", Answer::WrongCode));
        assert_eq!(i.greet("abc", "Sem", ""), Gate::Allowed);
        // 3 November 2026, noon UTC: November in every time zone.
        let made = 1_793_707_200;
        bring(&i, "abc", b"one", made);
        assert!(matches!(i.offer("abc", &offer(b"one", 9)).unwrap(), Taken::Have));
        let v = i.view();
        assert_eq!(v.clips.len(), 1);
        let c = &v.clips[0].clip;
        assert!(c.file.starts_with("2026-11/2026-11-03 ") && c.file.ends_with(" Rocket League (Sem).mp4"), "{}", c.file);
        assert_eq!((c.made, c.seen, c.who.as_str()), (made, false, "Sem"));
        // Two different clips of one second don't overwrite each other.
        bring(&i, "abc", b"two", made);
        assert_eq!(i.view().clips.len(), 2);
        // It is all there after a restart, and "seen" too.
        i.mark_seen(&[c.id.clone()]);
        let j = Inbox::new(&d, d.join("in"), true, |_| {});
        assert_eq!(j.view().clips.iter().filter(|c| c.clip.seen).count(), 1);
        // Stopped and allowed again: the PC is known, so no digits.
        j.set_friend("abc", false, "");
        assert_eq!(j.view().friends[0].needs, "");
        assert_eq!(j.set_friend("abc", true, ""), Answer::Done);
        j.set_friend("abc", false, "");
        assert_eq!(j.greet("abc", "Sem", ""), Gate::Refused);
        assert!(j.offer("abc", &offer(b"three", 5)).is_err());
        j.set_open(false);
        assert_eq!(j.greet("abc", "Sem", ""), Gate::Closed);
    }

    #[test]
    fn a_camera_goes_with_its_clip() {
        let d = TempDir::new("inbox-camera");
        let i = Inbox::new(&d, d.join("in"), true, |_| {});
        for f in ["abc", "def"] { i.greet(f, "Sem", "123456"); i.set_friend(f, true, "123456"); }
        bring(&i, "abc", b"clip", 1_793_707_200);
        let cam = |clip: &str, offset| Offer { camera: Some(crate::share_p2p::CameraOf { clip: clip.into(), offset }), ..offer(b"cam", 5) };
        let clip = i.view().clips[0].clip.id.clone();
        assert!(i.offer("abc", &cam(&clip, f64::NAN)).is_err());
        assert!(matches!(i.offer("abc", &cam(&"0".repeat(64), 0.5)).unwrap(), Taken::Have)); // no such clip
        assert!(matches!(i.offer("def", &cam(&clip, 0.5)).unwrap(), Taken::Have)); // somebody else's
        {
            let Taken::Take(mut p) = i.offer("abc", &cam(&clip, -0.5)).unwrap() else { panic!() };
            std::fs::write(&p.file, b"cam").unwrap();
            assert!(p.finish().unwrap());
        }
        let v = i.view();
        assert_eq!((v.clips.len(), v.clips[0].clip.camera.as_ref().unwrap().offset), (1, -0.5));
        assert!(v.clips[0].camera_path.ends_with("Rocket League (Sem) camera.mp4"), "{}", v.clips[0].camera_path);
        assert_eq!(std::fs::read(&v.clips[0].camera_path).unwrap(), b"cam");
        assert!(matches!(i.offer("abc", &cam(&clip, -0.5)).unwrap(), Taken::Have));
    }

    #[test]
    fn a_wrong_or_double_transfer() {
        let d = TempDir::new("inbox-wrong");
        let i = Inbox::new(&d, d.join("in"), true, |_| {});
        i.greet("abc", "Sem", "123456");
        i.set_friend("abc", true, "123456");
        let o = offer(b"right", 5);
        {
            let Taken::Take(mut p) = i.offer("abc", &o).unwrap() else { panic!() };
            assert!(matches!(i.offer("abc", &o).unwrap(), Taken::Wait("busy")));
            std::fs::write(&p.file, b"wrong").unwrap();
            assert!(!p.finish().unwrap() && !p.file.exists());
        }
        assert!(i.view().clips.is_empty() && i.view().coming.is_empty());
        // A clip dated far in the future gets the moment it came in.
        bring(&i, "abc", b"later", now() + 1_000_000);
        assert!(i.view().clips[0].clip.made <= now());
        for bad in [Offer { sha: "../../x".into(), ..o.clone() }, Offer { ext: "exe".into(), ..o.clone() }, Offer { size: 0, ..o.clone() }] {
            assert!(i.offer("abc", &bad).is_err());
        }
    }

    #[test]
    fn strangers_cannot_fill_the_list() {
        let d = TempDir::new("inbox-strangers");
        let i = Inbox::new(&d, d.join("in"), true, |_| {});
        for n in 0..50 {
            assert_eq!(i.greet(&format!("id{n}-long-enough"), "x", "123456"), Gate::Waiting);
        }
        assert_eq!(i.view().friends.len(), MAX_ASKING);
    }
}
