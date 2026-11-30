#[path = "metafile.rs"]
mod metafile;

// Clean-room decoders for legacy formats ACDSee 3.1 handled.
// Written from published format specifications - no ACDSee code involved.

use image::RgbaImage;

#[path = "exif.rs"]
pub mod exif;

#[path = "raw.rs"]
pub mod raw;

pub fn load_any(path: &std::path::Path) -> Result<image::DynamicImage, String> {
    let ext = path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // Camera raw: demosaic through rawler, fall back to the embedded JPEG preview.
    if raw::EXTS.contains(&ext.as_str()) {
        return raw::load(path, &bytes);
    }
    // Metafiles are rendered by GDI from the file itself, not from bytes.
    let img = match ext.as_str() {
        "wmf" => metafile::load_wmf(path)?,
        "emf" => metafile::load_emf(path)?,
        "pcx" => pcx(&bytes)?,
        "dib" => dib(&bytes)?,
        "dcx" => dcx(&bytes)?,
        "psd" => psd(&bytes)?,
        "rle" => utah_rle(&bytes)?,
        _ => {
            let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
            // JPEGs may carry an EXIF orientation (our lossless rotate writes it)
            return Ok(apply_orientation(img, exif::orientation(&bytes)));
        }
    };
    Ok(image::DynamicImage::ImageRgba8(img))
}

/// Thumbnail decode: RAW files use the embedded preview (milliseconds) instead of
/// a full demosaic, which would take seconds per file on a folder of 200 raws.
pub fn load_thumb(path: &std::path::Path) -> Result<image::DynamicImage, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if raw::EXTS.contains(&ext.as_str()) {
        return raw::thumbnail(path).or_else(|_| load_any(path));
    }
    load_any(path)
}

fn apply_orientation(img: image::DynamicImage, o: u8) -> image::DynamicImage {
    match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn rle_decode(data: &[u8], start: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(data.len() * 2);
    let mut i = start;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if b & 0xC0 == 0xC0 {
            let n = (b & 0x3F) as usize;
            if i >= data.len() {
                return Err("truncated RLE run".into());
            }
            let v = data[i];
            i += 1;
            out.extend(std::iter::repeat(v).take(n));
        } else {
            out.push(b);
        }
    }
    Ok(out)
}

/// PCX: 128-byte header, RLE body, optional 256-colour palette at EOF.
pub fn pcx(data: &[u8]) -> Result<RgbaImage, String> {
    if data.len() < 128 {
        return Err("pcx: too short".into());
    }
    if data[0] != 0x0A {
        return Err("pcx: bad magic".into());
    }
    let encoding = data[2];
    let bpp = data[3] as usize;
    let xmin = u16le(data, 4) as usize;
    let ymin = u16le(data, 6) as usize;
    let xmax = u16le(data, 8) as usize;
    let ymax = u16le(data, 10) as usize;
    let planes = data[65] as usize;
    let bpl = u16le(data, 66) as usize;

    let w = xmax.saturating_sub(xmin) + 1;
    let h = ymax.saturating_sub(ymin) + 1;
    if w == 0 || h == 0 || w > 65535 || h > 65535 {
        return Err("pcx: bad dimensions".into());
    }

    let body = if encoding == 1 {
        rle_decode(data, 128)?
    } else {
        data[128..].to_vec()
    };
    let need = bpl * planes * h;
    if body.len() < need {
        return Err(format!("pcx: body too short ({} < {})", body.len(), need));
    }

    // palette for 8-bit single-plane images lives in the last 769 bytes
    let mut palette = [[0u8; 3]; 256];
    if bpp == 8 && planes == 1 && data.len() > 769 && data[data.len() - 769] == 0x0C {
        for i in 0..256 {
            let o = data.len() - 768 + i * 3;
            palette[i] = [data[o], data[o + 1], data[o + 2]];
        }
    }

    let mut out = RgbaImage::new(w as u32, h as u32);
    for y in 0..h {
        let row = &body[y * bpl * planes..(y + 1) * bpl * planes];
        for x in 0..w {
            let px = match (bpp, planes) {
                (8, 1) => {
                    let idx = row[x] as usize;
                    let c = palette[idx];
                    [c[0], c[1], c[2], 255]
                }
                (8, 3) => [row[x], row[bpl + x], row[2 * bpl + x], 255],
                (1, 1) | (1, 2) | (1, 3) | (1, 4) => {
                    let byte = row[x / 8];
                    let bit = 7 - (x % 8);
                    let set = (byte >> bit) & 1 == 1;
                    let c = if planes >= 3 {
                        let g = row[bpl + x / 8];
                        let b = row[2 * bpl + x / 8];
                        let gb = (g >> bit) & 1;
                        let bb = (b >> bit) & 1;
                        [if set { 255 } else { 0 }, if gb == 1 { 255 } else { 0 }, if bb == 1 { 255 } else { 0 }, 255]
                    } else if set {
                        [255, 255, 255, 255]
                    } else {
                        [0, 0, 0, 255]
                    };
                    c
                }
                _ => return Err(format!("pcx: unsupported bpp={} planes={}", bpp, planes)),
            };
            out.put_pixel(x as u32, y as u32, image::Rgba(px));
        }
    }
    Ok(out)
}

