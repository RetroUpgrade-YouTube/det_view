//! WMF and EMF via Windows GDI.
//!
//! A metafile is not an image format you decode yourself - it is a recorded list
//! of GDI calls, and the renderer IS GDI. So this module does not implement a
//! metafile interpreter. It hands the file back to Windows through
//! GetEnhMetaFileW / GetMetaFileW and PlayMetaFile - the same path a Windows
//! application of the era took - and reads the result out of a 32-bit DIB section.
//!
//! Consequence for testing: there is no independent oracle for "what pixels
//! should this produce". The reference is GDI itself.

#[cfg(windows)]
mod imp {
    use image::RgbaImage;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::*;

    const MAX_SIDE: i32 = 4096;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Render through GDI into RGBA. `enhanced` picks the EMF entry point.
    unsafe fn render(path: &std::path::Path, side: i32, enhanced: bool) -> Result<RgbaImage, String> {
        let wpath = wide(path.as_os_str());
        let hmf: *mut core::ffi::c_void = if enhanced {
            GetEnhMetaFileW(wpath.as_ptr())
        } else {
            GetMetaFileW(wpath.as_ptr())
        };
        if hmf.is_null() {
            return Err(if enhanced { "GDI returned no handle for this EMF" } else { "GDI returned no handle for this WMF" }.into());
        }

        let display = [68u16, 73, 83, 80, 76, 65, 89, 0]; // "DISPLAY\0"
        let refdc = CreateDCW(display.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null());
        if refdc.is_null() {
            cleanup(hmf, enhanced);
            return Err("no DISPLAY device context".into());
        }
        let memdc = CreateCompatibleDC(refdc);
        if memdc.is_null() {
            DeleteDC(refdc);
            cleanup(hmf, enhanced);
            return Err("CreateCompatibleDC failed".into());
        }

        // Natural size: EMF carries it in the header (device pixels); for WMF,
        // selecting the metafile makes GetDeviceCaps report recorded extents.
        let (w, h) = if enhanced {
            let mut hdr: ENHMETAHEADER = std::mem::zeroed();
            if GetEnhMetaFileHeader(hmf, std::mem::size_of::<ENHMETAHEADER>() as u32, &mut hdr) == 0 {
                DeleteDC(memdc);
                DeleteDC(refdc);
                cleanup(hmf, enhanced);
                return Err("GetEnhMetaFileHeader failed".into());
            }
            let b = &hdr.rclBounds;
            ((b.right - b.left).abs(), (b.bottom - b.top).abs())
        } else {
            SelectObject(memdc, hmf);
            (GetDeviceCaps(memdc, HORZRES as i32), GetDeviceCaps(memdc, VERTRES as i32))
        };
        if w <= 0 || h <= 0 {
            DeleteDC(memdc);
            DeleteDC(refdc);
            cleanup(hmf, enhanced);
            return Err("metafile has no drawable area".into());
        }

        let scale = (side.min(MAX_SIDE) as f64) / (w.max(h) as f64);
        let (sw, sh) = if scale < 1.0 {
            (((w as f64) * scale).round() as i32, ((h as f64) * scale).round() as i32)
        } else {
            (w, h)
        };
        let (sw, sh) = (sw.max(1), sh.max(1));

        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = sw;
        bi.bmiHeader.biHeight = -sh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(memdc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(memdc);
            DeleteDC(refdc);
            cleanup(hmf, enhanced);
            return Err("CreateDIBSection failed".into());
        }
        SelectObject(memdc, dib);

        // Anisotropic mapping is what scales the playback.
        SetMapMode(memdc, MM_ANISOTROPIC);
        SetWindowExtEx(memdc, w, h, std::ptr::null_mut());
        SetViewportExtEx(memdc, sw, sh, std::ptr::null_mut());

        // Playback differs by flavour: PlayMetaFile is documented for STANDARD
        // (WMF) metafiles; for enhanced ones the documented playback API is
        // PlayEnhMetaFile, which takes the destination rect. (EnumEnhMetaFile is
        // the enumeration API - measured here it returns 0 with ERROR_INVALID_PARAMETER
        // on every call shape, including the NULL-callback form the docs mention.)
        // Paint the destination white first: GDI leaves untouched areas as the
    // section's zeroed memory (black), and every viewer we compared against shows
    // metafiles on white.
    unsafe {
        let white = GetStockObject(WHITE_BRUSH);
        let rc = RECT { left: 0, top: 0, right: sw, bottom: sh };
        SelectObject(memdc, white);
        ExtTextOutW(memdc, 0, 0, ETO_OPAQUE, &rc, std::ptr::null(), 0, std::ptr::null());
    }

    let dst = RECT { left: 0, top: 0, right: sw, bottom: sh };
        let played = if enhanced {
            PlayEnhMetaFile(memdc, hmf, &dst)
        } else {
            PlayMetaFile(memdc, hmf)
        };
        if played == 0 {
            DeleteObject(dib);
            DeleteDC(memdc);
            DeleteDC(refdc);
            cleanup(hmf, enhanced);
            return Err("GDI playback failed".into());
        }

        let mut buf = vec![0u8; (sw as usize) * (sh as usize) * 4];
        if GetDIBits(memdc, dib, 0, sh as u32, buf.as_mut_ptr() as *mut core::ffi::c_void, &mut bi, DIB_RGB_COLORS) == 0 {
            DeleteObject(dib);
            DeleteDC(memdc);
            DeleteDC(refdc);
            cleanup(hmf, enhanced);
            return Err("GetDIBits failed".into());
        }

        let mut img = RgbaImage::new(sw as u32, sh as u32);
        for y in 0..sh as usize {
            for x in 0..sw as usize {
                let o = (y * sw as usize + x) * 4;
                img.put_pixel(x as u32, y as u32, image::Rgba([buf[o + 2], buf[o + 1], buf[o], 255]));
            }
        }

        DeleteObject(dib);
        DeleteDC(memdc);
        DeleteDC(refdc);
        cleanup(hmf, enhanced);
        Ok(img)
    }

    unsafe fn cleanup(hmf: *mut core::ffi::c_void, enhanced: bool) {
        if enhanced {
            DeleteEnhMetaFile(hmf as _);
        } else {
            DeleteMetaFile(hmf as _);
        }
    }

    pub fn load_wmf(path: &std::path::Path) -> Result<RgbaImage, String> {
        unsafe { render(path, 2048, false) }
    }

    pub fn load_emf(path: &std::path::Path) -> Result<RgbaImage, String> {
        unsafe { render(path, 2048, true) }
    }
}

#[cfg(windows)]
pub use imp::{load_emf, load_wmf};

#[cfg(not(windows))]
pub fn load_wmf(_: &std::path::Path) -> Result<image::RgbaImage, String> {
    Err("WMF needs Windows GDI".into())
}
#[cfg(not(windows))]
pub fn load_emf(_: &std::path::Path) -> Result<image::RgbaImage, String> {
    Err("EMF needs Windows GDI".into())
}
