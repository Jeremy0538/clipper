//! Dragging clips out of Clipper into another program (Discord, Explorer) (0.9.0).
//!
//! The page only notices that a drag starts (the mouse moved 5 px with the button
//! held on a card) and calls `start_clip_drag`; Windows does the drag itself with
//! the shell's own data object (CF_HDROP + the drag picture Explorer shows), so any
//! program that accepts files from Explorer accepts them from Clipper too.

/// Drag `paths` with the mouse, from window `hwnd`. Must run on the window's
/// (main, OLE) thread while the mouse button is still held. Returns true when the
/// files were dropped somewhere that took them (copy or link), false when cancelled.
#[cfg(windows)]
pub fn drag_files(hwnd: isize, paths: &[std::path::PathBuf], pic: Option<&crate::drag_pic::Pic>) -> Result<bool, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{OleInitialize, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName, BHID_DataObject};
    unsafe {
        // Already done by the window's event loop; a second call only adds a count.
        let _ = OleInitialize(None);
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(paths.len());
        let free = |list: &[*mut ITEMIDLIST]| for p in list { ILFree(Some(*p as *const _)) };
        for p in paths {
            let wide: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
            let mut pidl = std::ptr::null_mut();
            if let Err(e) = SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut pidl, 0, None) {
                free(&pidls);
                return Err(format!("{}: {e}", p.display()));
            }
            pidls.push(pidl);
        }
        let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        let result = (|| {
            let items = SHCreateShellItemArrayFromIDLists(&list)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            if let Some(e) = pic.and_then(|p| set_picture(&data, p).err()) {
                crate::clog!("ERROR drag picture: {e}"); // Explorer's own picture then
            }
            // No own drop source: the shell's default one also draws the drag picture.
            SHDoDragDrop(Some(HWND(hwnd as _)), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
        })();
        free(&pidls);
        result.map(|effect| effect != DROPEFFECT_NONE).map_err(|e| e.to_string())
    }
}

/// Where the mouse is over window `hwnd` (not covered by another one there), as parts of its
/// width and height. The page itself accepts files, so a drop there also counts as "dropped".
#[cfg(windows)]
pub fn cursor_in(hwnd: isize) -> Option<(f64, f64)> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClientRect, GetCursorPos, WindowFromPoint, GA_ROOT};
    let hwnd = HWND(hwnd as _);
    unsafe {
        let (mut p, mut r) = (POINT::default(), RECT::default());
        GetCursorPos(&mut p).ok()?;
        if GetAncestor(WindowFromPoint(p), GA_ROOT) != hwnd { return None }
        GetClientRect(hwnd, &mut r).ok()?;
        if !ScreenToClient(hwnd, &mut p).as_bool() || r.right <= 0 || r.bottom <= 0 { return None }
        let at = (p.x as f64 / r.right as f64, p.y as f64 / r.bottom as f64);
        ((0.0..1.0).contains(&at.0) && (0.0..1.0).contains(&at.1)).then_some(at)
    }
}

/// Our own picture instead of the one Explorer shows for these files.
#[cfg(windows)]
unsafe fn set_picture(data: &windows::Win32::System::Com::IDataObject, pic: &crate::drag_pic::Pic) -> windows::core::Result<()> {
    use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
    use windows::Win32::Graphics::Gdi::{CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHDRAGIMAGE};
    let helper: IDragSourceHelper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: pic.w,
            biHeight: -pic.h, // top row first
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
    std::ptr::copy_nonoverlapping(pic.px.as_ptr(), bits as *mut u8, pic.px.len());
    let image = SHDRAGIMAGE {
        sizeDragImage: SIZE { cx: pic.w, cy: pic.h },
        ptOffset: POINT { x: pic.hot.0, y: pic.hot.1 },
        hbmpDragImage: bitmap,
        crColorKey: COLORREF(0xFFFF_FFFF), // none: the bitmap has alpha
    };
    // On success the helper owns the bitmap.
    helper.InitializeFromBitmap(&image, data).inspect_err(|_| { let _ = DeleteObject(bitmap.into()); })
}

