//! Reading an image from the Windows clipboard, so a screenshot can be saved as a file
//! without opening another program first.

#[derive(Clone)]
pub struct ClipImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Changes whenever any application writes to the clipboard: cheap to poll.
#[cfg(windows)]
pub fn sequence() -> u32 {
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
pub fn sequence() -> u32 { 0 }

/// True when the clipboard holds an image but no files - a copied file list must never be
/// mistaken for a screenshot.
#[cfg(windows)]
pub fn has_image() -> bool {
    use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;
    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;
    const CF_HDROP: u32 = 15;
    unsafe {
        IsClipboardFormatAvailable(CF_HDROP) == 0
            && IsClipboardFormatAvailable(2) == 0
            && (IsClipboardFormatAvailable(CF_DIB) != 0
                || IsClipboardFormatAvailable(CF_DIBV5) != 0
                || IsClipboardFormatAvailable(register_png()) != 0)
    }
}

#[cfg(not(windows))]
pub fn has_image() -> bool { false }

#[cfg(windows)]
fn register_png() -> u32 {
    // screenshots from the Snipping Tool publish a "PNG" format as well as a DIB
    let name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW(name.as_ptr()) }
}

/// Read the image, preferring the PNG flavour because it keeps the exact pixels.
#[cfg(windows)]
pub fn read_image() -> Option<ClipImage> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    const CF_DIB: u32 = 8;
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let mut out = None;

        // 1) PNG, if the source provided it
        let png_fmt = register_png();
        if IsClipboardFormatAvailable(png_fmt) != 0 {
            let h = GetClipboardData(png_fmt);
            if !h.is_null() {
                let ptr = GlobalLock(h) as *const u8;
                if !ptr.is_null() {
                    let len = GlobalSize(h);
                    if len > 0 {
                        let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let rgba = img.to_rgba8();
                            out = Some(ClipImage {
                                width: rgba.width(),
                                height: rgba.height(),
                                rgba: rgba.into_raw(),
                            });
                        }
                    }
                    GlobalUnlock(h);
                }
            }
        }

        // 1b) Print Screen publishes CF_BITMAP only, not a DIB
        if out.is_none() && IsClipboardFormatAvailable(2) != 0 {
            out = read_bitmap();
        }

        // 2) otherwise decode the DIB ourselves (24 or 32 bpp, uncompressed)
        if out.is_none() && IsClipboardFormatAvailable(CF_DIB) != 0 {
            let h = GetClipboardData(CF_DIB);
            if !h.is_null() {
                let ptr = GlobalLock(h) as *const u8;
                if !ptr.is_null() {
                    let len = GlobalSize(h);
                    out = parse_dib(std::slice::from_raw_parts(ptr, len));
                    GlobalUnlock(h);
                }
            }
        }

        CloseClipboard();
        out
    }
}

/// BITMAPINFOHEADER layout: size, width, height, planes, bitcount, compression, sizeimage...
fn parse_dib(data: &[u8]) -> Option<ClipImage> {
    if data.len() < 40 { return None; }
    let u32_at = |o: usize| -> u32 { u32::from_le_bytes([data[o], data[o+1], data[o+2], data[o+3]]) };
    let i32_at = |o: usize| -> i32 { u32_at(o) as i32 };
    let u16_at = |o: usize| -> u16 { u16::from_le_bytes([data[o], data[o+1]]) };

    let header = u32_at(0) as usize;
    let width = i32_at(4);
    let height = i32_at(8);
    let bpp = u16_at(14) as u32;
    let compression = u32_at(16);
    if width <= 0 || height == 0 { return None; }
    if bpp != 24 && bpp != 32 { return None; }
    if compression != 0 { return None; } // BI_RGB only; BITFIELDS screenshots are rare

    let w = width as u32;
    let h = height.unsigned_abs();
    let bottom_up = height > 0;
    let offset = header; // BI_RGB, no palette for 24/32 bpp
    let stride = ((w * bpp + 31) / 32) * 4;
    if offset as u64 + stride as u64 * h as u64 > data.len() as u64 { return None; }

    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let src_row = if bottom_up { h - 1 - y } else { y };
        let row = offset + (src_row * stride) as usize;
        for x in 0..w {
            let p = row + (x * (bpp / 8)) as usize;
            let (b, g, r) = (data[p], data[p+1], data[p+2]);
            let a = if bpp == 32 { data[p+3] } else { 255 };
            let dst = ((y * w + x) * 4) as usize;
            rgba[dst] = r;
            rgba[dst+1] = g;
            rgba[dst+2] = b;
            // a screenshot usually carries alpha 0 in every pixel; treat 0 as opaque
            rgba[dst+3] = if a == 0 { 255 } else { a };
        }
    }
    Some(ClipImage { width: w, height: h, rgba })
}

