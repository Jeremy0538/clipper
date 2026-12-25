//! The editor of the group (0.10): switching between clipper and editor, and the page's
//! commands for sending clips (outbox.rs) and for what came in (inbox.rs).

use crate::{clips, hotkey, i18n, inbox, outbox, share_p2p, AppState};
use std::{path::PathBuf, sync::atomic::{AtomicBool, Ordering}};
use tauri::{AppHandle, Emitter, Manager, State};

/// Editor mode is on: no buffer, no keys, the page shows Months.
static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Ordering::SeqCst)
}

/// Editor mode is Windows only (owner, 2026-12-22); on Linux for tests.
pub fn possible() -> bool {
    cfg!(windows) || std::env::var_os("CLIPPER_DEV_EDITOR").is_some()
}

/// Next to the clips folder: never inside it, so no storage limit or library touches it.
fn inbox_dir(clips_dir: &std::path::Path) -> PathBuf {
    clips_dir.parent().unwrap_or(clips_dir).join("Clipper Editor")
}

pub struct Sharing {
    pub inbox: std::sync::Arc<inbox::Inbox>,
    pub outbox: std::sync::Arc<outbox::Outbox>,
    pub node: std::sync::Arc<share_p2p::Node>,
    /// Finished videos: from the editor (outbox) to a clipper who puts them on YouTube (inbox).
    pub videos_in: std::sync::Arc<inbox::Inbox>,
    pub videos_out: std::sync::Arc<outbox::Outbox>,
}

/// At the start of Clipper.
pub fn setup(app: &AppHandle, data_dir: &std::path::Path, clips_dir: &std::path::Path, user: &crate::UserSettings) -> anyhow::Result<Sharing> {
    ON.store(user.editor_mode && possible(), Ordering::SeqCst);
    let dir = if user.inbox_dir.is_empty() { inbox_dir(clips_dir) } else { PathBuf::from(&user.inbox_dir) };
    if user.receive_clips {
        let _ = app.asset_protocol_scope().allow_directory(&dir, true);
    }
    let h = app.clone();
    let told = std::sync::Mutex::new(std::time::Instant::now());
    let inbox = inbox::Inbox::new(data_dir, dir, user.receive_clips && possible(), move |progress| {
        if progress {
            let mut t = told.lock().unwrap();
            if t.elapsed().as_millis() < 700 { return }
            *t = std::time::Instant::now();
        }
        let _ = h.emit("inbox", progress);
    });
    let (h, f, i) = (app.clone(), app.clone(), data_dir.to_path_buf());
    let icons = std::sync::Mutex::new(std::collections::HashMap::<String, Option<Vec<u8>>>::new());
    let outbox = outbox::Outbox::new(data_dir, outbox::Helpers {
        changed: Box::new(move || { let _ = h.emit("outbox", ()); }),
        icon: Box::new(move |game| {
            if let Some(have) = icons.lock().unwrap().get(game) { return have.clone() }
            let found = tokio::task::block_in_place(|| game_picture(&i, game));
            icons.lock().unwrap().insert(game.into(), found.clone());
            found
        }),
        find: Box::new(move |name, size| {
            let dirs = f.try_state::<AppState>()?.clip_dirs();
            clips::list_all(&dirs).into_iter().map(|c| PathBuf::from(c.path))
                .find(|p| p.file_name().is_some_and(|n| n == name) && std::fs::metadata(p).is_ok_and(|m| m.len() == size))
        }),
    });
    // The way back: the same queue and the same inbox, with their own folder and files.
    let vdir = data_dir.join("videos");
    std::fs::create_dir_all(&vdir)?;
    let editor = outbox.view().editor;
    let (h, me) = (app.clone(), std::sync::Arc::new(std::sync::OnceLock::<(std::sync::Weak<inbox::Inbox>, std::sync::atomic::AtomicUsize)>::new()));
    let me2 = me.clone();
    let to = if user.videos_dir.is_empty() { clips_dir.parent().unwrap_or(clips_dir).join("Clipper YouTube") } else { PathBuf::from(&user.videos_dir) };
    let videos_in = inbox::Inbox::new(&vdir, to, editor.is_some(), move |progress| {
        if !progress {
            if let Some((i, n)) = me2.get().and_then(|(w, n)| Some((w.upgrade()?, n))) {
                let v = i.view().clips;
                if v.len() > n.swap(v.len(), Ordering::SeqCst) {
                    crate::notify::notice(&h, i18n::k("The editor's video is here"), i18n::t("Ready to put on YouTube. Open Clipper."));
                }
            }
        }
        let _ = h.emit("videos", ());
    });
    let _ = me.set((std::sync::Arc::downgrade(&videos_in), videos_in.view().clips.len().into()));
    let h = app.clone();
    let videos_out = outbox::Outbox::new(&vdir, outbox::Helpers {
        changed: Box::new(move || { let _ = h.emit("videos", ()); }), icon: Box::new(|_| None), find: Box::new(|_, _| None),
    });
    let node = share_p2p::Node::new(data_dir, inbox.clone(), videos_in.clone())?;
    let o = videos_out.clone();
    let _ = node.uploaded.set(Box::new(move |shas| o.mark_uploaded(&shas)));
    tauri::async_runtime::spawn(outbox.clone().run(node.clone()));
    tauri::async_runtime::spawn(videos_out.clone().run(node.clone()));
    if let Some(e) = editor {
        videos_in.trust(&e.id);
        reachable(node.clone()); // the editor can bring a video at any time
    }
    if user.receive_clips && possible() {
        listen(app, node.clone(), data_dir.to_path_buf());
    }
    Ok(Sharing { inbox, outbox, node, videos_in, videos_out })
}

