//! A made-up webcam for the test VM (Windows 11's own virtual cameras): 1280x720, 30 frames a
//! second, plain grey whose brightness tells the clock, so a recording can be checked:
//! luma = 40 + 16 * (seconds since 1970 modulo 10).
#![allow(non_snake_case)]
use std::{ffi::c_void, sync::{mpsc, Arc, Mutex}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use windows::{core::*, Win32::{Foundation::*, Media::{KernelStreaming::*, MediaFoundation::*}, System::Com::{StructuredStorage::PROPVARIANT, *}}};
use windows_core::implement;

pub const ID: GUID = GUID::from_u128(0x6f0c1d52_7f0e_4a53_9c1e_0c11bb3e7ca1);
const W: u32 = 1280;
const H: u32 = 720;

fn attributes() -> Result<IMFAttributes> { let mut a = None; unsafe { MFCreateAttributes(&mut a, 8)? }; Ok(a.unwrap()) }

fn mark(a: &IMFAttributes) -> Result<()> { unsafe {
    a.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
    a.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
    a.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
    a.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, 1)
} }

#[implement(IMFMediaStream2, IKsControl)]
struct Stream { queue: IMFMediaEventQueue, desc: IMFStreamDescriptor, source: Mutex<Option<IMFMediaSource>>, state: Arc<Mutex<MF_STREAM_STATE>>, ask: Mutex<Option<mpsc::Sender<Token>>> }
struct Token(Option<IUnknown>);
unsafe impl Send for Token {}
struct Queue(IMFMediaEventQueue);
unsafe impl Send for Queue {}

fn sample() -> Result<IMFSample> { unsafe {
    let len = W * H * 3 / 2;
    let buf = MFCreateMemoryBuffer(len)?;
    let mut p = std::ptr::null_mut();
    buf.Lock(&mut p, None, None)?;
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64() % 10.0;
    std::ptr::write_bytes(p, (40.0 + 16.0 * s) as u8, (W * H) as usize);
    std::ptr::write_bytes(p.add((W * H) as usize), 128, (W * H / 2) as usize);
    buf.Unlock()?;
    buf.SetCurrentLength(len)?;
    let s = MFCreateSample()?;
    s.AddBuffer(&buf)?;
    s.SetSampleTime(MFGetSystemTime())?;
    s.SetSampleDuration(333_333)?;
    Ok(s)
} }

macro_rules! events { ($t:ident) => {
    impl IMFMediaEventGenerator_Impl for $t {
        fn GetEvent(&self, f: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> { unsafe { self.queue.GetEvent(f.0) } }
        fn BeginGetEvent(&self, c: Ref<IMFAsyncCallback>, s: Ref<IUnknown>) -> Result<()> { unsafe { self.queue.BeginGetEvent(c.as_ref(), s.as_ref()) } }
        fn EndGetEvent(&self, r: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> { unsafe { self.queue.EndGetEvent(r.as_ref()) } }
        fn QueueEvent(&self, m: u32, g: *const GUID, h: HRESULT, v: *const PROPVARIANT) -> Result<()> { unsafe { self.queue.QueueEventParamVar(m, g, h, v) } }
    }
    impl IKsControl_Impl for $t {
        fn KsProperty(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> { Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into()) }
        fn KsMethod(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> { Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into()) }
        fn KsEvent(&self, _: *const KSIDENTIFIER, _: u32, _: *mut c_void, _: u32, _: *mut u32) -> Result<()> { Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into()) }
    }
} }
events!(Stream_Impl);
events!(Source_Impl);

impl Stream_Impl {
    fn run(&self) -> Result<()> {
        let (tx, rx) = mpsc::channel::<Token>();
        *self.ask.lock().unwrap() = Some(tx);
        *self.state.lock().unwrap() = MF_STREAM_STATE_RUNNING;
        let (q, state) = (Queue(self.queue.clone()), self.state.clone());
        std::thread::spawn(move || {
            let q = q;
            let mut next = Instant::now();
            while let Ok(t) = rx.recv() {
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
                next = (next + Duration::from_micros(33_333)).max(Instant::now());
                if *state.lock().unwrap() != MF_STREAM_STATE_RUNNING { continue }
                let _ = (|| unsafe {
                    let s = sample()?;
                    if let Some(t) = &t.0 { s.SetUnknown(&MFSampleExtension_Token, t)?; }
                    q.0.QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &s)
                })();
            }
        });
        unsafe { self.queue.QueueEventParamVar(MEStreamStarted.0 as u32, &GUID::zeroed(), S_OK, &PROPVARIANT::default()) }
    }
    fn halt(&self) -> Result<()> {
        *self.state.lock().unwrap() = MF_STREAM_STATE_STOPPED;
        *self.ask.lock().unwrap() = None;
        unsafe { self.queue.QueueEventParamVar(MEStreamStopped.0 as u32, &GUID::zeroed(), S_OK, &PROPVARIANT::default()) }
    }
}

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> { self.source.lock().unwrap().clone().ok_or(MF_E_SHUTDOWN.into()) }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> { Ok(self.desc.clone()) }
    fn RequestSample(&self, t: Ref<IUnknown>) -> Result<()> {
        self.ask.lock().unwrap().as_ref().and_then(|a| a.send(Token(t.cloned())).ok()).ok_or(MF_E_INVALIDREQUEST.into())
    }
}
impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, v: MF_STREAM_STATE) -> Result<()> { if v == MF_STREAM_STATE_RUNNING { self.run() } else { self.halt() } }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> { Ok(*self.state.lock().unwrap()) }
}

