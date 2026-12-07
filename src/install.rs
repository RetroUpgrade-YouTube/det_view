// Registry registration for det_view - HKCU only, so it needs no admin.
// The original's own strings name /Install, /setassoc and /uninstall; we implement the same three
// switches with our own identity. Ground truth from this machine: the original registers one ProgID
// per extension (HKCU\Software\Classes\.png default was "ACDSee.PNG"), so we mirror that shape as
// det_view.<EXT>. Four environment facts, all learned by being wrong first:
//   * Documented masks only: KEY_READ=0x20019, KEY_WRITE=0x20006 (SET_VALUE 0x0002 | CREATE_SUB_KEY
//     0x0004), plus KEY_WOW64_64KEY=0x0100. An invented mask is how RegSetValueExW answered LSTATUS 5.
//   * HKCU\Software\Classes denies DELETE/WRITE_DAC to the user, so KEY_ALL_ACCESS on it fails;
//     keys created under it stay as empty shells after uninstall - stated in output, not hidden.
//   * Address keys by their REAL path (Software\Classes\.ext). The shortcut HKCU\Classes\.ext does
//     NOT resolve here, so reads through it silently saw nothing - which is why backups went missing.
//   * LSTATUS 2 on a read/delete means "nothing there" for per-user classes; that is normal, not an
//     error. Everything else reports itself.