impl Sharing {
    /// From the first editor on, the finished videos keep their folder. True: something to save.
    pub fn keep_videos_dir(&self, user: &mut crate::UserSettings) -> bool {
        let keep = user.videos_dir.is_empty() && self.outbox.view().editor.is_some();
        if keep { user.videos_dir = self.videos_in.dir().to_string_lossy().into_owned() }
        keep
    }
}

/// Lets friends reach this PC; tries again until there is a network. Also fetches ffmpeg,
/// which makes the pictures of the clips.
fn listen(app: &AppHandle, node: std::sync::Arc<share_p2p::Node>, data_dir: PathBuf) {
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        if crate::tools::installed(&data_dir).is_some() { return }
        match crate::tools::ensure(&data_dir, |_| {}).await {
            Ok(_) => { let _ = h.emit("inbox", false); }
            Err(e) => crate::clog!("ERROR no ffmpeg for the pictures: {e:#}"),
        }
    });
    reachable(node);
}

fn reachable(node: std::sync::Arc<share_p2p::Node>) {
    tauri::async_runtime::spawn(async move {
        while let Err(e) = node.open().await {
            crate::log::once("editor network", &format!("ERROR can't listen for clips: {e:#}"));
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
}

/// The picture of a game as this PC knows it: kept from when it ran, or the store's.
fn game_picture(data_dir: &std::path::Path, game: &str) -> Option<Vec<u8>> {
    let named = |n: &str| n == game || clips::sanitize(n) == game;
    std::fs::read(data_dir.join("icons").join(format!("{}.png", clips::sanitize(game)))).ok()
        .or_else(|| crate::games::steam_icons().into_iter().find(|(n, _)| named(n)).and_then(|(_, p)| std::fs::read(p).ok()))
        .or_else(|| crate::games::exe_icons(&Default::default()).into_iter().find(|(n, _)| named(n)).map(|(_, b)| b))
}

/// The user's keys, or none in editor mode.
pub fn apply_keys(u: &crate::UserSettings) {
    use hotkey::Slot::*;
    let none = hotkey::Hotkey::none();
    for (slot, key) in [(Clip, &u.hotkey), (Record, &u.record_hotkey), (Screenshot, &u.screenshot_hotkey), (Master, &u.master_hotkey),
                        (Buffer, &u.buffer_hotkey), (Short, &u.short_hotkey), (Long, &u.long_hotkey)] {
        if let Err(e) = hotkey::apply(slot, if on() { &none } else { key }) {
            crate::clog!("{slot:?} key ignored: {e}");
        }
    }
}

/// `on`: editor mode or the normal clipper. `receive`: be (or stay) the group's editor.
#[tauri::command]
pub async fn set_editor_mode(app: AppHandle, state: State<'_, AppState>, on: bool, receive: bool) -> Result<(), String> {
    if !possible() {
        return Err(i18n::t("Editor mode is only on Windows"));
    }
    if state.status.lock().await.recording {
        return Err(i18n::t("Stop the recording first"));
    }
    if crate::project::exporting() {
        return Err(i18n::t("Your video is still being made. Wait a moment, or stop it first."));
    }
    let was = self::on();
    let (user, stopped) = {
        let mut u = state.user.lock().await;
        let stopped = u.receive_clips && !receive;
        (u.editor_mode, u.receive_clips) = (on, receive);
        if receive && u.inbox_dir.is_empty() {
            u.inbox_dir = state.sharing.inbox.dir().to_string_lossy().into_owned();
        }
        // An editor's Clipper runs in the background from the start of the PC; what the
        // clipper had chosen comes back afterwards.
        if on && u.before_editor.is_none() {
            u.before_editor = Some([u.autostart, u.autostart_tray, u.close_to_tray]);
            (u.autostart, u.autostart_tray, u.close_to_tray) = (true, true, true);
        } else if !on && !receive {
            if let Some([a, t, c]) = u.before_editor.take() {
                (u.autostart, u.autostart_tray, u.close_to_tray) = (a, t, c);
            }
        }
        u.save(&state.settings_file).map_err(|e| e.to_string())?;
        (u.clone(), stopped)
    };
    ON.store(on, Ordering::SeqCst);
    crate::clog!("editor mode {}, {} clips of friends", if on { "on" } else { "off" }, if receive { "receiving" } else { "not receiving" });
    let _ = crate::autostart::apply(user.autostart, user.autostart_tray);
    crate::CLOSE_TO_TRAY.store(user.close_to_tray, Ordering::SeqCst);
    let s = &state.sharing;
    s.inbox.set_open(receive);
    if stopped {
        s.inbox.forget_friends();
    }
    if receive {
        let _ = app.asset_protocol_scope().allow_directory(s.inbox.dir(), true);
        listen(&app, s.node.clone(), state.obs.data_dir.clone());
    }
    if was != on {
        apply_keys(&user);
        if on && state.status.lock().await.buffer {
            let _ = crate::modes::stop_buffer(&app).await;
        }
        state.obs.set_paused(on);
        crate::tray_mode();
        crate::set_status(&app, |st| {
            st.clipping_enabled = user.clipping_on();
            st.mic_missing = false;
        }).await;
    }
    let _ = app.emit("settings-changed", ());
    Ok(())
}

/// Windows Firewall: asked once, when someone becomes the editor. False: not allowed (yet).
#[tauri::command]
pub async fn editor_firewall(ask: bool) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let ok = crate::firewall::allowed() || (ask && crate::firewall::allow());
        crate::clog!("Windows Firewall: Clipper {}", if ok { "allowed" } else { "has no rule" });
        ok
    }).await.unwrap_or(false)
}