/// DIB: a BMP without the 14-byte file header.
pub fn dib(data: &[u8]) -> Result<RgbaImage, String> {
    bmp_from_info(data, 0).ok_or_else(|| "dib: unsupported layout".into())
}

pub fn bmp_from_info(data: &[u8], hdr: usize) -> Option<RgbaImage> {
    if data.len() < hdr + 40 {
        return None;
    }
    let hdrsize = u32::from_le_bytes([data[hdr], data[hdr + 1], data[hdr + 2], data[hdr + 3]]) as usize;
    if hdrsize < 12 || hdrsize > 124 {
        return None;
    }
    let w = i32::from_le_bytes([data[hdr + 4], data[hdr + 5], data[hdr + 6], data[hdr + 7]]);
    let h = i32::from_le_bytes([data[hdr + 8], data[hdr + 9], data[hdr + 10], data[hdr + 11]]);
    let bitcount = u16::from_le_bytes([data[hdr + 14], data[hdr + 15]]) as usize;
    let compression = u32::from_le_bytes([data[hdr + 16], data[hdr + 17], data[hdr + 18], data[hdr + 19]]);
    if compression != 0 || w <= 0 || h == 0 {
        return None;
    }
    let top_down = h < 0;
    let hh = h.unsigned_abs() as usize;
    let ww = w as usize;

    let mut palette = [[0u8; 4]; 256];
    let mut pal_used = 0usize;
    if bitcount <= 8 {
        let clr_used = u32::from_le_bytes([data[hdr + 32], data[hdr + 33], data[hdr + 34], data[hdr + 35]]) as usize;
        pal_used = if clr_used == 0 { 1 << bitcount } else { clr_used.min(256) };
        let base = hdr + hdrsize;
        for i in 0..pal_used {
            let o = base + i * 4;
            if o + 3 >= data.len() {
                return None;
            }
            palette[i] = [data[o + 2], data[o + 1], data[o], 255];
        }
    }

    let row_bytes = ((bitcount * ww + 31) / 32) * 4;
    let pixel_base = hdr + hdrsize + pal_used * 4;
    if pixel_base + row_bytes * hh > data.len() {
        return None;
    }

    let mut out = RgbaImage::new(ww as u32, hh as u32);
    for y in 0..hh {
        let src_y = if top_down { y } else { hh - 1 - y };
        let row = &data[pixel_base + src_y * row_bytes..pixel_base + (src_y + 1) * row_bytes];
        for x in 0..ww {
            let px = match bitcount {
                32 => [row[x * 4 + 2], row[x * 4 + 1], row[x * 4], row[x * 4 + 3].max(255)],
                24 => [row[x * 3 + 2], row[x * 3 + 1], row[x * 3], 255],
                8 => {
                    let c = palette[row[x] as usize];
                    [c[0], c[1], c[2], 255]
                }
                1 => {
                    let byte = row[x / 8];
                    let bit = 7 - (x % 8);
                    let set = (byte >> bit) & 1 == 1;
                    if set { [255, 255, 255, 255] } else { [0, 0, 0, 255] }
                }
                _ => return None,
            };
            out.put_pixel(x as u32, y as u32, image::Rgba(px));
        }
    }
    Some(out)
}

// ---------- Photoshop PSD (8-bit, RGB or greyscale, raw or PackBits RLE) ----------

fn u16be(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}

fn u32be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn packbits_row(src: &[u8], out: &mut Vec<u8>, expected: usize) {
    let mut i = 0usize;
    while i < src.len() && out.len() < expected {
        let n = src[i] as i8;
        i += 1;
        if n >= 0 {
            let cnt = n as usize + 1;
            for _ in 0..cnt {
                if i < src.len() && out.len() < expected {
                    out.push(src[i]);
                    i += 1;
                }
            }
        } else if n != -128 {
            let cnt = (-(n as i32)) as usize + 1;
            if i < src.len() {
                let v = src[i];
                i += 1;
                for _ in 0..cnt {
                    if out.len() < expected {
                        out.push(v);
                    }
                }
            }
        }
    }
}