use std::path::{Path, PathBuf};

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::System::Registry::*;

    const CLASSES: &str = "Software\\Classes";
    const APP_KEY: &str = "Software\\det_view";
    const ICON_FILE: &str = "det_view.ico";
    const ICON_BYTES: &[u8] = include_bytes!("../assets/det_view.ico");

    // Formats det_view can actually decode - the registration set stays exactly this list.
    pub const REG_EXT: &[&str] = &["jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp",
        "ico", "tga", "qoi", "pnm", "pcx", "dib", "dcx", "psd", "rle", "wmf", "emf"];

    const KEY_READ_X64: u32 = 0x20119;
    const KEY_WRITE_X64: u32 = 0x20106;
    const NOT_FOUND: u32 = 2;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn close(h: HKEY) { unsafe { RegCloseKey(h) }; }
    fn progid_for(ext: &str) -> String { format!("det_view.{}", ext.to_ascii_uppercase()) }
    fn report(r: Result<(), String>) { if let Err(e) = r { println!("  note: {}", e); } }

    unsafe fn open(hk: HKEY, sub: &str, sam: u32) -> Result<HKEY, u32> {
        let w = wide(sub);
        let mut h = std::ptr::null_mut();
        let st = unsafe { RegOpenKeyExW(hk, w.as_ptr(), 0, sam, &mut h) };
        if st == 0 { Ok(h) } else { Err(st) }
    }

    unsafe fn create(hk: HKEY, sub: &str, sam: u32) -> Result<HKEY, u32> {
        let w = wide(sub);
        let mut h = std::ptr::null_mut();
        let st = unsafe { RegCreateKeyExW(hk, w.as_ptr(), 0, std::ptr::null(), 0, sam,
            std::ptr::null(), &mut h, std::ptr::null_mut()) };
        if st == 0 { Ok(h) } else { Err(st) }
    }

    fn err(verb: &str, sub: &str, st: u32) -> String { format!("{} {} -> LSTATUS {}", verb, sub, st) }

    /// Set one value on a key addressed by its real path. Absent key is treated as nothing to do.
    unsafe fn set_val(hk: HKEY, sub: &str, name: Option<&str>, data: &str) -> Result<(), String> {
        let h = match unsafe { create(hk, sub, KEY_WRITE_X64) } {
            Ok(h) => h,
            Err(s) if s == NOT_FOUND => return Ok(()),
            Err(s) => return Err(err("open", sub, s)),
        };
        let wn = name.map(|s| wide(s));
        let wnp = match &wn { Some(v) => v.as_ptr(), None => std::ptr::null() };
        let v = wide(data);
        let bytes = unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, (v.len() - 1) * 2) };
        let st = unsafe { RegSetValueExW(h, wnp, 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32) };
        close(h);
        if st == 0 { Ok(()) } else { Err(err("set", sub, st)) }
    }

    /// Read one value from a key addressed by its real path; absent reads as None.
    unsafe fn read_val(hk: HKEY, sub: &str, name: Option<&str>) -> Result<Option<String>, String> {
        let h = match unsafe { open(hk, sub, KEY_READ_X64) } {
            Ok(h) => h,
            Err(s) if s == NOT_FOUND => return Ok(None),
            Err(s) => return Err(err("open", sub, s)),
        };
        let wn = name.map(|s| wide(s));
        let wnp = match &wn { Some(v) => v.as_ptr(), None => std::ptr::null() };
        let mut n = 0u32;
        let st = unsafe { RegQueryValueExW(h, wnp, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut n) };
        if st != 0 { close(h); return Ok(None); }
        let mut buf = vec![0u16; (n as usize / 2) + 2];
        let mut len = n;
        let st = unsafe { RegQueryValueExW(h, wnp, std::ptr::null_mut(), std::ptr::null_mut(), buf.as_mut_ptr() as *mut u8, &mut len) };
        close(h);
        if st != 0 { return Ok(None); }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(Some(String::from_utf16_lossy(&buf[..end])))
    }

    unsafe fn del_val(hk: HKEY, sub: &str, name: Option<&str>) -> Result<(), String> {
        let h = match unsafe { open(hk, sub, KEY_WRITE_X64) } {
            Ok(h) => h,
            Err(s) if s == NOT_FOUND => return Ok(()),
            Err(s) => return Err(err("open", sub, s)),
        };
        let wn = name.map(|s| wide(s));
        let wnp = match &wn { Some(v) => v.as_ptr(), None => std::ptr::null() };
        let st = unsafe { RegDeleteValueW(h, wnp) };
        close(h);
        if st == 0 { Ok(()) } else { Err(err("delete", sub, st)) }
    }

    fn app_data_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("det_view")
    }

    pub fn install(exe: &Path, dry: bool) -> Result<(), String> {
        let dir = app_data_dir();
        let icon_path = dir.join(ICON_FILE);
        println!("install - HKCU\\Software\\Classes (no admin needed)");
        println!("  exe   : {}", exe.display());
        println!("  icon  : {}", icon_path.display());
        for e in REG_EXT { println!("  progid: {} -> shell\\open\\command + DefaultIcon", progid_for(e)); }
        if dry { println!("  (--dry: nothing written)"); return Ok(()); }

        std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {}", dir.display(), e))?;
        std::fs::write(&icon_path, ICON_BYTES).map_err(|e| format!("write icon: {}", e))?;

        unsafe {
            for e in REG_EXT {
                let pid = progid_for(e);
                set_val(HKEY_CURRENT_USER, &format!("{}\\{}", CLASSES, pid), None, "DET_VIEW")?; // FriendlyAppName slot
                set_val(HKEY_CURRENT_USER, &format!("{}\\{}\\shell\\open\\command", CLASSES, pid), None,
                    &format!("\"{}\" \"%1\"", exe.display()))?;
                set_val(HKEY_CURRENT_USER, &format!("{}\\{}\\DefaultIcon", CLASSES, pid), None,
                    &icon_path.display().to_string())?;
            }
        }
        println!("  written: {} progids + icon file (no extension defaults touched)", REG_EXT.len());
        Ok(())
    }

    pub fn set_assoc_all_auto(dry: bool) -> Result<(), String> {
        println!("/setassoc:all:auto - make det_view the default for every format it decodes");
        for e in REG_EXT { println!("  .{} default -> {}", e, progid_for(e)); }
        if dry { println!("  (--dry: nothing written)"); return Ok(()); }
        unsafe {
            set_val(HKEY_CURRENT_USER, APP_KEY, None, "DET_VIEW")?; // our own key holds the backups
            for e in REG_EXT {
                let sub = format!("{}\\.{}", CLASSES, e);
                if let Some(prev) = read_val(HKEY_CURRENT_USER, &sub, None)? {
                    if !prev.is_empty() && prev != progid_for(e) {
                        set_val(HKEY_CURRENT_USER, APP_KEY, Some(e), &prev)?; // remember it
                    }
                }
                set_val(HKEY_CURRENT_USER, &sub, None, &progid_for(e))?;
            }
        }
        println!("  set default for {} extensions (previous values remembered for /uninstall)", REG_EXT.len());
        Ok(())
    }

    pub fn uninstall() -> Result<(), String> {
        println!("/uninstall - remove what /Install and /setassoc put in HKCU");
        unsafe {
            // 1. restore remembered defaults (backups are named values under our own key)
            for e in REG_EXT {
                if let Some(prev) = read_val(HKEY_CURRENT_USER, APP_KEY, Some(e))? {
                    report(set_val(HKEY_CURRENT_USER, &format!("{}\\.{}", CLASSES, e), None, &prev));
                    report(del_val(HKEY_CURRENT_USER, APP_KEY, Some(e)));
                }
            }
            // 2. drop our progid values
            for e in REG_EXT {
                let pid = progid_for(e);
                report(del_val(HKEY_CURRENT_USER, &format!("{}\\{}\\shell\\open\\command", CLASSES, pid), None));
                report(del_val(HKEY_CURRENT_USER, &format!("{}\\{}\\DefaultIcon", CLASSES, pid), None));
                report(del_val(HKEY_CURRENT_USER, &format!("{}\\{}", CLASSES, pid), None));
            }
            // 3. drop extension defaults only when they are ours
            for e in REG_EXT {
                let sub = format!("{}\\.{}", CLASSES, e);
                if matches!(read_val(HKEY_CURRENT_USER, &sub, None)?.as_deref(), Some(p) if p == progid_for(e)) {
                    report(del_val(HKEY_CURRENT_USER, &sub, None));
                }
            }
        }
        println!("  (keys we created stay as empty shells - HKCU\\Software\\Classes denies DELETE)");
        println!("  (icon file left at {})", app_data_dir().display());
        Ok(())
    }

    // Our own settings storage - named values under our own HKCU key. Used by wallpaper restore;
    // the original has its own equivalents (PrevWallpaper and friends in its settings key).
    pub fn remember(name: &str, data: &str) -> Result<(), String> { unsafe { set_val(HKEY_CURRENT_USER, APP_KEY, Some(name), data) } }
    pub fn recall(name: &str) -> Result<Option<String>, String> { unsafe { read_val(HKEY_CURRENT_USER, APP_KEY, Some(name)) } }
    pub fn forget(name: &str) -> Result<(), String> { unsafe { del_val(HKEY_CURRENT_USER, APP_KEY, Some(name)) } }

    /// Read a named value from any HKCU key (used for Control Panel\Desktop wallpaper paths).
    pub fn hkcu_value(key: &str, name: Option<&str>) -> Result<Option<String>, String> {
        unsafe { read_val(HKEY_CURRENT_USER, key, name) }
    }
}

