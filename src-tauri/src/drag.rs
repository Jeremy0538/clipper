//! Dragging clips out of Clipper into another program (Discord, Explorer) (0.9.0).
//!
//! The page only notices that a drag starts (the mouse moved 5 px with the button
//! held on a card) and calls `start_clip_drag`; Windows does the drag itself with
//! the shell's own data object (CF_HDROP + the drag picture Explorer shows), so any
//! program that accepts files from Explorer accepts them from Clipper too.

/// The page saw the button come up while the drag was still getting ready.
pub static LET_GO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the mouse button is up again. Starting a drag then would leave the card hanging on the mouse:
/// the system waits for a button that already came up.
pub fn let_go() -> bool {
    #[cfg(windows)]
    if button_up() { return true }
    LET_GO.load(std::sync::atomic::Ordering::Relaxed)
}

/// The main button as the mouse has it now, not as a window last heard it.
#[cfg(windows)]
fn button_up() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(key.0 as i32) >= 0
    }
}

/// Windows only looks at the button when window `hwnd`'s thread gets a mouse message, and those go to another
/// program when the mouse left Clipper before the drag began. So once the button is up, this sends one until the drag has ended.
#[cfg(windows)]
fn watch_button(hwnd: isize) -> Ended {
    use std::sync::atomic::Ordering::Relaxed;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEMOVE};
    let end = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let over = end.clone();
    std::thread::spawn(move || {
        while !over.load(Relaxed) {
            if button_up() { let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_MOUSEMOVE, WPARAM(0), LPARAM(0)) }; }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    });
    Ended(end)
}

/// Ends its thread when it goes.
#[cfg(windows)]
struct Ended(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(windows)]
impl Drop for Ended {
    fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); }
}

/// Drag `paths` with the mouse, from window `hwnd`. Must run on the window's
/// (main, OLE) thread while the mouse button is still held. Returns true when the
/// files were dropped somewhere that took them (copy or link), false when cancelled.
#[cfg(windows)]
pub fn drag_files(hwnd: isize, paths: &[std::path::PathBuf], pic: Option<&crate::drag_pic::Pic>, ghost: Option<Ghost>) -> Result<bool, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{DRAGDROP_S_DROP, HWND};
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{DoDragDrop, IDropSource, OleInitialize, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE};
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
            // With our own card there (`ghost`) the shell draws nothing. Otherwise it shows this picture, in its own way.
            if ghost.is_none() {
                if let Some(e) = pic.and_then(|p| set_picture(&data, p).err()) {
                    crate::clog!("ERROR drag picture: {e}"); // Explorer's own picture then
                }
            }
            show_picture_over(HWND(hwnd as _));
            if let_go() { return Ok(DROPEFFECT_NONE) }
            DRAGGING.store(true, std::sync::atomic::Ordering::Relaxed);
            let _watch = watch_button(hwnd);
            let r = if ghost.is_some() {
                // The shell's own drop source would hang a faint "+" below the mouse, that trails behind it.
                let mut effect = DROPEFFECT_NONE;
                let r = DoDragDrop(&data, &IDropSource::from(Source), DROPEFFECT_COPY | DROPEFFECT_LINK, &mut effect);
                if r == DRAGDROP_S_DROP { Ok(effect) } else { r.ok().map(|_| DROPEFFECT_NONE) }
            } else {
                // The shell's drop source also draws the drag picture.
                SHDoDragDrop(Some(HWND(hwnd as _)), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
            };
            DRAGGING.store(false, std::sync::atomic::Ordering::Relaxed);
            r
        })();
        free(&pidls);
        result.map(|effect| effect != DROPEFFECT_NONE).map_err(|e| e.to_string())
    }
}

/// Our side of the drag: a plain mouse pointer where the files can go, the "not allowed" one elsewhere.
#[cfg(windows)]
#[windows::core::implement(windows::Win32::System::Ole::IDropSource)]
struct Source;

#[cfg(windows)]
#[allow(non_snake_case)]
impl windows::Win32::System::Ole::IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: windows::core::BOOL, keys: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS) -> windows::core::HRESULT {
        use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, S_OK};
        use windows::Win32::System::SystemServices::MK_LBUTTON;
        if escape.as_bool() { DRAGDROP_S_CANCEL } else if keys.0 & MK_LBUTTON.0 == 0 || button_up() { DRAGDROP_S_DROP } else { S_OK }
    }
    fn GiveFeedback(&self, effect: windows::Win32::System::Ole::DROPEFFECT) -> windows::core::HRESULT {
        use windows::Win32::System::Ole::DROPEFFECT_NONE;
        use windows::Win32::UI::WindowsAndMessaging::{LoadCursorW, SetCursor, IDC_ARROW, IDC_NO};
        unsafe { SetCursor(LoadCursorW(None, if effect == DROPEFFECT_NONE { IDC_NO } else { IDC_ARROW }).ok()); }
        windows::Win32::Foundation::S_OK
    }
}

