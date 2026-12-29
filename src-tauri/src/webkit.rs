//! Linux: settings of the page's engine (WebKitGTK) that Tauri doesn't offer.

use crate::clog;
use std::{
    ffi::{c_char, c_int, c_long, c_void, CStr},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use gtk::{gdk, glib::translate::ToGlibPtr, prelude::*};
use webkit2gtk::{PermissionRequestExt, WebViewExt};

extern "C" {
    fn webkit_settings_get_all_features() -> *mut c_void;
    fn webkit_feature_list_get_length(list: *mut c_void) -> usize;
    fn webkit_feature_list_get(list: *mut c_void, i: usize) -> *mut c_void;
    fn webkit_feature_get_identifier(feature: *mut c_void) -> *const c_char;
    fn webkit_settings_set_feature_enabled(settings: *mut c_void, feature: *mut c_void, on: c_int);
    fn webkit_feature_list_unref(list: *mut c_void);
}

/// WebKit draws pages at about 60 fps whatever the screen does, which looks jerky on a
/// 120+ Hz screen (WebView2 on Windows follows the screen): let it follow the screen.
pub fn follow_screen_rate(w: &tauri::WebviewWindow) {
    #[cfg(debug_assertions)]
    if std::env::var_os("CLIPPER_DEV_FULLSCREEN").is_some() {
        let _ = w.set_fullscreen(true); // measuring at the screen's size in a nested compositor
    }
    let done = w.with_webview(|v| {
        let view = v.inner();
        if view.frame_clock().is_some() {
            follow_in_gtk(view.upcast_ref());
        }
        view.connect_realize(|w| follow_in_gtk(w.upcast_ref()));
        let Some(settings) = WebViewExt::settings(&view) else { return };
        let ptr: *mut webkit2gtk::ffi::WebKitSettings = settings.to_glib_none().0;
        // SAFETY: called on the main thread; the list stays alive until the unref below.
        unsafe {
            let list = webkit_settings_get_all_features();
            if list.is_null() {
                return;
            }
            let mut found = false;
            for i in 0..webkit_feature_list_get_length(list) {
                let f = webkit_feature_list_get(list, i);
                let id = webkit_feature_get_identifier(f);
                if !id.is_null() && CStr::from_ptr(id).to_bytes() == b"PreferPageRenderingUpdatesNear60FPS" {
                    webkit_settings_set_feature_enabled(ptr.cast(), f, 0);
                    found = true;
                }
            }
            webkit_feature_list_unref(list);
            if !found {
                clog!("page: this WebKit has no switch for its 60 fps limit");
            }
        }
    });
    if let Err(e) = done {
        clog!("ERROR page frame rate: {e}");
    }
}

/// The big editor records the camera; WebKit refuses it unless the app says yes. The page only
/// asks after a click on "Turn on the camera". (Windows: `allow_camera` in lib.rs.)
pub fn allow_camera(w: &tauri::WebviewWindow) {
    let done = w.with_webview(|v| {
        let view = v.inner();
        #[cfg(debug_assertions)]
        if std::env::var_os("CLIPPER_DEV_MOCK_CAMERA").is_some() {
            use webkit2gtk::SettingsExt;
            if let Some(s) = WebViewExt::settings(&view) { s.set_enable_mock_capture_devices(true) }
        }
        view.connect_permission_request(|_, r| {
            let camera = r.is::<webkit2gtk::UserMediaPermissionRequest>() || r.is::<webkit2gtk::DeviceInfoPermissionRequest>();
            if camera { r.allow() }
            camera
        });
    });
    if let Err(e) = done { clog!("ERROR camera permission: {e}") }
}

// ---------- GTK's own 60 fps ----------
// A window drawn with OpenGL gets no "frame shown" from the compositor in GTK 3, and GTK
// then waits 1/60 s between two frames on every screen (gdkframeclockidle.c). It takes the
// time from the last frame's refresh interval when that is known: fill it in.

fn follow_in_gtk(view: &gtk::Widget) {
    let Some(clock) = view.frame_clock() else { return };
    let view = view.downgrade();
    clock.connect_after_paint(move |clock| {
        let Some(win) = view.upgrade().and_then(|v| v.window()) else { return };
        let Some(rate) = win.display().monitor_at_window(&win).map(|m| m.refresh_rate()).filter(|r| *r > 0) else { return };
        // SAFETY: the clock's timings of the frame just painted, on the main thread.
        unsafe { set_refresh_interval(gdk::ffi::gdk_frame_clock_get_current_timings(clock.to_glib_none().0), 1_000_000_000 / rate as i64) }
    });
}

/// GTK has a getter for a frame's refresh interval but no setter. The field is the 8th of
/// GdkFrameTimings (GTK 3.24, the last 3.x); written only when it is empty and kept only
/// when the getter agrees.
unsafe fn set_refresh_interval(t: *mut gdk::ffi::GdkFrameTimings, us: i64) {
    use gdk::ffi::{gdk_frame_timings_get_frame_counter as counter, gdk_frame_timings_get_refresh_interval as interval};
    if t.is_null() || interval(t) != 0 {
        return;
    }
    let fields = t.cast::<i64>();
    if *fields.add(1) != counter(t) || *fields.add(7) != 0 {
        return;
    }
    *fields.add(7) = us;
    if interval(t) != us {
        *fields.add(7) = 0;
        crate::log::once("gtk fps", "page: this GTK keeps its 60 fps limit");
    }
}

// ---------- the screen's refresh signal ----------
// WebKit paces the page with drmWaitVBlank. NVIDIA's driver doesn't have it ("Operation
// not supported"), and WebKit then runs at 60 fps on every screen. The program's own
// symbol comes before libdrm's (exported in build.rs), so WebKit calls this one: the
// real call, and where that isn't supported a clock at the screen's own rate.

#[repr(C)]
pub struct VBlank {
    kind: u32,
    sequence: u32,
    /// Request: the signal. Reply: seconds and microseconds.
    a: c_long,
    b: c_long,
}

#[repr(C)]
struct ModeRes {
    count_fbs: c_int,
    fbs: *mut u32,
    count_crtcs: c_int,
    crtcs: *mut u32,
}

#[repr(C)]
struct ModeCrtc {
    crtc_id: u32,
    buffer_id: u32,
    pos: [u32; 4],
    mode_valid: c_int,
    mode: ModeInfo,
}

#[repr(C)]
struct ModeInfo {
    clock: u32,
    h: [u16; 5], // hdisplay, hsync_start, hsync_end, htotal, hskew
    v: [u16; 5], // vdisplay, vsync_start, vsync_end, vtotal, vscan
}

#[link(name = "drm")]
extern "C" {
    fn drmModeGetResources(fd: c_int) -> *mut ModeRes;
    fn drmModeFreeResources(r: *mut ModeRes);
    fn drmModeGetCrtc(fd: c_int, id: u32) -> *mut ModeCrtc;
    fn drmModeFreeCrtc(c: *mut ModeCrtc);
}

/// Keeps the function below in the program: only libraries call it.
#[used]
static KEEP: unsafe extern "C" fn(c_int, *mut VBlank) -> c_int = drmWaitVBlank;

const RELATIVE: u32 = 1;
const SECONDARY: u32 = 0x2000_0000;

/// The screen (its place in the card's list) a request is about.
fn pipe(kind: u32) -> usize {
    if kind & SECONDARY != 0 { 1 } else { ((kind & 0x3e) >> 1) as usize }
}

/// Time between two frames for a mode; 60 fps when it makes no sense.
fn frame_time(clock_khz: u32, htotal: u16, vtotal: u16) -> Duration {
    let hz = clock_khz as f64 * 1000.0 / (htotal as f64 * vtotal as f64);
    Duration::from_secs_f64(1.0 / if (20.0..=1000.0).contains(&hz) { hz } else { 60.0 })
}

/// Reads the screen's current mode from the card.
fn screen_frame_time(fd: c_int, pipe: usize) -> Duration {
    // SAFETY: libdrm gives null or a filled struct, freed right after.
    unsafe {
        let mut t = frame_time(0, 1, 1);
        let res = drmModeGetResources(fd);
        if res.is_null() {
            return t;
        }
        if pipe < (*res).count_crtcs as usize {
            let c = drmModeGetCrtc(fd, *(*res).crtcs.add(pipe));
            if !c.is_null() {
                if (*c).mode_valid != 0 {
                    t = frame_time((*c).mode.clock, (*c).mode.h[3], (*c).mode.v[3]);
                }
                drmModeFreeCrtc(c);
            }
        }
        drmModeFreeResources(res);
        t
    }
}

struct Clock {
    fd: c_int,
    pipe: usize,
    frame: Duration,
    read: Instant,
    next: Instant,
    count: u32,
}

/// Replaces libdrm's function of the same name for the whole program.
///
/// # Safety
/// `v` is a drmVBlank as libdrm wants it.
#[no_mangle]
pub unsafe extern "C" fn drmWaitVBlank(fd: c_int, v: *mut VBlank) -> c_int {
    type Real = unsafe extern "C" fn(c_int, *mut VBlank) -> c_int;
    static REAL: OnceLock<Option<Real>> = OnceLock::new();
    static CLOCKS: Mutex<Vec<Clock>> = Mutex::new(Vec::new());
    let real = *REAL.get_or_init(|| {
        let f = libc::dlsym(libc::RTLD_NEXT, c"drmWaitVBlank".as_ptr());
        (!f.is_null()).then(|| std::mem::transmute::<*mut c_void, Real>(f))
    });
    let (kind, sequence) = ((*v).kind, (*v).sequence);
    if let Some(real) = real {
        let r = real(fd, v);
        if r == 0 || !matches!(*libc::__errno_location(), libc::EOPNOTSUPP | libc::ENOTTY | libc::ENOSYS) {
            return r;
        }
    }
    let pipe = pipe(kind);
    let now = Instant::now();
    let (until, count) = {
        let mut clocks = CLOCKS.lock().unwrap_or_else(|e| e.into_inner());
        let i = clocks.iter().position(|c| c.fd == fd && c.pipe == pipe).unwrap_or_else(|| {
            let frame = screen_frame_time(fd, pipe);
            crate::clog!("page: the driver has no refresh signal, using a clock of {:.0} fps", 1.0 / frame.as_secs_f64());
            clocks.push(Clock { fd, pipe, frame, read: now, next: now, count: 0 });
            clocks.len() - 1
        });
        let c = &mut clocks[i];
        if c.read.elapsed() > Duration::from_secs(5) {
            c.frame = screen_frame_time(fd, pipe); // another mode was chosen
            c.read = now;
        }
        if kind & RELATIVE != 0 && sequence > 0 {
            c.next += c.frame * sequence;
            if c.next < now {
                c.next = now + c.frame; // was idle: start over instead of catching up
            }
            c.count = c.count.wrapping_add(sequence);
            (c.next, c.count)
        } else {
            (now, c.count)
        }
    };
    std::thread::sleep(until.saturating_duration_since(now));
    let mut t: libc::timespec = std::mem::zeroed();
    libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
    *v = VBlank { kind, sequence: count, a: t.tv_sec as c_long, b: (t.tv_nsec / 1000) as c_long };
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_clock() {
        assert!((1.0 / frame_time(319_750, 1, 1).as_secs_f64() - 60.0).abs() < 0.01); // nonsense
        assert!((1.0 / frame_time(148_500, 2200, 1125).as_secs_f64() - 60.0).abs() < 0.01);
        assert!((1.0 / frame_time(594_000, 2200, 1636).as_secs_f64() - 165.0).abs() < 0.1);
        assert_eq!((pipe(1), pipe(1 | SECONDARY), pipe(1 | (3 << 1))), (0, 1, 3));
        // A card that doesn't exist: the real function's own error comes back.
        let mut v = VBlank { kind: RELATIVE, sequence: 0, a: 0, b: 0 };
        assert_ne!(unsafe { drmWaitVBlank(-1, &mut v) }, 0);
    }
}

// ---------- the desktop's text size ----------
// WebKitGTK enlarges the whole page by the desktop's text size (GTK's font DPI / 96). A text
// size a few percent off 100 % (1.023, which some themes set) puts every 1 px line between two
// rows of pixels: uneven borders, jagged corners. Such a small one is undone with the zoom; a
// bigger one is someone's choice and stays.

static UNDO_TEXT_SCALE: std::sync::Mutex<f64> = std::sync::Mutex::new(1.0);

/// What to multiply the page's zoom by.
pub fn undo_text_scale() -> f64 {
    *UNDO_TEXT_SCALE.lock().unwrap()
}

fn undo_for(xft_dpi: i32) -> f64 {
    let scale = xft_dpi as f64 / 1024.0 / 96.0; // -1 = not set
    if (scale - 1.0).abs() < 0.06 { 1.0 / scale } else { 1.0 }
}

/// Reads the text size and keeps following it; `changed` runs after every change. Main thread.
pub fn follow_text_scale(changed: impl Fn() + 'static) {
    let Some(settings) = gtk::Settings::default() else { return };
    *UNDO_TEXT_SCALE.lock().unwrap() = undo_for(settings.gtk_xft_dpi());
    settings.connect_gtk_xft_dpi_notify(move |s| {
        *UNDO_TEXT_SCALE.lock().unwrap() = undo_for(s.gtk_xft_dpi());
        changed();
    });
}

#[cfg(test)]
mod text_scale_tests {
    #[test]
    fn only_small_text_scales_are_undone() {
        use super::undo_for;
        let dpi = |s: f64| (s * 96.0 * 1024.0).round() as i32;
        assert_eq!(undo_for(dpi(1.0)), 1.0);
        assert!((undo_for(dpi(1.023)) * 1.023 - 1.0).abs() < 1e-4);
        assert_eq!(undo_for(dpi(1.25)), 1.0);
        assert_eq!(undo_for(-1), 1.0);
    }
}