#[cfg(windows)]
pub use imp::{install, set_assoc_all_auto, uninstall, remember, recall, forget, hkcu_value};

#[cfg(not(windows))]
pub fn install(_exe: &Path, _dry: bool) -> Result<(), String> { Err("registry registration is Windows-only".into()) }
#[cfg(not(windows))]
pub fn remember(_name: &str, _data: &str) -> Result<(), String> { Err("settings are Windows-only".into()) }
#[cfg(not(windows))]
pub fn recall(_name: &str) -> Result<Option<String>, String> { Ok(None) }
#[cfg(not(windows))]
pub fn forget(_name: &str) -> Result<(), String> { Ok(()) }
#[cfg(not(windows))]
pub fn hkcu_value(_key: &str, _name: Option<&str>) -> Result<Option<String>, String> { Ok(None) }
#[cfg(not(windows))]
pub fn set_assoc_all_auto(_dry: bool) -> Result<(), String> { Err("registry registration is Windows-only".into()) }
#[cfg(not(windows))]
pub fn uninstall() -> Result<(), String> { Err("registry registration is Windows-only".into()) }


// ---------------------------------------------------------------------------
// Optional per-user installation: the program is copied into
// %LOCALAPPDATA%\Programs\DET_VIEW with Desktop and Start Menu shortcuts.
// Nothing here needs administrator rights, and the portable copy is untouched.
// ---------------------------------------------------------------------------

pub fn programs_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("DET_VIEW")
}

pub fn app_installed() -> bool {
    programs_dir().join("det_view-gui.exe").exists()
}

/// Copy the executables (and the manual when present) into the install folder.
pub fn copy_to_programs() -> Result<std::path::PathBuf, String> {
    let src = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "cannot locate the program folder".to_string())?;
    let dst = programs_dir();
    std::fs::create_dir_all(&dst).map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    for name in ["det_view-gui.exe", "det_view.exe", "DET_VIEW-Manual.pdf"] {
        let from = src.join(name);
        if from.exists() {
            std::fs::copy(&from, dst.join(name)).map_err(|e| format!("cannot copy {name}: {e}"))?;
        }
    }
    Ok(dst)
}

/// Desktop and Start Menu shortcuts, made by the shell's own shortcut object.
pub fn make_shortcuts() -> Result<(), String> {
    let dir = programs_dir();
    let target = dir.join("det_view-gui.exe");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $desktop = [Environment]::GetFolderPath('Desktop'); \
         $menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'DET_VIEW.lnk'; \
         foreach ($p in @((Join-Path $desktop 'DET_VIEW.lnk'), $menu)) {{ \
           $s = $ws.CreateShortcut($p); \
           $s.TargetPath = '{}'; \
           $s.WorkingDirectory = '{}'; \
           $s.IconLocation = '{}'; \
           $s.Description = 'DET_VIEW image browser'; \
           $s.Save() }}",
        target.display(), dir.display(), target.display());
    run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script])
}

/// Remove the shortcuts and the installed folder. The running copy is untouched.
pub fn remove_app() -> Result<(), String> {
    let script = "$ws = New-Object -ComObject WScript.Shell; \
        foreach ($p in @((Join-Path ([Environment]::GetFolderPath('Desktop')) 'DET_VIEW.lnk'), \
                         (Join-Path ([Environment]::GetFolderPath('Programs')) 'DET_VIEW.lnk'))) {{ \
          if (Test-Path $p) {{ Remove-Item $p -Force }} }}";
    run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-Command", script])?;
    let dir = programs_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
    }
    Ok(())
}

#[cfg(windows)]
fn run_hidden(exe: &str, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot run {exe}: {e}"))?;
    if out.status.success() { Ok(()) } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(not(windows))]
fn run_hidden(_exe: &str, _args: &[&str]) -> Result<(), String> {
    Err("installation is Windows only".to_string())
}