/// The dragged card, in a window of our own that follows the mouse. The shell can draw a picture too, but it fades
/// a big one out towards its edges and makes it see-through, and there is no way to turn that off (owner, 2026-12-25).
/// Mouse and drop go straight through the window. Dropping the value takes it away a moment later: the page's
/// cards are there by then when the drag ended over Clipper.
#[cfg(windows)]
pub struct Ghost(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(windows)]
impl Drop for Ghost {
    fn drop(&mut self) { self.0.store(true, std::sync::atomic::Ordering::Relaxed); }
}

#[cfg(windows)]
impl Ghost {
    /// Returns when the card is on the screen; None when Windows doesn't make the window.
    pub fn show(pic: &crate::drag_pic::Pic) -> Option<Self> {
        use std::sync::atomic::Ordering::Relaxed;
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Dwm::DwmFlush;
        use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, DispatchMessageW, GetCursorPos, PeekMessageW, SetWindowPos,
            MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
        let end = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let (pic, over) = (crate::drag_pic::Pic { w: pic.w, h: pic.h, px: pic.px.clone(), hot: pic.hot }, end.clone());
        // Its own thread: the drag keeps the window's thread, and this follows the mouse with every frame.
        std::thread::spawn(move || unsafe {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let w = match ghost_window(&pic, at) {
                Ok(w) => w,
                Err(e) => { crate::clog!("ERROR drag card: {e}"); let _ = tx.send(false); return }
            };
            let _ = DwmFlush();
            let _ = tx.send(true);
            let (mut left, mut up) = (None, None);
            loop {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
                if over.load(Relaxed) {
                    let t = *left.get_or_insert_with(std::time::Instant::now);
                    if t.elapsed().as_millis() >= 70 { break }
                } else if up.is_some() || button_up() {
                    // Let go: it stays there. The program that gets the files may need a while, the card doesn't wait for it.
                    if up.get_or_insert_with(std::time::Instant::now).elapsed().as_millis() >= 250 { break }
                } else {
                    let mut now = at;
                    if GetCursorPos(&mut now).is_ok() && now != at {
                        at = now;
                        let _ = SetWindowPos(w, None, at.x - pic.hot.0, at.y - pic.hot.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                // Until the next frame of the screen.
                let t = std::time::Instant::now();
                if DwmFlush().is_err() || t.elapsed().as_micros() < 500 { std::thread::sleep(std::time::Duration::from_millis(4)); }
            }
            let _ = DestroyWindow(w);
        });
        // A guard first: it also ends the thread when the answer comes too late.
        let ghost = Ghost(end);
        rx.recv_timeout(std::time::Duration::from_millis(400)).unwrap_or(false).then_some(ghost)
    }
}

/// The window of `Ghost`, shown with the mouse `at` the picture's hot spot.
#[cfg(windows)]
unsafe fn ghost_window(pic: &crate::drag_pic::Pic, at: windows::Win32::Foundation::POINT) -> windows::core::Result<windows::Win32::Foundation::HWND> {
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
    use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, ShowWindow, UpdateLayeredWindow, SW_SHOWNOACTIVATE, ULW_ALPHA,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP};
    let spot = POINT { x: at.x - pic.hot.0, y: at.y - pic.hot.1 };
    let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("Static"), w!("Clipper drag"), WS_POPUP, spot.x, spot.y, pic.w, pic.h, None, None, None, None)?;
    let r = bitmap(pic).and_then(|bmp| {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let r = UpdateLayeredWindow(hwnd, None, Some(&spot), Some(&SIZE { cx: pic.w, cy: pic.h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bmp.into());
        r
    });
    if let Err(e) = r {
        let _ = DestroyWindow(hwnd);
        return Err(e);
    }
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    Ok(hwnd)
}

/// Windows draws the drag picture only over windows that ask for it, and Tauri's drop target doesn't: over
/// Clipper the picture was gone. The page takes no dropped files, so ours replaces it on every window of the page.
#[cfg(windows)]
unsafe fn show_picture_over(hwnd: windows::Win32::Foundation::HWND) {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Ole::{IDropTarget, RegisterDragDrop, RevokeDragDrop};
    use windows::Win32::UI::Shell::CLSID_DragDropHelper;
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
    unsafe extern "system" fn add(w: HWND, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<HWND>)).push(w);
        true.into()
    }
    let mut all = vec![hwnd];
    let _ = EnumChildWindows(Some(hwnd), Some(add), LPARAM(&mut all as *mut _ as isize));
    for w in all {
        let Ok(helper) = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) else { return };
        if RevokeDragDrop(w).is_ok() {
            let target: IDropTarget = Over { hwnd: w, helper, ours: Default::default() }.into();
            if let Err(e) = RegisterDragDrop(w, &target) {
                crate::clog!("ERROR drag picture over Clipper: {e}");
            }
        }
    }
}

