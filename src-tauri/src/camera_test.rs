//! Settings → Help → "Test camera" (Windows): can Clipper read the camera while Discord has it?
//! Needed before clips can record the camera too. The camera is opened "shared, read only":
//! Windows hands out copies of the frames another program asked for, its settings stay as they
//! are. Only runs while a program uses a camera, and keeps nothing: it counts frames and
//! measures their brightness. The result also goes in the log.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Camera {
    name: String,
    works: bool,
    fps: f64,
}

/// `state`: works, fails, lost (the other program's camera stopped), idle (nobody uses a
/// camera), none (no camera), denied (Windows' privacy setting).
#[derive(Serialize, Clone, Debug)]
pub struct Outcome {
    state: &'static str,
    cameras: Vec<Camera>,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn state_of(cameras: &[Camera], denied: bool, still_used: bool) -> &'static str {
    if !still_used { "lost" }
    else if cameras.iter().any(|c| c.works) { "works" }
    else if denied { "denied" }
    else { "fails" }
}

/// A covered or black camera still counts frames: only a real picture works.
#[cfg_attr(not(windows), allow(dead_code))]
fn has_picture(fps: f64, brightness: u32) -> bool {
    fps >= 3.0 && brightness > 3
}

#[tauri::command]
pub async fn test_camera() -> Result<Outcome, String> {
    #[cfg(windows)]
    {
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        use std::sync::atomic::Ordering::SeqCst;
        if BUSY.swap(true, SeqCst) { return Err("the test is still running".into()) }
        // A camera driver can hang: the page gets its answer anyway, the thread frees BUSY.
        let job = tauri::async_runtime::spawn_blocking(|| {
            let r = win::test().map_err(|e| format!("{e:#}"));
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
    #[cfg(not(windows))]
    Err("only on Windows".into())
}

#[cfg(windows)]
mod win {
    use super::{has_picture, state_of, Camera, Outcome};
    use crate::clog;
    use anyhow::{bail, Result};
    use std::{sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};
    use windows::{core::HSTRING, Devices::Enumeration::{DeviceClass, DeviceInformation}, Foundation::TypedEventHandler,
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap}, Media::Capture::{Frames::*, *}, Storage::Streams::{Buffer, DataReader}};
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const DENIED: windows::core::HRESULT = windows::Win32::Foundation::E_ACCESSDENIED;

    /// The programs that use a camera right now, as Windows' own privacy page knows them
    /// (exe or package names, no paths). Not Clipper itself.
    fn users() -> Vec<String> {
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

    pub fn test() -> Result<Outcome> {
        let cams = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.get()?;
        let n = cams.Size()?;
        if n == 0 { return Ok(Outcome { state: "none", cameras: vec![] }) }
        let before = users();
        clog!("camera test: {n} camera(s), in use by {before:?}");
        // Never turns a camera on by itself.
        if before.is_empty() { return Ok(Outcome { state: "idle", cameras: vec![] }) }
        let (mut out, mut denied) = (vec![], false);
        let start = Instant::now();
        for i in 0..n {
            if start.elapsed() > Duration::from_secs(25) { break }
            let c = cams.GetAt(i)?;
            let name = c.Name()?.to_string();
            let (fps, light) = read(&c.Id()?).unwrap_or_else(|e| {
                clog!("camera test: {name}: {e:#}");
                denied |= e.downcast_ref::<windows::core::Error>().is_some_and(|e| e.code() == DENIED);
                (0.0, 0)
            });
            clog!("camera test: {name}: {fps:.1} frames a second, brightness {light} of 255");
            out.push(Camera { name, works: has_picture(fps, light), fps });
        }
        let after = users();
        clog!("camera test: afterwards in use by {after:?}");
        Ok(Outcome { state: state_of(&out, denied, before.iter().any(|b| after.contains(b))), cameras: out })
    }

    fn brightness(b: &SoftwareBitmap) -> Result<u32> {
        let g = SoftwareBitmap::Convert(b, BitmapPixelFormat::Gray8)?;
        let buf = Buffer::Create((g.PixelWidth()? * g.PixelHeight()?) as u32)?;
        g.CopyToBuffer(&buf)?;
        let mut v = vec![0u8; buf.Length()? as usize];
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
        Ok((v.iter().map(|x| *x as u64).sum::<u64>() / v.len().max(1) as u64) as u32)
    }

    /// Frames per second and the brightest frame's average, over a few seconds.
    fn read(id: &HSTRING) -> Result<(f64, u32)> {
        let s = MediaCaptureInitializationSettings::new()?;
        s.SetVideoDeviceId(id)?;
        s.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
        s.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        s.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        let cap = MediaCapture::new()?;
        cap.InitializeWithSettingsAsync(&s)?.get()?;
        let r = watch(&cap);
        let _ = cap.Close(); // also after an error: never keep the camera
        r
    }

    fn watch(cap: &MediaCapture) -> Result<(f64, u32)> {
        let mut found = None;
        for kv in cap.FrameSources()? {
            let src = kv.Value()?;
            let i = src.Info()?;
            if i.SourceKind()? == MediaFrameSourceKind::Color
                && (found.is_none() || i.MediaStreamType()? == MediaStreamType::VideoRecord) { found = Some(src) }
        }
        let Some(src) = found else { bail!("no colour picture") };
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
