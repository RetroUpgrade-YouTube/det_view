//! Dragging files out of the window, as an OLE drag source.
//!
//! A full IDataObject is not needed: the shell builds one from PIDLs
//! (SHCreateDataObject), so only a minimal IDropSource is written here.

#[repr(C)]
struct DropSourceVtbl {
    query_interface: unsafe extern "system" fn(*mut DropSource, *const windows_sys::core::GUID, *mut *mut core::ffi::c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut DropSource) -> u32,
    release: unsafe extern "system" fn(*mut DropSource) -> u32,
    query_continue_drag: unsafe extern "system" fn(*mut DropSource, i32, u32) -> i32,
    give_feedback: unsafe extern "system" fn(*mut DropSource, u32) -> i32,
}

#[repr(C)]
struct DropSource {
    vtbl: *const DropSourceVtbl,
    refcount: u32,
}

const DRAGDROP_S_USEDEFAULTCURSORS: i32 = 0x0004_0102u32 as i32;
const DRAGDROP_S_DROP: i32 = 0x0004_0100u32 as i32;
const DRAGDROP_S_CANCEL: i32 = 0x0004_0101u32 as i32;
const MK_LBUTTON: u32 = 0x0001;
const S_OK: i32 = 0;

unsafe extern "system" fn qi(_t: *mut DropSource, _r: *const windows_sys::core::GUID, ppv: *mut *mut core::ffi::c_void) -> i32 {
    if !ppv.is_null() { *ppv = std::ptr::null_mut(); }
    0x8000_4005u32 as i32 // E_NOINTERFACE
}
unsafe extern "system" fn add_ref(t: *mut DropSource) -> u32 {
    (*t).refcount += 1;
    (*t).refcount
}
unsafe extern "system" fn release(t: *mut DropSource) -> u32 {
    (*t).refcount -= 1;
    let left = (*t).refcount;
    if left == 0 { drop(Box::from_raw(t)); }
    left
}
unsafe extern "system" fn query_continue_drag(_t: *mut DropSource, escape: i32, keys: u32) -> i32 {
    if escape != 0 { return DRAGDROP_S_CANCEL; }
    if keys & MK_LBUTTON == 0 { return DRAGDROP_S_DROP; }
    S_OK
}
unsafe extern "system" fn give_feedback(_t: *mut DropSource, _effect: u32) -> i32 {
    DRAGDROP_S_USEDEFAULTCURSORS
}

static VTBL: DropSourceVtbl = DropSourceVtbl {
    query_interface: qi,
    add_ref,
    release,
    query_continue_drag,
    give_feedback,
};

/// One drag at a time: the shell owns the mouse until it ends.
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Start a shell drag with the given files.
///
/// The drag runs on its own thread: DoDragDrop pumps a modal message loop, and running
/// that inside the frame that is currently painting the window would stall the viewer and
/// let the window procedure re-enter itself. On a second thread it is the normal case -
/// OLE initialised there, mouse captured by the drag, our window keeps painting.
#[cfg(windows)]
pub fn drag_files(paths: Vec<std::path::PathBuf>) {
    use std::sync::atomic::Ordering;
    let log = |m: &str| { use std::io::Write; let _ = writeln!(std::io::stderr(), "[drag] {}", m); };
    if paths.is_empty() { log("nothing to drag"); return; }
    if BUSY.swap(true, Ordering::SeqCst) { log("a drag is already running"); return; }
    std::thread::spawn(move || {
        let hr = unsafe { windows_sys::Win32::System::Ole::OleInitialize(std::ptr::null()) };
        log(&format!("thread ready, OleInitialize=0x{hr:08x}"));
        match drag_blocking(&paths) {
            Ok(()) => log("drag finished"),
            Err(e) => log(&format!("drag failed: {e}")),
        }
        BUSY.store(false, Ordering::SeqCst);
    });
}

#[cfg(not(windows))]
pub fn drag_files(_paths: Vec<std::path::PathBuf>) {}

#[cfg(windows)]
fn drag_blocking(paths: &[std::path::PathBuf]) -> Result<(), String> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::System::Ole::{DoDragDrop, DROPEFFECT_COPY, DROPEFFECT_MOVE};
    use windows_sys::Win32::UI::Shell::{SHCreateDataObject, SHParseDisplayName};

    if paths.is_empty() { return Err("nothing to drag".into()); }
    let iid_idataobject = windows_sys::core::GUID {
        data1: 0x0000_010e, data2: 0, data3: 0,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    let mut pids: Vec<*const windows_sys::Win32::UI::Shell::Common::ITEMIDLIST> = Vec::new();
    for p in paths {
        let wide: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16()
            .chain(std::iter::once(0)).collect();
        let mut pidl: *mut windows_sys::Win32::UI::Shell::Common::ITEMIDLIST = std::ptr::null_mut();
        let hr = unsafe { SHParseDisplayName(wide.as_ptr(), std::ptr::null_mut(), &mut pidl, 0,
                                             std::ptr::null_mut()) };
        if hr == 0 && !pidl.is_null() { pids.push(pidl); }
    }
    if pids.is_empty() { return Err("no item could be prepared".into()); }

    let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
    let hr = unsafe {
        SHCreateDataObject(std::ptr::null(), pids.len() as u32, pids.as_ptr(),
                           std::ptr::null_mut(), &iid_idataobject, &mut data)
    };
    if hr != 0 || data.is_null() {
        for p in &pids { unsafe { CoTaskMemFree(*p as *mut core::ffi::c_void) }; }
        return Err(format!("shell data object failed (0x{hr:08x})"));
    }

    let source = Box::into_raw(Box::new(DropSource { vtbl: &VTBL, refcount: 1 }));
    let mut effect: u32 = 0;
    { use std::io::Write; let _ = writeln!(std::io::stderr(), "[drag] calling DoDragDrop with {} item(s)", pids.len()); }
    unsafe {
        let hr = DoDragDrop(data, source as *mut core::ffi::c_void,
                   DROPEFFECT_COPY | DROPEFFECT_MOVE, &mut effect);
        { use std::io::Write; let _ = writeln!(std::io::stderr(), "[drag] DoDragDrop returned 0x{hr:08x} effect={effect}"); }
        // the shell owns its data object for the duration of the drag; leaving its
        // reference in place avoids hand-rolling a Release through a raw vtable, which
        // is not worth the undefined behaviour for one drag at a time
        for p in &pids { CoTaskMemFree(*p as *mut core::ffi::c_void); }
    }
    Ok(())
}
