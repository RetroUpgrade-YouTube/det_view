//! Deleting files the way Explorer does: to the Recycle Bin by default, permanently
//! only when asked (SHIFT+DEL).

use std::path::PathBuf;

#[cfg(windows)]
pub fn delete(paths: &[PathBuf], permanent: bool) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
        FO_DELETE, SHFILEOPSTRUCTW,
    };

    if paths.is_empty() { return Ok(()); }
    // the API wants a double-NUL terminated list of wide paths
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        use std::os::windows::ffi::OsStrExt;
        list.extend(p.as_os_str().encode_wide());
        list.push(0);
    }
    list.push(0);

    let mut flags = FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI;
    if !permanent { flags |= FOF_ALLOWUNDO; } // no flag = delete for good

    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE as u32;
    op.pFrom = list.as_ptr();
    op.fFlags = flags as u16;
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 {
        return Err(format!("Windows refused the delete (code {rc})"));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("delete was cancelled".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn delete(paths: &[PathBuf], _permanent: bool) -> Result<(), String> {
    for p in paths {
        std::fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(())
}