#[implement(IMFMediaSourceEx, IMFGetService, IKsControl)]
struct Source { queue: IMFMediaEventQueue, pres: IMFPresentationDescriptor, stream: ComObject<Stream>, attrs: IMFAttributes, sattrs: IMFAttributes, begun: Mutex<bool> }

impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, _: *mut *mut c_void) -> Result<()> { Err(MF_E_UNSUPPORTED_SERVICE.into()) }
}
impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> { Ok(MFMEDIASOURCE_IS_LIVE.0 as u32) }
    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> { unsafe { self.pres.Clone() } }
    fn Start(&self, _: Ref<IMFPresentationDescriptor>, _: *const GUID, _: *const PROPVARIANT) -> Result<()> { unsafe {
        let had = std::mem::replace(&mut *self.begun.lock().unwrap(), true);
        *self.stream.source.lock().unwrap() = Some(self.to_interface::<IMFMediaSourceEx>().cast()?);
        let s: IMFMediaStream2 = self.stream.to_interface();
        self.queue.QueueEventParamUnk(if had { MEUpdatedStream } else { MENewStream }.0 as u32, &GUID::zeroed(), S_OK, &s)?;
        s.SetStreamState(MF_STREAM_STATE_RUNNING)?;
        self.queue.QueueEventParamVar(MESourceStarted.0 as u32, &GUID::zeroed(), S_OK, &PROPVARIANT::from(MFGetSystemTime()))
    } }
    fn Stop(&self) -> Result<()> { unsafe {
        let s: IMFMediaStream2 = self.stream.to_interface();
        s.SetStreamState(MF_STREAM_STATE_STOPPED)?;
        self.queue.QueueEventParamVar(MESourceStopped.0 as u32, &GUID::zeroed(), S_OK, &PROPVARIANT::default())
    } }
    fn Pause(&self) -> Result<()> { Err(MF_E_INVALID_STATE_TRANSITION.into()) }
    fn Shutdown(&self) -> Result<()> { unsafe {
        *self.stream.source.lock().unwrap() = None;
        *self.stream.ask.lock().unwrap() = None;
        let _ = self.stream.queue.Shutdown();
        self.queue.Shutdown()
    } }
}
impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> { Ok(self.attrs.clone()) }
    fn GetStreamAttributes(&self, _: u32) -> Result<IMFAttributes> { Ok(self.sattrs.clone()) }
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> { Ok(()) }
}

fn source() -> Result<IMFMediaSourceEx> { unsafe {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, ((W as u64) << 32) | H as u64)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
    t.SetUINT32(&MF_MT_DEFAULT_STRIDE, W)?;
    let desc = MFCreateStreamDescriptor(0, &[Some(t.clone())])?;
    desc.GetMediaTypeHandler()?.SetCurrentMediaType(&t)?;
    mark(&desc.cast()?)?;
    let pres = MFCreatePresentationDescriptor(Some(&[Some(desc.clone())]))?;
    pres.SelectStream(0)?;
    let sattrs = attributes()?;
    mark(&sattrs)?;
    let stream = ComObject::new(Stream { queue: MFCreateEventQueue()?, desc, source: Mutex::new(None), state: Arc::new(Mutex::new(MF_STREAM_STATE_STOPPED)), ask: Mutex::new(None) });
    Ok(Source { queue: MFCreateEventQueue()?, pres, stream, attrs: attributes()?, sattrs, begun: Mutex::new(false) }.into())
} }

