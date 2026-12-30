//! Settings → Help → "Test camera": can Clipper read the camera while Discord has it?
//! Needed before clips can record the camera too. The camera is opened "shared, read only":
//! Windows hands out copies of the frames another program asked for, its settings stay as they
//! are. Only runs while a program uses a camera, or when the user says so (Windows doesn't
//! report every program: Discord in Early Access, 2026-12-23), and keeps nothing: it counts frames and
//! measures their brightness. The result also goes in the log.
//! Linux: a camera serves one program at a time, so besides the one in use the test tries the
//! virtual cameras (v4l2loopback) that something is feeding right now: a copy of the picture.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Camera {
    name: String,
    works: bool,
    fps: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Found {
    id: String,
    name: String,
}

/// The cameras of this PC, without opening one. On Linux the id is the name: /dev/videoN changes.
#[tauri::command]
pub async fn list_cameras() -> Vec<Found> {
    tauri::async_runtime::spawn_blocking(sys::list).await.unwrap_or_default()
}

/// `state`: gone (the chosen camera isn't connected), ask (Windows: no program seen, the user may test anyway), works, fails, lost (the other program's camera stopped), idle (nobody uses a
/// camera), none (no camera), denied (Windows' privacy setting).
#[derive(Serialize, Clone, Debug)]
pub struct Outcome {
    state: &'static str,
    cameras: Vec<Camera>,
}

fn state_of(cameras: &[Camera], denied: bool, still_used: bool) -> &'static str {
    if !still_used { "lost" }
    else if cameras.iter().any(|c| c.works) { "works" }
    else if denied { "denied" }
    else { "fails" }
}

/// A covered or black camera still counts frames: only a real picture works.
fn has_picture(fps: f64, brightness: u32) -> bool {
    fps >= 3.0 && brightness > 3
}

#[tauri::command]
pub async fn test_camera(state: tauri::State<'_, crate::AppState>, anyway: bool) -> Result<Outcome, String> {
    let chosen = state.user.lock().await.camera_id.clone();
    {
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        use std::sync::atomic::Ordering::SeqCst;
        if BUSY.swap(true, SeqCst) { return Err("the test is still running".into()) }
        // A camera driver can hang: the page gets its answer anyway, the thread frees BUSY.
        let job = tauri::async_runtime::spawn_blocking(move || {
            let r = sys::test(anyway, &chosen).map_err(|e| format!("{e:#}"));
            BUSY.store(false, SeqCst);
            r
        });
        let r = match tokio::time::timeout(std::time::Duration::from_secs(45), job).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => { BUSY.store(false, SeqCst); Err("the test stopped unexpectedly".into()) }
            Err(_) => Err("the camera did not answer".into()),
        };
        match &r {
            Ok(o) => crate::clog!("camera test: {} {:?}", o.state, o.cameras),
            Err(e) => crate::clog!("camera test: error: {e}"),
        }
        r
    }
}

#[cfg(windows)]
pub use sys::{cameras, colour, is_denied, open_shared, users as who, with_discord};

#[cfg(not(windows))]
pub use sys::{devices, has_copy, open_cameras};

#[cfg(not(windows))]
mod sys {
    use super::{has_picture, state_of, Camera, Outcome};
    use crate::clog;
    use anyhow::{bail, Result};
    use std::{collections::{BTreeMap, BTreeSet}, io::Read, path::Path, process::{Command, Stdio}};

    /// The small grey picture ffmpeg makes of every frame.
    const FRAME: usize = 64 * 36;
    const SECS: f64 = 4.0;

    fn is_virtual(dev: &str) -> bool {
        std::fs::canonicalize(format!("/sys/class/video4linux/{dev}")).is_ok_and(|p| p.starts_with("/sys/devices/virtual"))
    }

    /// Two virtual cameras: one for Discord and a copy Clipper can read.
    pub fn has_copy() -> bool {
        std::fs::read_dir("/sys/class/video4linux").into_iter().flatten().flatten().filter(|d| is_virtual(&d.file_name().to_string_lossy())).count() > 1
    }

    pub fn open_cameras() -> BTreeMap<String, BTreeSet<u32>> { open() }

