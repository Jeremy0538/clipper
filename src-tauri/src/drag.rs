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
pub fn drag_files(hwnd: isize, paths: &[std::path::PathBuf]) -> Result<bool, String> {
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
            // No own drop source: the shell's default one also draws the drag picture.
            SHDoDragDrop(Some(HWND(hwnd as _)), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
        })();
        free(&pidls);
        result.map(|effect| effect != DROPEFFECT_NONE).map_err(|e| e.to_string())
    }
}

/// Drag `paths` with the mouse, out of the window of the page `view` (GTK, on the main thread, with
/// the button still held). `done` hears whether something took them.
#[cfg(not(windows))]
pub fn drag_files(view: &gtk::Widget, paths: &[std::path::PathBuf], done: impl Fn(bool) + 'static) -> Result<(), String> {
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
    if window.drag_begin_with_coordinates(&targets, gdk::DragAction::COPY, 1, None, -1, -1).is_none() {
        for id in handlers.borrow_mut().drain(..) {
            window.disconnect(id);
        }
        restore();
        return Err("the drag did not start".into());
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
