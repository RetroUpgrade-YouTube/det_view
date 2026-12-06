// Windows clipboard file transfer (CF_HDROP), so copied files can be pasted in
// Explorer and Explorer's copies can be pasted back here.

use std::path::PathBuf;

#[cfg(windows)]
pub fn set_files(paths: &[PathBuf]) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    if paths.is_empty() { return false; }
    // DROPFILES (20 bytes) followed by a double-null-terminated list of wide paths
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        let wide: Vec<u16> = p.as_os_str().encode_wide().collect();
        list.extend_from_slice(&wide);
        list.push(0);
    }
    list.push(0);
    let header_len = 20usize;
    let bytes = header_len + list.len() * 2;
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if h.is_null() { return false; }
        let mem = GlobalLock(h) as *mut u8;
        if mem.is_null() { return false; }
        std::ptr::write_bytes(mem, 0, bytes);
        // pFiles = 20, pt = (0,0), fNC = 0, fWide = 1
        (mem as *mut u32).write_unaligned(header_len as u32);
        let flags = mem.add(16) as *mut u32;
        flags.write_unaligned(1);
        let dst = mem.add(header_len) as *mut u16;
        std::ptr::copy_nonoverlapping(list.as_ptr(), dst, list.len());
        GlobalUnlock(h);
        // another process (a browser, the shell) may hold the clipboard for a moment
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(std::ptr::null_mut()) != 0 { opened = true; break; }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened { return false; }
        EmptyClipboard();
        let ok = !SetClipboardData(15, h).is_null(); // CF_HDROP = 15
        CloseClipboard();
        ok
    }
}

#[cfg(windows)]
pub fn get_files() -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
    use windows_sys::Win32::UI::Shell::DragQueryFileW;

    let mut out = Vec::new();
    unsafe {
        if IsClipboardFormatAvailable(15) == 0 { return out; }
        if OpenClipboard(std::ptr::null_mut()) == 0 { return out; }
        let h = GetClipboardData(15);
        if !h.is_null() {
            let count = DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0);
            for i in 0..count {
                let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize;
                if len == 0 { continue; }
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32);
                buf.truncate(len);
                out.push(PathBuf::from(std::ffi::OsString::from_wide(&buf)));
            }
        }
        CloseClipboard();
    }
    out
}

#[cfg(not(windows))]
pub fn set_files(_paths: &[PathBuf]) -> bool { false }

#[cfg(not(windows))]
pub fn get_files() -> Vec<PathBuf> { Vec::new() }

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Proves the CF_HDROP block we build is readable back through the same API the GUI
    /// uses - i.e. the format is valid, not just "no error returned".
    #[test]
    fn round_trips_file_list() {
        let dir = std::env::temp_dir().join("det_view_clip_selftest");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("det_view clipboard test.txt");
        std::fs::write(&f, b"clipboard").unwrap();
        if !set_files(std::slice::from_ref(&f)) {
            eprintln!("clipboard busy - skipped");
            return;
        }
        let got = get_files();
        assert!(got.iter().any(|p| p == &f), "round trip returned {:?}", got);
    }
}