    /// Which programs have which cameras open ("video0" → pids), Clipper itself left out.
    fn open() -> BTreeMap<String, BTreeSet<u32>> {
        let mut out: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        for p in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = p.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            if pid == std::process::id() { continue }
            for fd in std::fs::read_dir(p.path().join("fd")).into_iter().flatten().flatten() {
                let Ok(to) = std::fs::read_link(fd.path()) else { continue };
                if let Some(dev) = to.to_str().and_then(|t| t.strip_prefix("/dev/")).filter(|d| d.starts_with("video")) {
                    out.entry(dev.into()).or_default().insert(pid);
                }
            }
        }
        let wire: BTreeSet<u32> = out.values().flatten().copied().filter(|p| comm(*p) == "pipewire").collect();
        if !wire.is_empty() {
            match Command::new("pw-dump").output().map_err(anyhow::Error::from).and_then(|o| Ok(serde_json::from_slice(&o.stdout)?)) {
                Ok(dump) => through_pipewire(&mut out, &wire, &dump),
                Err(e) => clog!("camera: pw-dump: {e}"),
            }
        }
        out
    }

    /// The new Discord doesn't open the camera itself: PipeWire does, for it. In place of
    /// PipeWire come the programs that get the picture. `dump`: what `pw-dump` says.
    pub(super) fn through_pipewire(open: &mut BTreeMap<String, BTreeSet<u32>>, wire: &BTreeSet<u32>, dump: &serde_json::Value) {
        let all: Vec<_> = dump.as_array().into_iter().flatten().collect();
        let props = |id: &serde_json::Value| all.iter().find(|o| !id.is_null() && o["id"] == *id).map(|o| &o["info"]["props"]);
        for (dev, pids) in open.iter_mut().filter(|(_, p)| !p.is_disjoint(wire)) {
            let path = format!("/dev/{dev}");
            let readers: BTreeSet<u32> = all.iter().map(|o| &o["info"])
                .filter(|l| props(&l["output-node-id"]).is_some_and(|n| n["api.v4l2.path"] == path.as_str()))
                .filter_map(|l| props(&props(&l["input-node-id"])?["client.id"])?["pipewire.sec.pid"].as_u64())
                .map(|p| p as u32).collect();
            if !readers.is_empty() { pids.retain(|p| !wire.contains(p)); pids.extend(readers) }
        }
    }

    /// The cameras a program looks at. ffmpeg, OBS and scripts that feed a virtual camera
    /// aren't that: a real camera they hold only counts when nobody uses a virtual one.
    pub(super) fn watched(open: &BTreeMap<String, BTreeSet<u32>>, name: impl Fn(u32) -> String, is_virtual: impl Fn(&str) -> bool) -> BTreeSet<String> {
        let feeds = |pid: u32| matches!(name(pid).as_str(), "ffmpeg" | "obs" | "gst-launch-1.0");
        let seen: BTreeSet<String> = open.iter().filter(|(_, p)| p.iter().any(|p| !feeds(*p))).map(|(d, _)| d.clone()).collect();
        let copies: BTreeSet<String> = seen.iter().filter(|d| is_virtual(d)).cloned().collect();
        if copies.is_empty() { seen } else { copies }
    }

    fn comm(pid: u32) -> String {
        std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default().trim().to_string()
    }

    fn name_of(dev: &str) -> String {
        std::fs::read_to_string(format!("/sys/class/video4linux/{dev}/name")).unwrap_or_default().trim().to_string()
    }

    /// Device and name. A camera can have more devices: only the first gives a picture.
    pub fn devices() -> Vec<(String, String)> {
        let mut v: Vec<_> = std::fs::read_dir("/sys/class/video4linux").into_iter().flatten().flatten()
            .filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("video"))
            .filter(|n| std::fs::read_to_string(format!("/sys/class/video4linux/{n}/index")).is_ok_and(|i| i.trim() == "0"))
            .map(|n| { let name = name_of(&n); (n, name) }).collect();
        v.sort();
        v
    }

    pub fn list() -> Vec<super::Found> {
        let mut out: Vec<super::Found> = vec![];
        for (_, name) in devices() { if !out.iter().any(|f| f.name == name) { out.push(super::Found { id: name.clone(), name }) } }
        out
    }

    pub fn test(_anyway: bool, chosen: &str) -> Result<Outcome> {
        let mut all: Vec<String> = std::fs::read_dir("/sys/class/video4linux").into_iter().flatten().flatten()
            .filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.starts_with("video")).collect();
        all.sort();
        if all.is_empty() { return Ok(Outcome { state: "none", cameras: vec![] }) }
        let now = open();
        let used = watched(&now, comm, is_virtual);
        clog!("camera test: {} camera(s), open: {:?}, in use: {used:?}", all.len(),
            now.iter().map(|(d, p)| (d, p.iter().map(|p| comm(*p)).collect::<Vec<_>>())).collect::<Vec<_>>());
        if used.is_empty() { return Ok(Outcome { state: "idle", cameras: vec![] }) }
        // Never turns a camera on: only the one in use, and copies something is feeding.
        let mut tries: Vec<String> = all.into_iter().filter(|d| used.contains(d) || (is_virtual(d) && now.contains_key(d))).collect();
        if !chosen.is_empty() {
            if !devices().iter().any(|(_, n)| n == chosen) { return Ok(Outcome { state: "gone", cameras: vec![] }) }
            tries.retain(|d| name_of(d) == chosen);
        }
        tries.truncate(4);
        let mut out = vec![];
        for dev in tries {
            let name = name_of(&dev);
            let path = format!("/dev/{dev}");
            let (fps, light) = read(Path::new("ffmpeg"), &["-f", "v4l2", "-i", &path]).unwrap_or_else(|e| {
                clog!("camera test: {dev} {name}: {e:#}");
                (0.0, 0)
            });
            clog!("camera test: {dev} {name}: {fps:.1} frames a second, brightness {light} of 255");
            out.push(Camera { name, works: has_picture(fps, light), fps });
        }
        let after = watched(&open(), comm, is_virtual);
        clog!("camera test: afterwards in use: {after:?}");
        Ok(Outcome { state: state_of(&out, false, used.iter().any(|d| after.contains(d))), cameras: out })
    }

    /// Frames per second and the brightest frame's average, over a few seconds. The frames
    /// only go through a pipe.
    pub(super) fn read(ffmpeg: &Path, input: &[&str]) -> Result<(f64, u32)> {
        let mut c = Command::new(ffmpeg).args(["-hide_banner", "-nostdin", "-v", "error"]).args(input)
            .args(["-an", "-vf", "scale=64:36,format=gray", "-fps_mode", "passthrough", "-f", "rawvideo", "-"])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (mut pipe, mut err) = (c.stdout.take().unwrap(), c.stderr.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut f = vec![0u8; FRAME];
            while pipe.read_exact(&mut f).is_ok() {
                if tx.send((f.iter().map(|x| *x as u64).sum::<u64>() / FRAME as u64) as u32).is_err() { break }
            }
        });
        let errors = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });
        // Up to 5 s for the first frame, then count for a few seconds.
        let (mut n, mut light, mut first) = (0u32, 0u32, None);
        let begin = std::time::Instant::now();
        loop {
            let left = first.map_or(5.0 - begin.elapsed().as_secs_f64(), |t: std::time::Instant| SECS - t.elapsed().as_secs_f64());
            if left <= 0.0 { break }
            let Ok(l) = rx.recv_timeout(std::time::Duration::from_secs_f64(left)) else { break };
            first.get_or_insert_with(std::time::Instant::now);
            n += 1;
            light = light.max(l);
        }
        let _ = c.kill();
        let _ = c.wait();
        if n == 0 { bail!("no picture: {}", errors.join().unwrap_or_default().lines().last().unwrap_or("nothing came")) }
        Ok((n as f64 / SECS, light))
    }
}

