//! Linux: settings of the page's engine (WebKitGTK) that Tauri doesn't offer.

use crate::clog;
use std::ffi::{c_char, c_int, c_void, CStr};
use webkit2gtk::{glib::translate::ToGlibPtr, WebViewExt};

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
        let Some(settings) = v.inner().settings() else { return };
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
