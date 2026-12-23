//! Linux: the pop-up card in the corner, above games too. A normal window can't do that on
//! Wayland; gtk-layer-shell can. The library is opened at run time: without it (or without a
//! compositor that supports it) pop-ups are the desktop's own notifications.

use crate::clog;
use gtk::{cairo, gdk, glib::translate::ToGlibPtr, prelude::*};
use std::{cell::RefCell, ffi::{c_char, c_int, c_void, CStr}, sync::atomic::{AtomicBool, Ordering}};
use tauri::AppHandle;

const TOP: c_int = 2;
const RIGHT: c_int = 1;
const OVERLAY: c_int = 3;

type Win = *mut c_void;
struct Lib {
    set_monitor: unsafe extern "C" fn(Win, *mut gdk::ffi::GdkMonitor),
}

thread_local! {
    static CARD: RefCell<Option<(gtk::Window, Lib)>> = const { RefCell::new(None) };
}
static READY: AtomicBool = AtomicBool::new(false);

/// Whether the card can be shown.
pub fn ready() -> bool {
    READY.load(Ordering::SeqCst)
}

unsafe fn sym<T: Copy>(lib: *mut c_void, name: &CStr) -> Option<T> {
    let p = libc::dlsym(lib, name.as_ptr() as *const c_char);
    // SAFETY: T is the C function pointer type of `name`, as gtk-layer-shell.h declares it.
    (!p.is_null()).then(|| std::mem::transmute_copy::<*mut c_void, T>(&p))
}

/// Move the pop-up's page into a layer window. On the main thread, before it is ever shown.
pub fn adopt(w: &tauri::WebviewWindow, margin: i32) {
    match card(w, margin) {
        Ok(c) => {
            CARD.with(|k| *k.borrow_mut() = Some(c));
            READY.store(true, Ordering::SeqCst);
        }
        Err(e) => clog!("pop-ups: the desktop's own notifications ({e})"),
    }
}

fn card(w: &tauri::WebviewWindow, margin: i32) -> Result<(gtk::Window, Lib), String> {
    let missing = || "gtk-layer-shell is too old".to_string();
    // SAFETY: plain C calls on the main thread; the library stays loaded.
    unsafe {
        let lib = libc::dlopen(c"libgtk-layer-shell.so.0".as_ptr(), libc::RTLD_NOW);
        if lib.is_null() {
            return Err("gtk-layer-shell is not installed".into());
        }
        let supported: unsafe extern "C" fn() -> c_int = sym(lib, c"gtk_layer_is_supported").ok_or_else(missing)?;
        let init: unsafe extern "C" fn(Win) = sym(lib, c"gtk_layer_init_for_window").ok_or_else(missing)?;
        let set_name: unsafe extern "C" fn(Win, *const c_char) = sym(lib, c"gtk_layer_set_namespace").ok_or_else(missing)?;
        let set_layer: unsafe extern "C" fn(Win, c_int) = sym(lib, c"gtk_layer_set_layer").ok_or_else(missing)?;
        let set_anchor: unsafe extern "C" fn(Win, c_int, c_int) = sym(lib, c"gtk_layer_set_anchor").ok_or_else(missing)?;
        let set_margin: unsafe extern "C" fn(Win, c_int, c_int) = sym(lib, c"gtk_layer_set_margin").ok_or_else(missing)?;
        let set_monitor = sym(lib, c"gtk_layer_set_monitor").ok_or_else(missing)?;
        if supported() == 0 {
            return Err("this desktop has no layer shell".into());
        }
        let old = w.gtk_window().map_err(|e| e.to_string())?;
        let page = w.default_vbox().map_err(|e| e.to_string())?;
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_app_paintable(true); // see-through around the card
        if let Some(v) = gdk::Screen::default().and_then(|s| s.rgba_visual()) {
            win.set_visual(Some(&v));
        }
        win.set_accept_focus(false);
        let p: Win = ToGlibPtr::<*mut gtk::ffi::GtkWindow>::to_glib_none(&win).0.cast();
        init(p);
        set_name(p, c"clipper".as_ptr());
        set_layer(p, OVERLAY);
        for edge in [TOP, RIGHT] {
            set_anchor(p, edge, 1);
            set_margin(p, edge, margin);
        }
        old.remove(&page);
        win.add(&page);
        page.show_all();
        Ok((win, Lib { set_monitor }))
    }
}

/// Show the card (`w` × `h` with `pad` see-through room around it) on the screen in use.
/// Only a card with buttons takes clicks.
pub fn show(app: &AppHandle, w: i32, h: i32, pad: i32, clickable: bool) {
    let at = crate::hypr::screens().into_iter().find(|s| s.focused).map(|s| (s.x, s.y));
    let _ = app.run_on_main_thread(move || CARD.with(|k| {
        let k = k.borrow();
        let Some((win, lib)) = k.as_ref() else { return };
        let monitor = at.and_then(|(x, y)| gdk::Display::default()?.monitor_at_point(x + 1, y + 1));
        // SAFETY: a live window and monitor (or none: the compositor picks), on the main thread.
        unsafe {
            (lib.set_monitor)(ToGlibPtr::<*mut gtk::ffi::GtkWindow>::to_glib_none(win).0.cast(), monitor.to_glib_none().0);
        }
        win.set_size_request(w, h);
        win.resize(w, h);
        win.show();
        let region = if clickable {
            cairo::Region::create_rectangle(&cairo::RectangleInt::new(pad, pad, w - 2 * pad, h - 2 * pad))
        } else {
            cairo::Region::create()
        };
        win.input_shape_combine_region(Some(&region));
    }));
}

/// Whether the mouse is on the card. Asked of GDK: the page never hears the mouse leave.
pub async fn hovered(app: &AppHandle) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = app.run_on_main_thread(move || {
        let on = CARD.with(|k| {
            let k = k.borrow();
            let card = k.as_ref()?.0.window()?;
            let under = gdk::Display::default()?.default_seat()?.pointer()?.window_at_position().0?;
            Some(under.toplevel() == card)
        });
        let _ = tx.send(on.unwrap_or(false));
    });
    rx.await.unwrap_or(false)
}

pub fn hide(app: &AppHandle) {
    let _ = app.run_on_main_thread(|| CARD.with(|k| if let Some((win, _)) = k.borrow().as_ref() { win.hide() }));
}