// ---------- what came in ----------

#[derive(serde::Serialize)]
pub struct InboxView {
    #[serde(flatten)]
    view: inbox::View,
    code: String,
    /// Clips that are in a video, and in which.
    videos: std::collections::HashMap<String, String>,
}

#[tauri::command(async)]
pub fn inbox_state(state: State<'_, AppState>) -> InboxView {
    let (mut view, videos) = (state.sharing.inbox.view(), crate::project::used(&state.obs.data_dir));
    view.clips.iter_mut().for_each(|c| c.clip.used |= videos.contains_key(&c.clip.id));
    InboxView { view, code: state.sharing.node.code(), videos }
}

#[tauri::command(async)]
pub fn inbox_friend(state: State<'_, AppState>, id: String, allow: bool, code: Option<String>) -> Result<(), String> {
    let r = state.sharing.inbox.set_friend(&id, allow, code.as_deref().unwrap_or(""));
    crate::clog!("editor: a friend {}: {r:?}", if allow { "allowed" } else { "not allowed" });
    if r == inbox::Answer::WrongCode {
        return Err(i18n::t("That isn't the right code. Ask your friend to read it out again."));
    }
    Ok(())
}

#[tauri::command(async)]
pub fn inbox_seen(state: State<'_, AppState>, ids: Vec<String>) {
    state.sharing.inbox.mark_seen(&ids);
}

/// A month's folder ("2026-11"), or all of them.
#[tauri::command]
pub fn inbox_open(state: State<'_, AppState>, month: Option<String>) -> Result<(), String> {
    let root = state.sharing.inbox.dir();
    let _ = std::fs::create_dir_all(&root);
    let dir = month.filter(|m| m.len() == 7 && m.bytes().all(|b| b.is_ascii_digit() || b == b'-')).map(|m| root.join(m)).filter(|d| d.is_dir()).unwrap_or(root);
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- sending ----------

#[tauri::command(async)]
pub fn outbox_state(state: State<'_, AppState>) -> outbox::View {
    state.sharing.outbox.view()
}

#[tauri::command(async)]
pub fn editor_pair(state: State<'_, AppState>, code: String, name: String) -> Result<(), String> {
    let id = share_p2p::parse_code(&code).ok_or_else(|| i18n::t("That is not an editor's code. Copy the whole code and paste it again."))?;
    if id.to_string() == state.sharing.node.code() {
        return Err(i18n::t("That is your own code. Ask the editor for theirs."));
    }
    if name.trim().is_empty() {
        return Err(i18n::t("Type your name, so the editor knows who you are."));
    }
    state.sharing.outbox.pair(id.to_string(), &name);
    state.sharing.videos_in.trust(&id.to_string());
    reachable(state.sharing.node.clone());
    let mut u = state.user.blocking_lock();
    if state.sharing.keep_videos_dir(&mut u) { u.save(&state.settings_file).map_err(|e| e.to_string())? }
    drop(u);
    crate::clog!("editor: code entered, asking to send clips");
    Ok(())
}

#[tauri::command(async)]
pub fn editor_name(state: State<'_, AppState>, name: String) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(i18n::t("Type your name, so the editor knows who you are."));
    }
    state.sharing.outbox.rename(&name);
    Ok(())
}