/// Drag `paths` with the mouse, out of the window of the page `view` (GTK, on the main thread, with
/// the button still held). `done` hears whether something took them.
#[cfg(not(windows))]
pub fn drag_files(view: &gtk::Widget, paths: &[std::path::PathBuf], pic: Option<crate::drag_pic::Pic>, done: impl Fn(bool) + 'static) -> Result<(), String> {
    use gtk::{gdk, glib, prelude::*};
    use std::{cell::{Cell, RefCell}, rc::Rc};
    let uris: Vec<String> = paths.iter()
        .map(|p| glib::filename_to_uri(p, None).map(|u| u.to_string()).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let window = view.toplevel().ok_or("no window")?;
    // The page would take the files itself when they are let go over Clipper.
    let takes = view.drag_dest_get_target_list();
    view.drag_dest_unset();
    let view = view.clone();
    let restore = move || {
        view.drag_dest_set(gtk::DestDefaults::empty(), &[], gdk::DragAction::COPY | gdk::DragAction::MOVE | gdk::DragAction::LINK);
        view.drag_dest_set_target_list(takes.as_ref());
        // After the drag has let go of the mouse.
        let view = view.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || release_button(&view));
    };
    let targets = gtk::TargetList::new(&[gtk::TargetEntry::new("text/uri-list", gtk::TargetFlags::empty(), 0)]);
    let failed = Rc::new(Cell::new(false));
    let handlers: Rc<RefCell<Vec<glib::SignalHandlerId>>> = Default::default();
    let mut ids = vec![window.connect_drag_data_get(move |_, _, data, _, _| {
        let uris: Vec<&str> = uris.iter().map(String::as_str).collect();
        data.set_uris(&uris);
    })];
    ids.push(window.connect_drag_failed({
        let failed = failed.clone();
        move |_, _, _| { failed.set(true); glib::Propagation::Proceed }
    }));
    ids.push(window.connect_drag_end({
        let (handlers, restore) = (handlers.clone(), restore.clone());
        move |w, _| {
            restore();
            for id in handlers.borrow_mut().drain(..) {
                w.disconnect(id);
            }
            done(!failed.get());
        }
    }));
    *handlers.borrow_mut() = ids;
    let Some(drag) = window.drag_begin_with_coordinates(&targets, gdk::DragAction::COPY, 1, None, -1, -1) else {
        for id in handlers.borrow_mut().drain(..) {
            window.disconnect(id);
        }
        restore();
        return Err("the drag did not start".into());
    };
    if let Some(p) = pic {
        use gtk::cairo::{Format, ImageSurface};
        let scale = window.scale_factor() as f64;
        match ImageSurface::create_for_data(p.px, Format::ARgb32, p.w, p.h, p.w * 4) {
            Ok(s) => {
                s.set_device_scale(scale, scale);
                s.set_device_offset(-p.hot.0 as f64, -p.hot.1 as f64);
                drag.drag_set_icon_surface(&s);
            }
            Err(e) => crate::clog!("ERROR drag picture: {e}"),
        }
    }
    Ok(())
}

/// The button came up during the drag, where the page didn't see it: tell it, or it thinks
/// the button is still down and the next press does nothing.
#[cfg(not(windows))]
fn release_button(view: &gtk::Widget) {
    use gtk::{gdk, glib::translate::*, prelude::*};
    let Some(win) = view.window() else { return };
    let Some(mouse) = win.display().default_seat().and_then(|s| s.pointer()) else { return };
    // SAFETY: a fresh event, filled as its type wants; the event owns the window reference.
    unsafe {
        let e = gdk::ffi::gdk_event_new(gdk::ffi::GDK_BUTTON_RELEASE);
        let b = &mut (*e).button;
        b.window = win.to_glib_full();
        b.button = 1;
        b.state = gdk::ffi::GDK_BUTTON1_MASK;
        (b.x, b.y) = (-1.0, -1.0);
        gdk::ffi::gdk_event_set_device(e, mouse.to_glib_none().0);
        gtk::ffi::gtk_widget_event(view.to_glib_none().0, e);
        gdk::ffi::gdk_event_free(e);
    }
}
