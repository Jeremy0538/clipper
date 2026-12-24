//! cam.exe on            the made-up camera exists until this program ends
//! cam.exe use <secs>    a program that uses it the way Discord does (Media Foundation, not shared)
//! cam.exe seen <secs>   what Windows' camera monitor reports
//! cam.exe read <secs>   the same, and reads
//! cam.exe watch <secs>  opens it shared and read only without reading: what does Windows tell?
use std::time::{Duration, Instant};
use windows::{core::*, Foundation::TypedEventHandler, Devices::Enumeration::*, Media::Capture::*, Win32::{Media::MediaFoundation::*, System::Com::*}};

#[windows_core::implement(IMFSensorActivitiesReportCallback)]
struct OnReport(Instant);
impl IMFSensorActivitiesReportCallback_Impl for OnReport_Impl {
    fn OnActivitiesReport(&self, r: Ref<IMFSensorActivitiesReport>) -> Result<()> { unsafe {
        let r = r.ok()?;
        for i in 0..r.GetCount()? { let c = r.GetActivityReport(i)?; for k in 0..c.GetProcessCount()? {
            let p = c.GetProcessActivity(k)?;
            println!("{:.1} s: program {} streaming {}", self.0.elapsed().as_secs_f64(), p.GetProcessId()?, p.GetStreamingState()?.as_bool());
        } }
        println!("{:.1} s: report with {} camera(s)", self.0.elapsed().as_secs_f64(), r.GetCount()?);
        Ok(())
    } }
}

fn main() -> Result<()> { unsafe {
    let a: Vec<String> = std::env::args().collect();
    let secs = Duration::from_secs(a.get(2).and_then(|s| s.parse().ok()).unwrap_or(600));
    CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
    let t = Instant::now();
    match a[1].as_str() {
        "on" => {
            let c = MFCreateVirtualCamera(MFVirtualCameraType_SoftwareCameraSource, MFVirtualCameraLifetime_Session, MFVirtualCameraAccess_CurrentUser,
                w!("Clipper test"), w!("{6F0C1D52-7F0E-4A53-9C1E-0C11BB3E7CA1}"), None)?;
            c.Start(None)?;
            println!("on");
            std::thread::sleep(secs);
            c.Remove()?;
        }
        "use" => {
            let mut at = None;
            MFCreateAttributes(&mut at, 1)?;
            let at = at.unwrap();
            at.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            MFEnumDeviceSources(&at, &mut p, &mut n)?;
            println!("{n} camera(s)");
            let src: IMFMediaSource = (*p).as_ref().unwrap().ActivateObject()?;
            let r = MFCreateSourceReaderFromMediaSource(&src, None)?;
            let mut got = 0;
            while t.elapsed() < secs {
                let (mut s, mut i, mut f, mut at) = (None, 0, 0, 0);
                r.ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, Some(&mut i), Some(&mut f), Some(&mut at), Some(&mut s))?;
                got += s.is_some() as u32;
            }
            println!("{got} frames");
            src.Shutdown()?;
        }
        "seen" => {
            let m = MFCreateSensorActivityMonitor(&IMFSensorActivitiesReportCallback::from(OnReport(t)))?;
            m.Start()?;
            std::thread::sleep(secs);
            m.Stop()?;
        }
        _ => {
            let l = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.get()?;
            let s = MediaCaptureInitializationSettings::new()?;
            s.SetVideoDeviceId(&l.GetAt(0)?.Id()?)?;
            s.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
            s.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
            let cap = MediaCapture::new()?;
            cap.InitializeWithSettingsAsync(&s)?.get()?;
            cap.CaptureDeviceExclusiveControlStatusChanged(&TypedEventHandler::new(move |_, e: Ref<MediaCaptureDeviceExclusiveControlStatusChangedEventArgs>| {
                println!("{:.1} s: status {:?} (0 = nobody has it, 1 = somebody has it)", t.elapsed().as_secs_f64(), e.ok()?.Status()?.0);
                Ok(())
            }))?;
            println!("{:.1} s: open, not reading", t.elapsed().as_secs_f64());
            if a[1] == "read" {
                let src = cap.FrameSources()?.into_iter().next().unwrap().Value()?;
                let rd = cap.CreateFrameReaderAsync(&src)?.get()?;
                let n = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
                let n2 = n.clone();
                rd.FrameArrived(&TypedEventHandler::new(move |r: Ref<Frames::MediaFrameReader>, _| { if r.ok()?.TryAcquireLatestFrame().is_ok() { n2.fetch_add(1, std::sync::atomic::Ordering::Relaxed); } Ok(()) }))?;
                println!("start: {}", rd.StartAsync()?.get()?.0);
                while t.elapsed() < secs { std::thread::sleep(Duration::from_secs(1)); println!("{:.1} s: {} frames", t.elapsed().as_secs_f64(), n.swap(0, std::sync::atomic::Ordering::Relaxed)); }
                return Ok(());
            }
            std::thread::sleep(secs);
        }
    }
    Ok(())
} }