#[tauri::command(async)]
pub fn editor_unpair(state: State<'_, AppState>) {
    crate::clog!("editor: link removed");
    state.sharing.outbox.unpair();
    state.sharing.videos_in.set_open(false);
    state.sharing.videos_in.forget_friends();
}

// ---------- the finished video ----------

#[derive(serde::Serialize)]
pub struct Videos {
    /// The editor's side: on their way, arrived, on YouTube (`why` = "uploaded").
    out: outbox::View,
    /// The clipper's side: ready for YouTube (`seen` = done).
    got: Vec<inbox::ClipView>,
    coming: Vec<inbox::Coming>,
}

#[tauri::command(async)]
pub fn videos_state(state: State<'_, AppState>) -> Videos {
    let i = state.sharing.videos_in.view();
    Videos { out: state.sharing.videos_out.view(), got: i.clips, coming: i.coming }
}

/// The editor is done: the video goes to one of the friends.
#[tauri::command(async)]
pub fn video_send(state: State<'_, AppState>, path: String, to: String) -> Result<(), String> {
    let (s, p) = (&state.sharing, PathBuf::from(&path));
    let friend = s.inbox.view().friends.into_iter().find(|f| f.id == to).filter(|f| s.inbox.may_send(&f.id)).ok_or("no friend")?;
    if !p.starts_with(s.inbox.dir()) || !p.is_file() {
        return Err(i18n::t("This file is gone"));
    }
    let v = s.videos_out.view();
    if v.editor.as_ref().is_some_and(|e| e.id != to) && v.items.iter().any(|i| i.state == outbox::State::Waiting) {
        return Err(i18n::tf("Another video is still on its way to {name}", &[("name", &v.name)]));
    }
    // The name is what the page shows ("to Sem"); the clipper only knows "the editor".
    if v.editor.is_none_or(|e| e.id != to) { s.videos_out.pair(friend.id, &friend.name) }
    s.videos_out.add(&p, p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), inbox::now()).map_err(|e| e.to_string())?;
    crate::clog!("a finished video goes to a clipper");
    Ok(())
}

#[tauri::command(async)]
pub fn video_cancel(state: State<'_, AppState>, id: u64) {
    state.sharing.videos_out.cancel(id);
}

fn got(state: &AppState, id: &str) -> Result<PathBuf, String> {
    state.sharing.videos_in.view().clips.into_iter().find(|c| c.clip.id == id).map(|c| PathBuf::from(c.path)).ok_or_else(|| i18n::t("This file is gone"))
}

/// YouTube's upload page, with the file next to it to drag in.
#[tauri::command(async)]
pub fn video_upload(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let p = got(&state, &id)?;
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(opener).arg("https://www.youtube.com/upload").spawn().map_err(|e| e.to_string())?;
    clips::reveal(&p)
}

/// It is on YouTube: the editor hears it.
#[tauri::command(async)]
pub fn video_uploaded(state: State<'_, AppState>, id: String) -> Result<(), String> {
    got(&state, &id)?;
    state.sharing.videos_in.mark_seen(&[id.clone()]);
    state.sharing.outbox.tell_uploaded(&id);
    Ok(())
}

/// How many of `paths` were added (the others wait already).
#[tauri::command(async)]
pub fn send_to_editor(state: State<'_, AppState>, paths: Vec<String>, camera: bool) -> Result<usize, String> {
    let (dirs, rec) = (state.clip_dirs(), clips::Recorded::new(&state.obs.data_dir));
    let mut n = 0;
    for p in &paths {
        let p = clips::checked_in(&dirs, p)?;
        if !p.extension().is_some_and(|e| ["mp4", "mkv", "mov"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
            continue; // pictures stay here
        }
        let cam = if camera { crate::camera::Cams::new(&state.obs.data_dir).of(&p) } else { None };
        n += state.sharing.outbox.add_with(&p, outbox::game_of(&p), rec.of(&p), cam).map_err(|e| e.to_string())? as usize;
    }
    crate::clog!("to the editor: {n} clip(s) added to the queue");
    Ok(n)
}

#[tauri::command(async)]
pub fn outbox_cancel(state: State<'_, AppState>, id: u64) {
    state.sharing.outbox.cancel(id);
}

#[tauri::command(async)]
pub fn outbox_retry(state: State<'_, AppState>) {
    state.sharing.outbox.poke();
}