#[cfg(windows)]
mod sys {
    use super::{has_picture, state_of, Camera, Outcome};
    use crate::clog;
    use anyhow::{bail, Context, Result};
    use std::{sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};
    use windows::{core::HSTRING, Devices::Enumeration::{DeviceClass, DeviceInformation}, Foundation::TypedEventHandler,
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap}, Media::Capture::{Frames::*, *}, Storage::Streams::{Buffer, DataReader},
        Win32::Media::MediaFoundation::{IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback, IMFSensorActivitiesReportCallback_Impl, IMFSensorActivityMonitor}};
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const DENIED: windows::core::HRESULT = windows::Win32::Foundation::E_ACCESSDENIED;

    /// The programs that use a camera right now (exe or package names, no paths), not Clipper
    /// itself. Two ways: the privacy page's list misses programs (a tester's Discord,
    /// 2026-12-23), so Windows' camera monitor is asked too.
    pub fn users() -> Vec<String> {
        let mut out = listed();
        let seen: Vec<String> = activity().unwrap_or_else(|e| { clog!("camera test: no camera monitor: {e:#}"); vec![] }).into_iter().map(|a| a.1).collect();
        let said = format!("privacy list {out:?}, camera monitor {seen:?}");
        static SAID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        if std::mem::replace(&mut *SAID.lock().unwrap(), said.clone()) != said { clog!("who uses the camera: {said}") }
        for n in seen { if !out.contains(&n) { out.push(n) } }
        out
    }

    /// Whether Discord has this camera now, as far as Windows says so. `only`: there is no other
    /// camera it can be (the privacy page's list doesn't say which one).
    pub fn with_discord(id: &str, only: bool) -> bool {
        let d = |n: &String| crate::soundapps::is_discord(n);
        activity().unwrap_or_default().iter().any(|(cam, n)| cam.eq_ignore_ascii_case(id) && d(n)) || (only && listed().iter().any(d))
    }

    #[windows::core::implement(IMFSensorActivitiesReportCallback)]
    struct OnReport(std::sync::mpsc::Sender<(String, Vec<u32>)>);

    impl IMFSensorActivitiesReportCallback_Impl for OnReport_Impl {
        fn OnActivitiesReport(&self, r: windows::core::Ref<IMFSensorActivitiesReport>) -> windows::core::Result<()> {
            let r = r.ok()?;
            unsafe {
                for i in 0..r.GetCount()? {
                    let cam = r.GetActivityReport(i)?;
                    let (mut link, mut n, mut pids) = ([0u16; 1024], 0, vec![]);
                    cam.GetSymbolicLink(&mut link, &mut n)?;
                    for k in 0..cam.GetProcessCount()? {
                        let p = cam.GetProcessActivity(k)?;
                        if p.GetStreamingState()?.as_bool() { pids.push(p.GetProcessId()?) }
                    }
                    let _ = self.0.send((windows::core::PCWSTR(link.as_ptr()).to_string().unwrap_or_default(), pids));
                }
            }
            Ok(())
        }
    }

    /// Windows' camera monitor. After the start it sends a row of reports, the first ones empty or
    /// half (until 0.10.0-test.8 only the first was read, so it never saw anybody): the last per camera counts. Loaded by hand: Windows N has no Media Foundation, and Clipper must
    /// start there too.
    /// Camera and program.
    pub(super) fn activity() -> Result<Vec<(String, String)>> {
        // It needs COM: a thread of its own, so no other work's thread changes.
        std::thread::spawn(|| {
            use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let r = with_media(monitor);
            unsafe { CoUninitialize() };
            r
        }).join().unwrap_or_else(|_| bail!("the camera monitor stopped"))
    }

    /// Media Foundation started around it.
    fn with_media(f: fn() -> Result<Vec<(String, String)>>) -> Result<Vec<(String, String)>> {
        use windows::{core::{s, w, HRESULT}, Win32::{Media::MediaFoundation::{MFSTARTUP_LITE, MF_VERSION}, System::LibraryLoader::{GetProcAddress, LoadLibraryW}}};
        unsafe {
            let dll = LoadLibraryW(w!("mfplat.dll"))?;
            let (Some(up), Some(down)) = (GetProcAddress(dll, s!("MFStartup")), GetProcAddress(dll, s!("MFShutdown"))) else { bail!("not in this Windows") };
            let up: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(up);
            let down: unsafe extern "system" fn() -> HRESULT = std::mem::transmute(down);
            up(MF_VERSION, MFSTARTUP_LITE).ok()?;
            let r = f();
            let _ = down();
            r
        }
    }

    fn monitor() -> Result<Vec<(String, String)>> {
        use windows::{core::{s, w, Interface, HRESULT}, Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW}};
        type Create = unsafe extern "system" fn(*mut std::ffi::c_void, *mut *mut std::ffi::c_void) -> HRESULT;
        let (tx, rx) = std::sync::mpsc::channel();
        let call: IMFSensorActivitiesReportCallback = OnReport(tx).into();
        let pids = unsafe {
            let Some(f) = GetProcAddress(LoadLibraryW(w!("mfsensorgroup.dll"))?, s!("MFCreateSensorActivityMonitor")) else { bail!("not in this Windows") };
            let create: Create = std::mem::transmute(f);
            let mut raw = std::ptr::null_mut();
            create(call.as_raw(), &mut raw).ok()?;
            let m = IMFSensorActivityMonitor::from_raw(raw);
            m.Start()?;
            let mut last = std::collections::HashMap::new();
            let begin = Instant::now();
            while let Ok((cam, p)) = rx.recv_timeout(Duration::from_millis(600)) {
                last.insert(cam, p);
                if begin.elapsed() > Duration::from_secs(2) { break }
            }
            let _ = m.Stop();
            last
        };
        let mut out: Vec<(String, String)> = vec![];
        for (cam, pid) in pids.into_iter().flat_map(|(c, p)| p.into_iter().map(move |p| (c.clone(), p))).filter(|p| p.1 != std::process::id()) {
            let n = crate::games::path_of(pid).and_then(|p| p.rsplit(['\\', '/']).next().map(String::from)).unwrap_or_else(|| format!("program {pid}"));
            let a = (cam, n);
            if !a.1.to_lowercase().starts_with("clipper") && !out.contains(&a) { out.push(a) }
        }
        Ok(out)
    }

    /// As Windows' own privacy page knows them.
    fn listed() -> Vec<String> {
        const K: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
        let mut out = vec![];
        for (sub, plain) in [("", false), (r"\NonPackaged", true)] {
            let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!("{K}{sub}")) else { continue };
            for n in k.enum_keys().flatten().filter(|n| n != "NonPackaged") {
                let Ok(p) = k.open_subkey(&n) else { continue };
                let start: u64 = p.get_value("LastUsedTimeStart").unwrap_or(0);
                let stop: u64 = p.get_value("LastUsedTimeStop").unwrap_or(1);
                let name = if plain { n.rsplit('#').next().unwrap_or(&n).to_string() } else { n };
                if start > 0 && stop == 0 && !name.to_lowercase().starts_with("clipper") { out.push(name) }
            }
        }
        out
    }

    fn all() -> Result<Vec<(HSTRING, String)>> {
        let l = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.get()?;
        (0..l.Size()?).map(|i| { let c = l.GetAt(i)?; Ok((c.Id()?, c.Name()?.to_string())) }).collect()
    }

    /// Id and name.
    pub fn cameras() -> Vec<(String, String)> { list().into_iter().map(|f| (f.id, f.name)).collect() }

    pub fn is_denied(e: &anyhow::Error) -> bool { e.downcast_ref::<windows::core::Error>().is_some_and(|e| e.code() == DENIED) }

    pub fn list() -> Vec<super::Found> {
        all().unwrap_or_else(|e| { clog!("cameras: {e:#}"); vec![] }).into_iter().map(|(id, name)| super::Found { id: id.to_string(), name }).collect()
    }

    pub fn test(anyway: bool, chosen: &str) -> Result<Outcome> {
        let mut cams = all()?;
        let n = cams.len();
        if n == 0 { return Ok(Outcome { state: "none", cameras: vec![] }) }
        let before = users();
        let names: Vec<String> = cams.iter().map(|c| c.1.clone()).collect();
        clog!("camera test: {n} camera(s) {names:?}, in use by {before:?}{}", if anyway { ", testing anyway" } else { "" });
        if !chosen.is_empty() {
            cams.retain(|c| c.0.to_string() == chosen);
            clog!("camera test: only the chosen one: {:?}", cams.first().map(|c| &c.1));
            if cams.is_empty() { return Ok(Outcome { state: "gone", cameras: vec![] }) }
        }
        // Never turns a camera on by itself.
        if before.is_empty() && !anyway { return Ok(Outcome { state: "ask", cameras: vec![] }) }
        let (mut out, mut denied) = (vec![], false);
        let start = Instant::now();
        for (id, name) in cams {
            if start.elapsed() > Duration::from_secs(25) { break }
            let (fps, light) = read(&id).unwrap_or_else(|e| {
                clog!("camera test: {name}: {e:#}");
                denied |= is_denied(&e);
                (0.0, 0)
            });
            clog!("camera test: {name}: {fps:.1} frames a second, brightness {light} of 255");
            out.push(Camera { name, works: has_picture(fps, light), fps });
        }
        let after = users();
        clog!("camera test: afterwards in use by {after:?}");
        Ok(Outcome { state: state_of(&out, denied, before.is_empty() || before.iter().any(|b| after.contains(b))), cameras: out })
    }

    fn brightness(b: &SoftwareBitmap) -> Result<u32> {
        let g = SoftwareBitmap::Convert(b, BitmapPixelFormat::Gray8)?;
        let buf = Buffer::Create((g.PixelWidth()? * g.PixelHeight()?) as u32)?;
        g.CopyToBuffer(&buf)?;
        let mut v = vec![0u8; buf.Length()? as usize];
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
        Ok((v.iter().map(|x| *x as u64).sum::<u64>() / v.len().max(1) as u64) as u32)
    }

    /// Open to look along: nothing of the camera changes, and it only goes on once it is read.
    pub fn open_shared(id: &HSTRING) -> Result<MediaCapture> {
        let s = MediaCaptureInitializationSettings::new()?;
        s.SetVideoDeviceId(id)?;
        s.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
        s.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        s.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        let cap = MediaCapture::new()?;
        cap.InitializeWithSettingsAsync(&s)?.get()?;
        Ok(cap)
    }

    /// Frames per second and the brightest frame's average, over a few seconds.
    fn read(id: &HSTRING) -> Result<(f64, u32)> {
        let cap = open_shared(id)?;
        let r = watch(&cap);
        let _ = cap.Close(); // also after an error: never keep the camera
        r
    }

    pub fn colour(cap: &MediaCapture) -> Result<MediaFrameSource> {
        let mut found = None;
        for kv in cap.FrameSources()? {
            let src = kv.Value()?;
            let i = src.Info()?;
            if i.SourceKind()? == MediaFrameSourceKind::Color
                && (found.is_none() || i.MediaStreamType()? == MediaStreamType::VideoRecord) { found = Some(src) }
        }
        found.context("no colour picture")
    }

    fn watch(cap: &MediaCapture) -> Result<(f64, u32)> {
        let src = colour(cap)?;
        let reader = cap.CreateFrameReaderAsync(&src)?.get()?;
        let (count, light) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let (c2, l2) = (count.clone(), light.clone());
        reader.FrameArrived(&TypedEventHandler::new(move |r: windows::core::Ref<MediaFrameReader>, _| {
            if let Some(fr) = r.as_ref().and_then(|r| r.TryAcquireLatestFrame().ok()) {
                if c2.fetch_add(1, Relaxed) % 15 == 0 {
                    if let Some(x) = fr.VideoMediaFrame().and_then(|v| v.SoftwareBitmap()).ok().and_then(|b| brightness(&b).ok()) {
                        l2.fetch_max(x, Relaxed);
                    }
                }
            }
            Ok(())
        }))?;
        let st = reader.StartAsync()?.get()?;
        if st != MediaFrameReaderStartStatus::Success { bail!("could not start reading ({})", st.0) }
        let t = Instant::now();
        std::thread::sleep(Duration::from_secs(6));
        let fps = count.load(Relaxed) as f64 / t.elapsed().as_secs_f64();
        let _ = reader.StopAsync().and_then(|a| a.get());
        Ok((fps, light.load(Relaxed)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The build machine has no camera: asking must work and find nobody.
    #[cfg(windows)]
    #[test]
    fn windows_camera_monitor_answers() {
        // Windows Server (GitHub) may come without Media Foundation.
        let r = sys::activity();
        println!("camera monitor: {r:?}");
        assert!(r.as_ref().map_or_else(|e| format!("{e:#}").contains("0x8007007E"), |v| v.is_empty()), "{r:?}");
    }

    #[cfg(not(windows))]
    #[test]
    fn finds_the_camera_in_use() {
        use std::collections::{BTreeMap, BTreeSet};
        let name = |p: u32| ["", "Discord", "ffmpeg", "webcamd.py"][p as usize].to_string();
        let virt = |d: &str| d.len() == 7; // video10, video11
        let open = |l: &[(&str, &[u32])]| l.iter().map(|(d, p)| (d.to_string(), p.iter().copied().collect::<BTreeSet<u32>>())).collect::<BTreeMap<_, _>>();
        let used = |l: &[(&str, &[u32])]| sys::watched(&open(l), name, virt).into_iter().collect::<Vec<_>>();
        assert_eq!(used(&[("video0", &[1])]), ["video0"]);
        assert_eq!(used(&[("video0", &[3]), ("video10", &[1, 2]), ("video11", &[2])]), ["video10"]);
        assert!(used(&[("video10", &[2])]).is_empty());
    }

    /// As the new Discord does it: 7 = PipeWire, 1 = Discord, 2 = the ffmpeg behind both cameras.
    #[cfg(not(windows))]
    #[test]
    fn finds_who_gets_the_camera_through_pipewire() {
        use std::collections::{BTreeMap, BTreeSet};
        let set = |p: &[u32]| p.iter().copied().collect::<BTreeSet<u32>>();
        let mut open: BTreeMap<_, _> = [("video10", set(&[2, 7])), ("video11", set(&[2])), ("video12", set(&[7]))].map(|(d, p)| (d.to_string(), p)).into();
        let dump = serde_json::json!([
            { "id": 91, "info": { "props": { "api.v4l2.path": "/dev/video10", "client.id": 33 } } },
            { "id": 92, "info": { "props": { "api.v4l2.path": "/dev/video12", "client.id": 33 } } },
            { "id": 144, "info": { "props": { "node.name": "discord-camera", "client.id": 109 } } },
            { "id": 109, "info": { "props": { "pipewire.sec.pid": 1 } } },
            { "id": 150, "info": { "output-node-id": 91, "input-node-id": 144, "props": {} } },
        ]);
        sys::through_pipewire(&mut open, &set(&[7]), &dump);
        assert_eq!(open["video10"], set(&[1, 2]));
        assert_eq!(open["video11"], set(&[2]));
        assert_eq!(open["video12"], set(&[7])); // nobody found: PipeWire stays
    }

    /// Who looks at the cameras of this PC right now. Opens none. `cargo test -- --ignored --nocapture cameras_here`
    #[cfg(not(windows))]
    #[test]
    #[ignore]
    fn cameras_here() {
        for (d, p) in sys::open_cameras() { println!("{d}: {:?}", p.iter().map(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default().trim().to_string()).collect::<Vec<_>>()) }
    }

    #[cfg(not(windows))]
    #[test]
    fn counts_a_picture_but_not_a_black_one() {
        let run = |src: &str| sys::read(std::path::Path::new("ffmpeg"), &["-re", "-f", "lavfi", "-i", src]);
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| run("testsrc=s=320x180:r=30").unwrap());
            let b = s.spawn(|| run("color=black:s=320x180:r=30").unwrap());
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!((20.0..40.0).contains(&a.0) && has_picture(a.0, a.1), "{a:?}");
        assert!(!has_picture(b.0, b.1), "{b:?}");
        assert!(run("nosuchsource").is_err());
    }

    #[test]
    fn the_answer_is_honest() {
        let cam = |works| Camera { name: "c".into(), works, fps: 30.0 };
        assert_eq!(state_of(&[cam(false), cam(true)], true, true), "works");
        assert_eq!(state_of(&[cam(true)], false, false), "lost"); // it took the camera from Discord
        assert_eq!(state_of(&[cam(false)], true, true), "denied");
        assert_eq!(state_of(&[cam(false)], false, true), "fails");
        assert!(has_picture(30.0, 90) && !has_picture(30.0, 0) && !has_picture(0.0, 90));
    }
}
