// RAW support: camera raw files are containers (TIFF for CR2/NEF/ARW/DNG/ORF/RW2,
// ISO-BMFF boxes for CR3) holding sensor data that needs demosaicing, plus a JPEG
// preview the camera generated for its own screen. A browser only needs that preview:
// we locate the largest embedded JPEG stream and decode it. No demosaicing, no
// third-party RAW library, no ACD Systems code.

/// Extensions routed here. Kept in one place so the file lists cannot drift apart.
pub const EXTS: &[&str] = &[
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "dng", "orf", "rw2", "raf",
    "pef", "srw", "mrw", "3fr", "erf", "mef", "mos", "x3f", "raw",
];


/// dcraw is the reference decoder photographers already trust. If a dcraw.exe sits
/// next to the app (or on PATH) we use it - full quality, every format it knows.
/// Without it we stay self-contained: rawler first, embedded preview as last resort.
pub fn find_dcraw() -> Option<std::path::PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("dcraw.exe");
            if p.is_file() { return Some(p); }
        }
    }
    if let Ok(paths) = std::env::var("PATH") {
        for d in paths.split(';') {
            if d.is_empty() { continue; }
            let p = std::path::Path::new(d).join("dcraw.exe");
            if p.is_file() { return Some(p); }
        }
    }
    None
}

/// dcraw is a console program; a console program started from the GUI would open a window of
/// its own for as long as the decode runs.
#[cfg(windows)]
fn no_console_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_console_window(_cmd: &mut std::process::Command) {}

fn via_dcraw(dcraw: &std::path::Path, file: &std::path::Path) -> Result<image::DynamicImage, String> {
    // -c to stdout, -T TIFF (16 bit where the camera has it), -w camera white balance,
    // -q 3 best interpolation. Same flags people use by hand.
    let mut cmd = std::process::Command::new(dcraw);
    cmd.arg("-c").arg("-T").arg("-w").arg("-q").arg("3").arg(file);
    no_console_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("dcraw: {e}"))?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr);
        return Err(format!("dcraw exited {:?}: {}", out.status.code(), msg.trim()));
    }
    image::load_from_memory(&out.stdout).map_err(|e| format!("dcraw output: {e}"))
}