/// PSD: planar channels after three length-prefixed sections.
pub fn psd(data: &[u8]) -> Result<RgbaImage, String> {
    if data.len() < 26 || &data[0..4] != b"8BPS" {
        return Err("psd: bad signature".into());
    }
    if u16be(data, 4) != 1 {
        return Err("psd: unsupported version".into());
    }
    let channels = u16be(data, 12) as usize;
    let height = u32be(data, 14) as usize;
    let width = u32be(data, 18) as usize;
    let depth = u16be(data, 22);
    let mode = u16be(data, 24);

    if depth != 8 {
        return Err(format!("psd: only 8-bit supported (got {})", depth));
    }
    if mode != 3 && mode != 1 {
        return Err(format!("psd: only RGB/greyscale supported (mode {})", mode));
    }
    if width == 0 || height == 0 || channels == 0 {
        return Err("psd: bad dimensions".into());
    }

    let mut p = 26usize;
    for _ in 0..3 {
        if p + 4 > data.len() {
            return Err("psd: truncated section header".into());
        }
        let len = u32be(data, p) as usize;
        p += 4 + len;
        if p > data.len() {
            return Err("psd: truncated section".into());
        }
    }
    if p + 2 > data.len() {
        return Err("psd: no compression field".into());
    }
    let compression = u16be(data, p);
    p += 2;

    let row = width;
    let plane = row * height;
    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(channels);

    match compression {
        0 => {
            for c in 0..channels {
                let start = p + c * plane;
                if start + plane > data.len() {
                    return Err("psd: raw plane truncated".into());
                }
                planes.push(data[start..start + plane].to_vec());
            }
        }
        1 => {
            let mut counts = Vec::with_capacity(channels * height);
            for _ in 0..channels * height {
                if p + 2 > data.len() {
                    return Err("psd: RLE table truncated".into());
                }
                counts.push(u16be(data, p) as usize);
                p += 2;
            }
            for c in 0..channels {
                let mut plane_data = Vec::with_capacity(plane);
                for y in 0..height {
                    let n = counts[c * height + y];
                    if p + n > data.len() {
                        return Err("psd: RLE row truncated".into());
                    }
                    // each row decodes into its own buffer: "expected" is per row,
                    // not the running plane length, or rows after the first get skipped
                    let mut rowbuf: Vec<u8> = Vec::with_capacity(row);
                    packbits_row(&data[p..p + n], &mut rowbuf, row);
                    rowbuf.resize(row, 0);
                    plane_data.extend_from_slice(&rowbuf);
                    p += n;
                }
                if plane_data.len() < plane {
                    plane_data.resize(plane, 0);
                }
                planes.push(plane_data);
            }
        }
        other => return Err(format!("psd: unsupported compression {}", other)),
    }

    let mut out = RgbaImage::new(width as u32, height as u32);
    for y in 0..height {
        for x in 0..width {
            let idx = y * row + x;
            let px = match mode {
                1 => {
                    let g = planes[0][idx];
                    let a = if channels > 1 { planes[1][idx] } else { 255 };
                    [g, g, g, a]
                }
                _ => {
                    let r = planes[0][idx];
                    let g = if channels > 1 { planes[1][idx] } else { r };
                    let b = if channels > 2 { planes[2][idx] } else { r };
                    let a = if channels > 3 { planes[3][idx] } else { 255 };
                    [r, g, b, a]
                }
            };
            out.put_pixel(x as u32, y as u32, image::Rgba(px));
        }
    }
    Ok(out)
}

// ---------- Utah RLE (Spencer Thomas / ImageMagick dialect) ----------

const RLE_MAGIC: [u8; 2] = [0x52, 0xCC];
const OP_SKIP_LINES: u8 = 0x01;
const OP_SET_COLOR: u8 = 0x02;
const OP_SKIP_PIXELS: u8 = 0x03;
const OP_BYTE_DATA: u8 = 0x05;
const OP_RUN_DATA: u8 = 0x06;
const OP_EOF: u8 = 0x07;

fn i16le(b: &[u8], o: usize) -> i32 {
    i16::from_le_bytes([b[o], b[o + 1]]) as i32
}

