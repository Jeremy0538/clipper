//! Can Clipper read the camera along with Discord, without taking it over?
//! Opens it "shared, read only": Windows then hands out copies of the frames another program
//! asked for. Nothing is saved: only the number of frames and their brightness are shown.
use std::{sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc}, time::{Duration, Instant}};

use anyhow::{bail, Result};
use windows::{core::HSTRING, Devices::Enumeration::{DeviceClass, DeviceInformation}, Foundation::TypedEventHandler,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap}, Media::Capture::{Frames::*, *}, Storage::Streams::{Buffer, DataReader}};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

use crate::say;

/// The programs that use a camera right now, as Windows' own privacy page knows them.
fn users() -> Vec<String> {
    const K: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
    let mut out = vec![];
    for (sub, plain) in [("", false), (r"\NonPackaged", true)] {
        let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!("{K}{sub}")) else { continue };
        for n in k.enum_keys().flatten().filter(|n| n != "NonPackaged") {
            let Ok(p) = k.open_subkey(&n) else { continue };
            let start: u64 = p.get_value("LastUsedTimeStart").unwrap_or(0);
            let stop: u64 = p.get_value("LastUsedTimeStop").unwrap_or(1);
            if start > 0 && stop == 0 { out.push(if plain { n.rsplit('#').next().unwrap_or(&n).to_string() } else { n }) }
        }
    }
    out
}

fn brightness(b: &SoftwareBitmap) -> Result<u32> {
    let g = SoftwareBitmap::Convert(b, BitmapPixelFormat::Gray8)?;
    let n = (g.PixelWidth()? * g.PixelHeight()?) as u32;
    let buf = Buffer::Create(n)?;
    g.CopyToBuffer(&buf)?;
    let mut v = vec![0u8; buf.Length()? as usize];
    DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
    Ok((v.iter().map(|x| *x as u64).sum::<u64>() / v.len().max(1) as u64) as u32)
}

pub fn test() -> Result<()> {
    let cams = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.get()?;
    let n = cams.Size()?;
    if n == 0 { bail!("Windows finds no camera on this PC") }
    say("Turn your camera on in Discord first and leave it on. This test never turns it on by itself.");
    let t = Instant::now();
    while !users().iter().any(|u| u.to_lowercase().contains("discord")) {
        if t.elapsed() > Duration::from_secs(180) { bail!("Discord did not turn on a camera within 3 minutes (in use by: {:?})", users()) }
        std::thread::sleep(Duration::from_secs(1));
    }
    say(format!("In use by: {:?}\nReading along for 15 seconds. Does your camera keep running in Discord?\n", users()));
    for i in 0..n {
        let c = cams.GetAt(i)?;
        let name = c.Name()?;
        match read(&c.Id()?) {
            Ok(s) => say(format!("{name}: {s}")),
            Err(e) => say(format!("{name}: FAILED: {e:#}")),
        }
    }
    say(format!("\nAfterwards in use by: {:?}", users()));
    Ok(())
}

fn read(id: &HSTRING) -> Result<String> {
    let s = MediaCaptureInitializationSettings::new()?;
    s.SetVideoDeviceId(id)?;
    s.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
    s.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    s.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
    let cap = MediaCapture::new()?;
    cap.InitializeWithSettingsAsync(&s)?.get()?;
    let mut found = None;
    for kv in cap.FrameSources()? {
        let src = kv.Value()?;
        let i = src.Info()?;
        if i.SourceKind()? == MediaFrameSourceKind::Color
            && (found.is_none() || i.MediaStreamType()? == MediaStreamType::VideoRecord) { found = Some(src) }
    }
    let Some(src) = found else { bail!("no colour picture") };
    let f = src.CurrentFormat()?;
    let v = f.VideoFormat()?;
    let shape = format!("{}x{} {}", v.Width()?, v.Height()?, f.Subtype()?);
    let reader = cap.CreateFrameReaderAsync(&src)?.get()?;
    let (count, light) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let (c2, l2) = (count.clone(), light.clone());
    reader.FrameArrived(&TypedEventHandler::new(move |r: windows::core::Ref<MediaFrameReader>, _| {
        if let Some(r) = r.as_ref() {
            if let Ok(fr) = r.TryAcquireLatestFrame() {
                if c2.fetch_add(1, Relaxed) % 15 == 0 {
                    if let Ok(b) = fr.VideoMediaFrame().and_then(|v| v.SoftwareBitmap()) {
                        if let Ok(x) = brightness(&b) { l2.fetch_max(x, Relaxed); }
                    }
                }
            }
        }
        Ok(())
    }))?;
    let st = reader.StartAsync()?.get()?;
    if st != MediaFrameReaderStartStatus::Success { bail!("could not start reading ({})", st.0) }
    std::thread::sleep(Duration::from_secs(15));
    reader.StopAsync()?.get()?;
    cap.Close()?;
    let n = count.load(Relaxed);
    let l = light.load(Relaxed);
    Ok(format!("{}: {shape}, {:.1} frames a second, brightness {l} of 255", if n > 30 && l > 3 { "WORKS" } else { "NO PICTURE" }, n as f64 / 15.0))
}