/// Mean luma of an image, sampled (every 7th pixel) so a 36 MP frame is cheap.
fn mean_luma(img: &image::DynamicImage) -> f64 {
    let small = img.resize(64, 64, image::imageops::FilterType::Triangle);
    let buf = small.to_rgb8();
    if buf.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for px in buf.pixels() {
        sum += 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64;
        n += 1;
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// rawler hands back linear-ish data, which reads several stops dark next to the
/// JPEG the camera would have produced. Match the camera preview's brightness with a
/// gamma curve so the photograph looks like the photograph.
fn match_camera_exposure(img: image::DynamicImage, target: f64) -> image::DynamicImage {
    let current = mean_luma(&img);
    if current < 4.0 || target < 4.0 {
        return img;
    }
    // mean after a gamma g is roughly 255 * (current/255)^g; solve for the target
    let g = ((target / 255.0).clamp(0.001, 0.999)).ln()
        / ((current / 255.0).clamp(0.001, 0.999)).ln();
    let g = g.clamp(0.45, 2.6);
    if (g - 1.0).abs() < 0.02 {
        return img;
    }
    let mut lut = [0u8; 256];
    for (v, slot) in lut.iter_mut().enumerate() {
        let x = v as f64 / 255.0;
        *slot = (255.0 * x.powf(g)).round().clamp(0.0, 255.0) as u8;
    }
    let mut out = img.to_rgb8();
    for px in out.pixels_mut() {
        px[0] = lut[px[0] as usize];
        px[1] = lut[px[1] as usize];
        px[2] = lut[px[2] as usize];
    }
    image::DynamicImage::ImageRgb8(out)
}

/// Brightness reference from the camera's own preview (cheap: the smallest JPEG).
fn camera_reference(bytes: &[u8]) -> Option<f64> {
    let mut smallest: Option<(usize, image::DynamicImage)> = None;
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            if let Some(end) = find_eoi(bytes, i) {
                let slice = &bytes[i..end];
                if slice.len() < 400_000 {
                    if let Ok(img) = image::load_from_memory(slice) {
                        let area = img.width() as usize * img.height() as usize;
                        if smallest.as_ref().map(|(a, _)| area < *a).unwrap_or(true) {
                            smallest = Some((area, img));
                        }
                    }
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    smallest.map(|(_, img)| mean_luma(&img))
}

/// Full quality: dcraw when installed, else rawler, else the embedded preview. Falls back to the embedded preview when
/// the format is not supported or development fails - better a picture than an error.
pub fn load(path: &std::path::Path, bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let mut why = String::new();
    if let Some(dcraw) = find_dcraw() {
        match via_dcraw(&dcraw, path) {
            Ok(img) => return Ok(img),
            Err(e) => why = e,
        }
    }
    match rawler::analyze::raw_to_srgb(path, &rawler::decoders::RawDecodeParams::default()) {
        Ok(img) => {
            // develop is linear-ish; match the camera's own preview brightness
            let target = camera_reference(bytes).unwrap_or(128.0);
            Ok(match_camera_exposure(img, target))
        }
        Err(e) => preview(bytes).map_err(|p| {
            if why.is_empty() { format!("raw develop failed: {e}; {p}") }
            else { format!("raw develop failed: {e} / {why}; {p}") }
        }),
    }
}

/// Fast path for thumbnails: the camera's own JPEG preview, no demosaicing.
pub fn thumbnail(path: &std::path::Path) -> Result<image::DynamicImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    preview(&bytes)
}

/// Largest JPEG stream embedded in the container.
pub fn preview(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let mut best: Option<image::DynamicImage> = None;
    let mut best_area = 0usize;
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        // JPEG start of image, immediately followed by another marker
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            if let Some(end) = find_eoi(bytes, i) {
                if let Ok(img) = image::load_from_memory(&bytes[i..end]) {
                    let area = img.width() as usize * img.height() as usize;
                    if area > best_area {
                        best_area = area;
                        best = Some(img);
                    }
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    best.ok_or_else(|| "no embedded JPEG preview found in this RAW file".to_string())
}

/// Offset just past the first end-of-image marker at or after the start offset.
/// Entropy-coded data stuffs 0xFF as 0xFF 0x00, so a real 0xFF 0xD9 only occurs
/// at a segment boundary - a plain scan is enough here.
fn find_eoi(bytes: &[u8], from: usize) -> Option<usize> {
    let mut j = from + 2;
    while j + 1 < bytes.len() {
        if bytes[j] == 0xFF && bytes[j + 1] == 0xD9 {
            return Some(j + 2);
        }
        j += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};

    fn jpeg(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let mut img = RgbImage::new(w, h);
        for p in img.pixels_mut() {
            *p = image::Rgb([shade, 128, 64]);
        }
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Jpeg)
            .unwrap();
        out
    }

    /// A RAW is mostly not-JPEG; the preview sits somewhere inside. The parser must
    /// ignore the small thumbnail and pick the big preview.
    #[test]
    fn picks_the_largest_preview() {
        let mut file = vec![0u8; 512];
        file.extend_from_slice(b"II*\0rawcontainerheader");
        let small = jpeg(16, 12, 10);
        let big = jpeg(120, 90, 200);
        file.extend_from_slice(&small);
        file.extend_from_slice(&[0u8; 300]);
        file.extend_from_slice(&big);
        file.extend_from_slice(&[0u8; 128]);

        let img = preview(&file).expect("preview");
        assert_eq!((img.width(), img.height()), (120, 90));
    }

    #[test]
    fn reports_missing_preview() {
        let file = vec![7u8; 4000];
        assert!(preview(&file).is_err());
    }

    #[test]
    fn extension_list_covers_major_brands() {
        for e in ["cr2", "cr3", "nef", "arw", "dng", "orf", "rw2", "raf", "pef"] {
            assert!(EXTS.contains(&e), "{} missing", e);
        }
    }
}