/// Save the image as a PNG at the given path.
pub fn save_png(img: &ClipImage, path: &std::path::Path) -> Result<(), String> {
    let buf: image::RgbaImage = image::ImageBuffer::from_raw(img.width, img.height, img.rgba.clone())
        .ok_or_else(|| "the clipboard image is malformed".to_string())?;
    image::DynamicImage::ImageRgba8(buf)
        .save(path)
        .map_err(|e| e.to_string())
}


/// Diagnostic used by the CLI when the reader finds nothing.
#[cfg(windows)]
pub fn debug_state() -> String {
    use windows_sys::Win32::System::DataExchange::{IsClipboardFormatAvailable, OpenClipboard, CloseClipboard};
    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;
    const CF_HDROP: u32 = 15;
    unsafe {
        let png = register_png();
        let opened = OpenClipboard(std::ptr::null_mut()) != 0;
        let dib = IsClipboardFormatAvailable(CF_DIB) != 0;
        let dib5 = IsClipboardFormatAvailable(CF_DIBV5) != 0;
        let files = IsClipboardFormatAvailable(CF_HDROP) != 0;
        let p = IsClipboardFormatAvailable(png) != 0;
        if opened { CloseClipboard(); }
        format!("open={opened} CF_DIB={dib} CF_DIBV5={dib5} CF_HDROP={files} PNG={p} png_id={png}")
    }
}

#[cfg(not(windows))]
pub fn debug_state() -> String { "not windows".into() }


#[cfg(windows)]
pub fn dib_debug() -> String {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    const CF_DIB: u32 = 8;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return "open failed".into(); }
        let mut msg = String::new();
        let h = GetClipboardData(CF_DIB);
        msg += &format!("handle_null={} ", h.is_null());
        if !h.is_null() {
            let size = GlobalSize(h);
            msg += &format!("size={size} ");
            let ptr = GlobalLock(h) as *const u8;
            msg += &format!("lock_null={} ", ptr.is_null());
            if !ptr.is_null() {
                let head = std::slice::from_raw_parts(ptr, 40.min(size));
                if head.len() >= 20 {
                    let u = |o: usize| u32::from_le_bytes([head[o], head[o+1], head[o+2], head[o+3]]);
                    msg += &format!("hdr={} w={} h={} bpp={} comp={} ",
                        u(0), u(4) as i32, u(8) as i32,
                        u16::from_le_bytes([head[14], head[15]]), u(16));
                }
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        msg
    }
}


/// CF_BITMAP (what the Print key leaves behind) converted through GetDIBits.
#[cfg(windows)]
fn read_bitmap() -> Option<ClipImage> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 { return None; }
        let mut out = None;
        let hb = GetClipboardData(2);
        if !hb.is_null() {
            let mut bm: BITMAP = std::mem::zeroed();
            let got = GetObjectW(hb, std::mem::size_of::<BITMAP>() as i32,
                                 &mut bm as *mut _ as *mut _);
            if got != 0 && bm.bmWidth > 0 && bm.bmHeight > 0 {
                let (w, h) = (bm.bmWidth as u32, bm.bmHeight as u32);
                let dc = CreateCompatibleDC(std::ptr::null_mut());
                if !dc.is_null() {
                    let mut bmi: BITMAPINFO = std::mem::zeroed();
                    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                    bmi.bmiHeader.biWidth = w as i32;
                    bmi.bmiHeader.biHeight = -(h as i32); // top-down rows
                    bmi.bmiHeader.biPlanes = 1;
                    bmi.bmiHeader.biBitCount = 32;
                    bmi.bmiHeader.biCompression = BI_RGB;
                    let mut buf = vec![0u8; (w * h * 4) as usize];
                    let lines = GetDIBits(dc, hb as _, 0, h, buf.as_mut_ptr() as *mut _,
                                          &mut bmi, DIB_RGB_COLORS);
                    if lines != 0 {
                        let mut rgba = buf;
                        for px in rgba.chunks_exact_mut(4) {
                            px.swap(0, 2);          // BGRA -> RGBA
                            if px[3] == 0 { px[3] = 255; }
                        }
                        out = Some(ClipImage { width: w, height: h, rgba });
                    }
                    DeleteDC(dc);
                }
            }
        }
        CloseClipboard();
        out
    }
}

#[cfg(not(windows))]
fn read_bitmap() -> Option<ClipImage> { None }
