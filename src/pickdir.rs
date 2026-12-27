//! The shell's own "select a folder" dialog. Every Windows user knows it, and it beats
//! typing a path: the conversion dialog and the editor setting both use it.

/// Ask for a folder. Returns None when the user cancels.
#[cfg(windows)]
pub fn pick_folder(title: &str) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW};

    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut display = [0u16; 260];
    let mut bi: BROWSEINFOW = unsafe { std::mem::zeroed() };
    bi.pszDisplayName = display.as_mut_ptr();
    bi.lpszTitle = t.as_ptr();
    // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
    bi.ulFlags = 0x0000_0001 | 0x0000_0040;
    let pidl = unsafe { SHBrowseForFolderW(&bi) };
    if pidl.is_null() { return None; }
    let mut out = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, out.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl as *mut core::ffi::c_void) };
    if ok == 0 { return None; }
    let end = out.iter().position(|c| *c == 0).unwrap_or(out.len());
    if end == 0 { return None; }
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&out[..end])))
}

#[cfg(not(windows))]
pub fn pick_folder(_title: &str) -> Option<std::path::PathBuf> { None }

/// The .exe files in a folder, for the editor picker: no file dialog is needed when the
/// folder can be chosen and then the program out of a short list.
pub fn exes_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(dir).ok()
        .map(|rd| rd.flatten().map(|e| e.path())
            .filter(|p| p.is_file()
                && p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false))
            .collect())
        .unwrap_or_default();
    v.sort();
    v
}