/// Takes nothing itself; it only lets Windows draw the picture. `ours`: the drag came from Clipper (a normal
/// mouse pointer), otherwise the "not allowed" one.
#[cfg(windows)]
#[windows::core::implement(windows::Win32::System::Ole::IDropTarget)]
struct Over {
    hwnd: windows::Win32::Foundation::HWND,
    helper: windows::Win32::UI::Shell::IDropTargetHelper,
    ours: std::cell::Cell<bool>,
}

/// True while `drag_files` runs.
#[cfg(windows)]
static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
impl Over {
    fn effect(&self) -> windows::Win32::System::Ole::DROPEFFECT {
        use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE};
        if self.ours.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }
}

#[cfg(windows)]
#[allow(non_snake_case)]
impl windows::Win32::System::Ole::IDropTarget_Impl for Over_Impl {
    fn DragEnter(&self, data: windows::core::Ref<'_, windows::Win32::System::Com::IDataObject>, _: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        at: &windows::Win32::Foundation::POINTL, effect: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> {
        self.ours.set(DRAGGING.load(std::sync::atomic::Ordering::Relaxed));
        let p = windows::Win32::Foundation::POINT { x: at.x, y: at.y };
        unsafe {
            *effect = self.effect();
            let _ = self.helper.DragEnter(self.hwnd, data.as_ref(), &p, *effect);
        }
        Ok(())
    }
    fn DragOver(&self, _: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, at: &windows::Win32::Foundation::POINTL,
        effect: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> {
        let p = windows::Win32::Foundation::POINT { x: at.x, y: at.y };
        unsafe {
            *effect = self.effect();
            let _ = self.helper.DragOver(&p, *effect);
        }
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        unsafe { let _ = self.helper.DragLeave(); }
        Ok(())
    }
    fn Drop(&self, data: windows::core::Ref<'_, windows::Win32::System::Com::IDataObject>, _: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        at: &windows::Win32::Foundation::POINTL, effect: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> {
        let p = windows::Win32::Foundation::POINT { x: at.x, y: at.y };
        unsafe {
            *effect = self.effect();
            let _ = self.helper.Drop(data.as_ref(), &p, *effect);
        }
        Ok(())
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

/// The picture as a Windows bitmap (32 bits, premultiplied).
#[cfg(windows)]
unsafe fn bitmap(pic: &crate::drag_pic::Pic) -> windows::core::Result<windows::Win32::Graphics::Gdi::HBITMAP> {
    use windows::Win32::Graphics::Gdi::{CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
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
    Ok(bitmap)
}

/// Our own picture instead of the one Explorer shows for these files.
#[cfg(windows)]
unsafe fn set_picture(data: &windows::Win32::System::Com::IDataObject, pic: &crate::drag_pic::Pic) -> windows::core::Result<()> {
    use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHDRAGIMAGE};
    let helper: IDragSourceHelper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)?;
    let bitmap = bitmap(pic)?;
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
        use gtk::cairo::{Format, ImageSurface, Operator};
        let scale = window.scale_factor();
        let (w, h, hot) = (p.w / scale, p.h / scale, (p.hot.0 / scale, p.hot.1 / scale));
        match ImageSurface::create_for_data(p.px, Format::ARgb32, p.w, p.h, p.w * 4) {
            Ok(s) => {
                s.set_device_scale(scale as f64, scale as f64);
                let icon = gtk::DrawingArea::new();
                icon.set_size_request(w, h);
                let held = drag.clone();
                icon.connect_draw(move |_, c| {
                    hold_at(&held, hot);
                    c.set_operator(Operator::Source);
                    let _ = c.set_source_surface(&s, 0.0, 0.0).and_then(|_| c.paint());
                    glib::Propagation::Stop
                });
                icon.show();
                drag.drag_set_icon_widget(&icon, hot.0, hot.1);
            }
            Err(e) => crate::clog!("ERROR drag picture: {e}"),
        }
    }
    Ok(())
}

/// Hyprland takes the place of the drag picture from its latest frame alone, and GTK only sends it
/// with the first: from the second frame on the picture hung below the mouse. So every frame says it again.
#[cfg(not(windows))]
fn hold_at(drag: &gtk::gdk::DragContext, hot: (i32, i32)) {
    use gtk::{gdk, glib::translate::*};
    // SAFETY: a live drag context. GDK sends the difference with the place before, so first back to 0.
    unsafe {
        gdk::ffi::gdk_drag_context_set_hotspot(drag.to_glib_none().0, 0, 0);
        gdk::ffi::gdk_drag_context_set_hotspot(drag.to_glib_none().0, hot.0, hot.1);
    }
    // That also asks for another frame, which would go on forever.
    let _ = drag.drag_window().and_then(|w| w.update_area());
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