pub fn utah_rle(data: &[u8]) -> Result<RgbaImage, String> {
    if data.len() < 4 || data[0..2] != RLE_MAGIC {
        return Err("rle: bad magic".into());
    }
    let mut p = 2usize;
    let need = |p: usize, n: usize| -> Result<(), String> {
        if p + n > data.len() {
            Err("rle: truncated".into())
        } else {
            Ok(())
        }
    };
    need(p, 8)?;
    let _page_x = i16le(data, p);
    let _page_y = i16le(data, p + 2);
    let cols = i16le(data, p + 4);
    let rows = i16le(data, p + 6);
    p += 8;
    if cols <= 0 || rows <= 0 || cols > 32767 || rows > 32767 {
        return Err("rle: bad dimensions".into());
    }
    let (cols, rows) = (cols as usize, rows as usize);

    need(p, 5)?;
    let flags = data[p];
    let planes = data[p + 1] as usize;
    let bpp = data[p + 2];
    let n_maps = data[p + 3] as usize;
    let map_len_exp = data[p + 4] as usize;
    p += 5;
    if bpp != 8 {
        return Err(format!("rle: only 8bpp supported (got {})", bpp));
    }
    if planes == 0 || planes == 2 || planes > 4 {
        return Err(format!("rle: unsupported plane count {}", planes));
    }

    // background: flags bit 0x02 means "none supplied" but still consumes a byte
    if flags & 0x02 != 0 {
        need(p, 1)?;
        p += 1;
    } else {
        need(p, planes)?;
        p += planes;
    }
    if planes % 2 == 0 {
        need(p, 1)?;
        p += 1;
    }
    if n_maps > 0 {
        let map_len = 1usize << map_len_exp;
        p += n_maps * map_len * 2; // one 16-bit entry per slot in this dialect
    }
    if flags & 0x08 != 0 {
        need(p, 2)?;
        let len = u16::from_le_bytes([data[p], data[p + 1]]) as usize;
        p += 2 + len + (len & 1);
    }
    if p >= data.len() {
        return Err("rle: no image data".into());
    }

    // buffer is bottom-up: emitted row y lands at row (rows-1-y)
    let mut buf = vec![0u8; cols * rows * planes];
    let mut x = 0usize;
    let mut y = 0usize;
    let mut plane = 0usize;

    loop {
        if p >= data.len() {
            break;
        }
        let opcode = data[p];
        p += 1;
        let long = opcode & 0x40 != 0;
        match opcode & 0x3F {
            OP_SKIP_LINES => {
                let n = if long {
                    // long form is a throwaway byte then a 16-bit operand
                    need(p, 3)?;
                    let v = i16le(data, p + 1);
                    p += 3;
                    v
                } else {
                    need(p, 1)?;
                    let v = data[p] as i32;
                    p += 1;
                    v
                };
                x = 0;
                y = (y as i32 + n).max(0) as usize;
            }
            OP_SET_COLOR => {
                need(p, 1)?;
                let v = data[p] as usize;
                p += 1;
                plane = if v == 255 { planes - 1 } else { v.min(planes - 1) };
                x = 0;
            }
            OP_SKIP_PIXELS => {
                let n = if long {
                    need(p, 3)?;
                    let v = i16le(data, p + 1);
                    p += 3;
                    v
                } else {
                    need(p, 1)?;
                    let v = data[p] as i32;
                    p += 1;
                    v
                };
                x = (x as i32 + n).max(0) as usize;
            }
            OP_BYTE_DATA => {
                let n = if long {
                    need(p, 3)?;
                    let v = i16le(data, p + 1);
                    p += 3;
                    v
                } else {
                    need(p, 1)?;
                    let v = data[p] as i32;
                    p += 1;
                    v
                };
                let count = (n + 1).max(1) as usize;
                need(p, count)?;
                // the stream is bottom-up: stream row y is buffer row y, flipped on output
                if y < rows {
                    for i in 0..count {
                        if x + i < cols {
                            let idx = (y * cols + x + i) * planes + plane;
                            if idx < buf.len() {
                                buf[idx] = data[p + i];
                            }
                        }
                    }
                }
                p += count;
                if count % 2 == 1 {
                    p += 1; // pad to even
                }
                x += count;
            }
            OP_RUN_DATA => {
                let n = if long {
                    need(p, 3)?;
                    let v = i16le(data, p + 1);
                    p += 3;
                    v
                } else {
                    need(p, 1)?;
                    let v = data[p] as i32;
                    p += 1;
                    v
                };
                need(p, 1)?;
                let val = data[p];
                p += 1;
                let count = (n + 1).max(1) as usize;
                if y < rows {
                    for i in 0..count {
                        if x + i < cols {
                            let idx = (y * cols + x + i) * planes + plane;
                            if idx < buf.len() {
                                buf[idx] = val;
                            }
                        }
                    }
                }
                x += count;
            }
            OP_EOF => break,
            other => return Err(format!("rle: unknown opcode 0x{:02X}", other)),
        }
    }

    let mut out = RgbaImage::new(cols as u32, rows as u32);
    for ry in 0..rows {
        let img_y = rows - 1 - ry;
        for cx in 0..cols {
            let o = (ry * cols + cx) * planes;
            let px = match planes {
                1 => {
                    let g = buf[o];
                    [g, g, g, 255]
                }
                _ => {
                    let a = if planes >= 4 { buf[o + 3] } else { 255 };
                    [buf[o], buf[o + 1], buf[o + 2], a]
                }
            };
            out.put_pixel(cx as u32, img_y as u32, image::Rgba(px));
        }
    }
    Ok(out)
}