#[implement(IMFActivate)]
struct Activate(IMFAttributes, Mutex<Option<IMFMediaSourceEx>>);
impl IMFActivate_Impl for Activate_Impl {
    fn ActivateObject(&self, i: *const GUID, p: *mut *mut c_void) -> Result<()> {
        let s = source()?;
        *self.1.lock().unwrap() = Some(s.clone());
        unsafe { s.query(i, p).ok() }
    }
    fn ShutdownObject(&self) -> Result<()> { Ok(()) }
    fn DetachObject(&self) -> Result<()> { *self.1.lock().unwrap() = None; Ok(()) }
}
macro_rules! pass { ($($n:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => { $(fn $n(&self, $($a: $t),*) -> Result<$r> { unsafe { (Interface::vtable(&self.0).$n)(Interface::as_raw(&self.0), $($a),*).ok() } })* } }
macro_rules! get { ($($n:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => { $(fn $n(&self, $($a: $t),*) -> Result<$r> { unsafe { let mut o = std::mem::zeroed(); (Interface::vtable(&self.0).$n)(Interface::as_raw(&self.0), $($a,)* &mut o).map(|| o) } })* } }
impl IMFAttributes_Impl for Activate_Impl {
    pass! {
        GetItem(k: *const GUID, v: *mut PROPVARIANT) -> ();
        GetString(k: *const GUID, v: PWSTR, n: u32, l: *mut u32) -> ();
        GetAllocatedString(k: *const GUID, v: *mut PWSTR, l: *mut u32) -> ();
        GetBlob(k: *const GUID, b: *mut u8, n: u32, l: *mut u32) -> ();
        GetAllocatedBlob(k: *const GUID, b: *mut *mut u8, l: *mut u32) -> ();
        GetUnknown(k: *const GUID, i: *const GUID, p: *mut *mut c_void) -> ();
        SetItem(k: *const GUID, v: *const PROPVARIANT) -> ();
        DeleteItem(k: *const GUID) -> ();
        DeleteAllItems() -> ();
        SetUINT32(k: *const GUID, v: u32) -> ();
        SetUINT64(k: *const GUID, v: u64) -> ();
        SetDouble(k: *const GUID, v: f64) -> ();
        SetGUID(k: *const GUID, v: *const GUID) -> ();
        SetBlob(k: *const GUID, b: *const u8, n: u32) -> ();
        LockStore() -> ();
        UnlockStore() -> ();
        GetItemByIndex(i: u32, k: *mut GUID, v: *mut PROPVARIANT) -> ();
    }
    get! {
        GetItemType(k: *const GUID) -> MF_ATTRIBUTE_TYPE;
        CompareItem(k: *const GUID, v: *const PROPVARIANT) -> BOOL;
        GetUINT32(k: *const GUID) -> u32;
        GetUINT64(k: *const GUID) -> u64;
        GetDouble(k: *const GUID) -> f64;
        GetGUID(k: *const GUID) -> GUID;
        GetStringLength(k: *const GUID) -> u32;
        GetBlobSize(k: *const GUID) -> u32;
        GetCount() -> u32;
    }
    fn Compare(&self, o: Ref<IMFAttributes>, m: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> { unsafe { self.0.Compare(o.as_ref(), m) } }
    fn SetString(&self, k: *const GUID, v: &PCWSTR) -> Result<()> { unsafe { self.0.SetString(k, *v) } }
    fn SetUnknown(&self, k: *const GUID, v: Ref<IUnknown>) -> Result<()> { unsafe { self.0.SetUnknown(k, v.as_ref()) } }
    fn CopyAllItems(&self, d: Ref<IMFAttributes>) -> Result<()> { unsafe { self.0.CopyAllItems(d.as_ref()) } }
}

#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, _: Ref<IUnknown>, i: *const GUID, p: *mut *mut c_void) -> Result<()> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
        let a: IMFActivate = Activate(attributes()?, Mutex::new(None)).into();
        unsafe { a.query(i, p).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> { Ok(()) }
}

#[no_mangle]
extern "system" fn DllGetClassObject(c: *const GUID, i: *const GUID, p: *mut *mut c_void) -> HRESULT {
    if unsafe { *c } != ID { return CLASS_E_CLASSNOTAVAILABLE }
    let f: IClassFactory = Factory.into();
    unsafe { f.query(i, p) }
}
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT { S_FALSE }
