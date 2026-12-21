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

#[cfg(not(windows))]
pub fn drag_files(_hwnd: isize, paths: &[std::path::PathBuf]) -> Result<bool, String> {
    crate::clog!("drag: {} file(s) (only Windows drags)", paths.len());
    Ok(false)
}