/// DCX: 4-byte magic + 1024-byte offset table, then PCX pages. We show page 1.
pub fn dcx(data: &[u8]) -> Result<RgbaImage, String> {
    if data.len() < 4 + 1024 {
        return Err("dcx: too short".into());
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if magic != 0x3ADE68B1 {
        return Err("dcx: bad magic".into());
    }
    let mut off = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    if off >= data.len() {
        return Err("dcx: offset out of range".into());
    }
    // some writers store the page without a header; skip a headerless preamble
    if data[off] != 0x0A {
        off = 4 + 1024;
    }
    if off >= data.len() {
        return Err("dcx: no page data".into());
    }
    pcx(&data[off..])
}

#[cfg(test)]
mod tests {
#[cfg(windows)]
fn generate_emf(path: &std::path::Path, w: i32, h: i32) {
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    let display = [68u16, 73, 83, 80, 76, 65, 89, 0];
    let refdc = unsafe { CreateDCW(display.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null()) };
    assert!(!refdc.is_null(), "no reference DC");
    let wpath: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let bounds = RECT { left: 0, top: 0, right: w, bottom: h };
    let hemf = unsafe { CreateEnhMetaFileW(refdc, wpath.as_ptr(), &bounds, std::ptr::null()) };
    assert!(!hemf.is_null(), "CreateEnhMetaFileW failed, GetLastError={}", unsafe { GetLastError() });
    let hdc = hemf; // the enhanced-metafile handle is used as a DC while recording
    let red = unsafe { CreateSolidBrush(0x0000FFu32) }; // ColorRef: 0x00RRGGBB -> red
    let orig_brush = unsafe { SelectObject(hdc, red) };
    unsafe { Rectangle(hdc, 0, 0, w, h) };
    unsafe { SelectObject(hdc, orig_brush) }; // restore before close, else nothing is recorded
    let closed = unsafe { CloseEnhMetaFile(hdc) };
    assert!(!closed.is_null(), "CloseEnhMetaFile failed, GetLastError={}", unsafe { GetLastError() });
    unsafe { DeleteObject(red) };
    unsafe { DeleteDC(refdc) };
}

#[cfg(windows)]
#[test]
fn crosscheck_spec_wmf_two_readers() {
    // Same file, two independent implementations: ours (GDI playback) and .NET GDI+
    // (measured separately - it reported 0x0 and an all-white render). Fixture bytes are
    // the [MS-WMF] 3.2 worked example assembled at its documented offsets.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/spec_wmf.wmf");
    let img = super::metafile::load_wmf(&path).expect("loader");
    println!("our GDI render: {}x{}", img.width(), img.height());
    // The spec says: magenta cross-hatch brush, green dash-dot-dot pen, black text.
    // Measured here: hatch lines read magenta, gaps white, text black. Assert the hatch.
    let px = img.get_pixel(75, 35).0;
    assert_eq!((px[0], px[1], px[2]), (255, 0, 255), "centre pixel must be the spec's magenta hatch");
    for (x, y) in [(2u32, 2u32), (75, 35), (20, 20), (140, 60), (75, 5), (5, 35)] {
        if x < img.width() && y < img.height() {
            let px = img.get_pixel(x, y).0;
            println!("  ({},{}) = {},{},{}", x, y, px[0], px[1], px[2]);
        } else {
            println!("  ({},{}) = OUT OF BOUNDS", x, y);
        }
    }
    let sp = path.with_extension("ours.png");
    match img.save(&sp) { Ok(()) => println!("  saved {}", sp.display()), Err(e) => println!("  save failed: {}", e) }
}

#[cfg(windows)]
#[test]
fn diag_wmf_generation_shapes() {
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let display = [68u16, 73, 83, 80, 76, 65, 89, 0];
    let refdc = unsafe { CreateDCW(display.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null()) };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let red = 0x0000FFu32;

    let run = |name: &str, restore: bool, draw: bool| {
        let path = dir.join(format!("shape_{name}.wmf"));
        let wp = wide(path.to_str().unwrap());
        unsafe { SetLastError(0) };
        let hdc = unsafe { CreateMetaFileW(wp.as_ptr()) };
        let e_create = unsafe { GetLastError() };
        if hdc.is_null() { println!("  {name}: CreateMetaFileW null (err {e_create})"); return; }
        unsafe { SetLastError(0) };
        let mut orig: *mut std::ffi::c_void = std::ptr::null_mut();
        if draw {
            let brush = unsafe { CreateSolidBrush(red) };
            orig = unsafe { SelectObject(hdc, brush) };
            let r = unsafe { Rectangle(hdc, 0, 0, 200, 100) };
            if restore { unsafe { SelectObject(hdc, orig) }; }
            unsafe { DeleteObject(brush) };
            println!("  {name}: rectangle -> {}", r);
        }
        unsafe { SetLastError(0) };
        let d = unsafe { DeleteDC(hdc) };
        let e_del = unsafe { GetLastError() };
        let sz = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!("  {name}: DeleteDC -> {} (err {}), file {} bytes", d, e_del, sz);
    };

    println!("reference DC ok: {}", !refdc.is_null());
    run("restore_draw", true, true);
    run("no_restore_draw", false, true);
    run("empty", true, false);
    unsafe { DeleteDC(refdc) };
}

#[cfg(windows)]
#[test]
fn diag_enum_enh_call_shapes() {
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    unsafe extern "system" fn cb(hdc: HDC, table: *const HANDLETABLE, rec: *const ENHMETARECORD, handles: i32, param: isize) -> i32 {
        let _ = (hdc, table, rec, handles, param);
        LAST_CALL.store(1, std::sync::atomic::Ordering::SeqCst);
        1
    }
    static LAST_CALL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

    let display = [68u16, 73, 83, 80, 76, 65, 89, 0];
    let refdc = unsafe { CreateDCW(display.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null()) };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rt_emf.emf");
    let wpath: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    if !path.exists() { println!("(no {} yet - run the roundtrip test first)", path.display()); return; }
    let h = unsafe { GetEnhMetaFileW(wpath.as_ptr()) };
    assert!(!h.is_null(), "no handle");

    let memdc = unsafe { CreateCompatibleDC(refdc) };

    // 1. memory DC, NULL callback (what the docs say plays the whole file)
    let r1 = unsafe { EnumEnhMetaFile(memdc, h, None, std::ptr::null(), std::ptr::null()) };
    let e1 = unsafe { GetLastError() };
    // 2. memory DC, REAL callback
    LAST_CALL.store(0, std::sync::atomic::Ordering::SeqCst);
    let r2 = unsafe { EnumEnhMetaFile(memdc, h, Some(cb), std::ptr::null_mut(), std::ptr::null()) };
    let e2 = unsafe { GetLastError() };
    let seen = LAST_CALL.load(std::sync::atomic::Ordering::SeqCst);
    // 3. display DC, NULL callback
    let r3 = unsafe { EnumEnhMetaFile(refdc, h, None, std::ptr::null(), std::ptr::null()) };
    let e3 = unsafe { GetLastError() };
    // 4. PlayMetaFile on the enhanced handle
    let r4 = unsafe { PlayMetaFile(memdc, h) };
    let e4 = unsafe { GetLastError() };

    println!("1 memdc+NULL : -> {} (err {})", r1, e1);
    println!("2 memdc+REAL : -> {} (err {}), callback fired={}", r2, e2, seen);
    println!("3 display+NULL: -> {} (err {})", r3, e3);
    println!("4 PlayMetaFile: -> {} (err {})", r4, e4);

    unsafe { DeleteDC(memdc); DeleteDC(refdc); DeleteEnhMetaFile(h); };
}

#[cfg(windows)]
#[test]
fn metafiles_verified_against_independent_readers() {
    // What is actually verified, and how:
    //
    // EMF — writer: GDI (CreateEnhMetaFileW + PlayMetaFile of a red rect).
    //       reader 1: our loader (GDI playback via PlayEnhMetaFile).
    //       reader 2: .NET System.Drawing GDI+ (independent implementation), measured
    //       out-of-band: centre pixel 255,0,0 — agrees with reader 1.
    //
    // WMF — writer: ours, built strictly from [MS-WMF] section 3.2 field annotations
    //       (header/pen/brush/select/rectangle/textout/eof). GDI's own CreateMetaFileW
    //       produces a 0-byte file on this machine (DeleteDC -> 0, GetLastError=6, even
    //       with no drawing at all), so it could not serve as the writer here.
    //       reader: our loader. .NET GDI+ reports 0x0 for a Type-1 memory WMF (no
    //       bounds to size from), so it is not a usable WMF oracle.
    //       Expected content per the spec: magenta cross-hatch fill, green
    //       dash-dot-dot pen, black text — measured centre is magenta.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");

    // EMF: write with GDI, read back with our loader, assert the colour we drew.
    let emf = dir.join("rt_emf_verify.emf");
    generate_emf(&emf, 200, 100);
    let img = super::metafile::load_emf(&emf).expect("emf loader");
    println!("emf: {}x{}", img.width(), img.height());
    let px = img.get_pixel(img.width() / 2, img.height() / 2).0;
    assert_eq!((px[0], px[1], px[2]), (255, 0, 0), "EMF centre must be the red we drew");

    // WMF: spec-built fixture, assert the spec's own magenta hatch.
    let wmf = dir.join("spec_wmf.wmf");
    let img = super::metafile::load_wmf(&wmf).expect("wmf loader");
    println!("wmf: {}x{}", img.width(), img.height());
    let px = img.get_pixel(75, 35).0;
    assert_eq!((px[0], px[1], px[2]), (255, 0, 255), "WMF centre must be the spec's magenta hatch");
}

    use super::*;

    #[test]
    fn rle_runs_and_literals() {
        let d = vec![0xC3, 0xAA, 0x11, 0xC1, 0x22];
        assert_eq!(rle_decode(&d, 0).unwrap(), vec![0xAA, 0xAA, 0xAA, 0x11, 0x22]);
    }

    #[test]
    fn rejects_bad_magic() {
        assert!(pcx(&[0u8; 256]).is_err());
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)
    }

    fn px(img: &image::DynamicImage, x: u32, y: u32) -> [u8; 4] {
        use image::GenericImageView;
        let p = img.get_pixel(x, y);
        [p[0], p[1], p[2], p[3]]
    }

    #[test]
    fn legacy_formats_agree_on_known_pixels() {
        // 4x2 gradient: R=x*40, G=y*60, B=200
        let expect = [[0u8, 0, 200, 255], [40, 0, 200, 255], [0, 60, 200, 255]];
        for name in ["rgb24.pcx", "rgb24.dib", "multi.dcx"] {
            let img = load_any(&fixture(name)).unwrap_or_else(|e| panic!("{}: {}", name, e));
            assert_eq!(img.width(), 4, "{}", name);
            assert_eq!(img.height(), 2, "{}", name);
            assert_eq!(px(&img, 0, 0), expect[0], "{} at 0,0", name);
            assert_eq!(px(&img, 1, 0), expect[1], "{} at 1,0", name);
            assert_eq!(px(&img, 0, 1), expect[2], "{} at 0,1", name);
        }
    }

    #[test]
    fn decodes_files_written_by_pillow() {
        // pil.pcx / pil.dib are produced by Pillow, not by our generator:
        // this checks against a foreign encoder rather than our own assumptions.
        for name in ["pil.pcx", "pil.dib"] {
            let img = load_any(&fixture(name)).unwrap_or_else(|e| panic!("{}: {}", name, e));
            assert_eq!(img.width(), 4, "{}", name);
            assert_eq!(img.height(), 2, "{}", name);
            assert_eq!(px(&img, 0, 0), [0, 0, 200, 255], "{} 0,0", name);
            assert_eq!(px(&img, 1, 0), [40, 0, 200, 255], "{} 1,0", name);
            assert_eq!(px(&img, 0, 1), [0, 60, 200, 255], "{} 0,1", name);
        }
    }

    /// Build a Utah RLE stream the way the format's grammar allows, so the
    /// long-operand and RUN_DATA paths get exercised without needing a writer.
    fn build_rle(w: u16, h: u16, planes: u8, rows: &[Vec<u8>]) -> Vec<u8> {
        let mut o: Vec<u8> = vec![0x52, 0xCC];
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&w.to_le_bytes());
        o.extend_from_slice(&h.to_le_bytes());
        o.push(0x02); // no background supplied
        o.push(planes);
        o.push(8);
        o.push(0); // colormaps
        o.push(0); // map length
        o.push(0); // dummy byte for flags & 0x02
        if planes % 2 == 0 {
            o.push(0); // even plane count padding
        }
        for (i, row) in rows.iter().enumerate() {
            // rows[] is grouped row-major: all planes of a stream row, then next row
            let (plane, data) = ((i % planes as usize) as u8, row);
            o.extend_from_slice(&[0x02, plane]);
            if data.iter().all(|b| *b == data[0]) {
                // RUN_DATA
                if w > 256 {
                    o.extend_from_slice(&[0x40 | 0x06, 0x00]);
                    o.extend_from_slice(&(w as i16 - 1).to_le_bytes());
                } else {
                    o.extend_from_slice(&[0x06, (w - 1) as u8]);
                }
                o.push(data[0]);
            } else {
                if w > 256 {
                    o.extend_from_slice(&[0x40 | 0x05, 0x00]);
                    o.extend_from_slice(&(w as i16 - 1).to_le_bytes());
                } else {
                    o.extend_from_slice(&[0x05, (w - 1) as u8]);
                }
                o.extend_from_slice(data);
                if w % 2 == 1 {
                    o.push(0);
                }
            }
            // advance to the next line only after every plane of this row
            if (i % planes as usize) == planes as usize - 1 {
                o.extend_from_slice(&[0x01, 1]);
            }
        }
        o.push(0x07); // EOF
        o
    }

    #[test]
    fn utah_rle_literal_rows() {
        // 4x2, plane-major: R=[0,40,80,120, 0,40,80,120] etc, stored bottom-up
        // stream is bottom-up: emit image row 1 first, then row 0
        let mut ordered: Vec<Vec<u8>> = Vec::new();
        for y in [1u8, 0u8] {
            for p in 0..3u8 {
                ordered.push((0..4).map(|x| match p {
                    0 => x * 40,
                    1 => y * 60,
                    _ => 200,
                }).collect::<Vec<u8>>());
            }
        }
        let data = build_rle(4, 2, 3, &ordered);
        let img = utah_rle(&data).expect("decode");
        assert_eq!((img.width(), img.height()), (4, 2));
        // first emitted row lands at the bottom
        assert_eq!(img.get_pixel(0, 1).0, [0, 60, 200, 255]);
        assert_eq!(img.get_pixel(1, 1).0, [40, 60, 200, 255]);
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 200, 255]);
    }

    #[test]
    fn utah_rle_long_operands_and_runs() {
        // 300 wide forces the 16-bit operand form; uniform rows take RUN_DATA
        let w = 300u16;
        let mut ordered: Vec<Vec<u8>> = Vec::new();
        ordered.push(vec![7u8; w as usize]);           // plane 0, uniform -> RUN_DATA long
        ordered.push((0..w).map(|x| (x * 3) as u8).collect()); // plane 1, literal long
        ordered.push(vec![99u8; w as usize]);          // plane 2, uniform
        let data = build_rle(w, 1, 3, &ordered);
        let img = utah_rle(&data).expect("decode long form");
        assert_eq!(img.width(), 300);
        assert_eq!(img.get_pixel(0, 0).0, [7, 0, 99, 255]);
        assert_eq!(img.get_pixel(10, 0).0, [7, 30, 99, 255]);
        assert_eq!(img.get_pixel(299, 0).0, [7, 129, 99, 255]);
    }

    #[test]
    fn utah_rle_matches_imagemagick_fixture() {
        // utah.rle was encoded by tests/make_rle.py; ImageMagick decodes it to these values
        let img = load_any(&fixture("utah.rle")).expect("utah.rle");
        assert_eq!((img.width(), img.height()), (4, 2));
        assert_eq!(px(&img, 0, 0), [0, 0, 200, 255]);
        assert_eq!(px(&img, 1, 0), [40, 0, 200, 255]);
        assert_eq!(px(&img, 0, 1), [0, 60, 200, 255]);
    }

    #[test]
    fn psd_raw_matches_psd_rle() {
        let raw = load_any(&fixture("raw.psd")).expect("raw.psd");
        let rle = load_any(&fixture("rle.psd")).expect("rle.psd");
        assert_eq!((raw.width(), raw.height()), (3, 2));
        for y in 0..2 {
            for x in 0..3 {
                assert_eq!(px(&raw, x, y), px(&rle, x, y), "pixel {},{}", x, y);
            }
        }
        assert_eq!(px(&rle, 0, 1), [0, 60, 200, 255]);
    }
}
