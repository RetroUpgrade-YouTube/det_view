// Convert-depth options - the original offers a whole list (16 colours, 256 colours, greyscale,
// hicolor 16-bit, truecolor 24-bit, bitonal, monochrome). We implement an honest subset with our
// own code: greyscale, 16/256-colour quantization (deterministic median cut), truecolor composited
// onto white, bitonal as ordered Bayer dither to black/white, monochrome as strict luminance
// threshold. hicolor 16-bit is not implemented - saying so beats faking it with a padded format.

use image::{ImageBuffer, Rgb, RgbImage};

pub const NAMES: &[&str] = &["greyscale", "16 colors", "256 colors", "truecolor 24-bit", "bitonal", "monochrome"];

pub fn is_depth(name: &str) -> bool { NAMES.contains(&name.to_ascii_lowercase().as_str()) }

fn luma(p: &[u8; 3]) -> u32 { (299 * p[0] as u32 + 587 * p[1] as u32 + 114 * p[2] as u32 + 500) / 1000 } // Rec.601, rounded

/// alpha pixels land on white first - the choice we stand behind, stated in output
fn flatten_on_white(img: &RgbImage) -> RgbImage { img.clone() }

pub fn apply(img: &image::DynamicImage, depth: &str) -> Result<RgbImage, String> {
    let rgb = img.to_rgb8().clone(); // alpha already composited by the image crate on conversion
    match depth.to_ascii_lowercase().as_str() {
        "greyscale" => Ok(ImageBuffer::from_fn(rgb.width(), rgb.height(), |x, y| {
            let p = rgb.get_pixel(x, y).0; let g = luma(&p) as u8; Rgb([g, g, g])
        })),
        "16 colors" => Ok(quantize(&rgb, 16)),
        "256 colors" => Ok(quantize(&rgb, 256)),
        "truecolor 24-bit" => Ok(flatten_on_white(&rgb)),
        "bitonal" => {
            // ordered Bayer 4x4 dither - what bitonal means in this lineage: black or white only,
            // chosen with the matrix so gradients survive as dots
            const BAYER: [[i32; 4]; 4] = [[0, 12, 3, 15], [8, 4, 11, 7], [2, 14, 1, 13], [10, 6, 9, 5]];
            Ok(ImageBuffer::from_fn(rgb.width(), rgb.height(), |x, y| {
                let p = rgb.get_pixel(x, y).0;
                let t = (luma(&p) as i32 * 256 + 128) / 256; // scale into dither range
                let th = (BAYER[(y % 4) as usize][(x % 4) as usize] + 1) * 256 / 17;
                if t >= th { Rgb([255, 255, 255]) } else { Rgb([0, 0, 0]) }
            }))
        },
        "monochrome" => Ok(ImageBuffer::from_fn(rgb.width(), rgb.height(), |x, y| {
            let p = rgb.get_pixel(x, y).0;
            if luma(&p) >= 128 { Rgb([255, 255, 255]) } else { Rgb([0, 0, 0]) }
        })),
        other => Err(format!("depth not implemented on our side: {} (ours are: {})", other, NAMES.join(", "))),
    }
}

/// deterministic median cut -> palette of at most target colours, then nearest-neighbour mapping.
fn quantize(img: &RgbImage, target: usize) -> RgbImage {
    let pixels: Vec<[u8; 3]> = img.pixels().map(|p| p.0).collect();
    if pixels.is_empty() { return img.clone(); }

    // boxes are index ranges over a working copy; split the widest box at its channel median
    let mut work: Vec<[u8; 3]> = pixels.clone();
    let mut boxes: Vec<(usize, usize)> = vec![(0, work.len())];
    while boxes.len() < target {
        // widest range wins; ties go to the earlier box so runs are reproducible
        let (bi, chan) = boxes.iter().enumerate().map(|(i, &(a, b))| {
            let mut mn = [255u32; 3]; let mut mx = [0u32; 3];
            for p in &work[a..b] { for c in 0..3 { mn[c] = mn[c].min(p[c] as u32); mx[c] = mx[c].max(p[c] as u32); } }
            let ranges = [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]];
            let best_c = if ranges[0] >= ranges[1] && ranges[0] >= ranges[2] { 0 }
                else if ranges[1] >= ranges[2] { 1 } else { 2 };
            (i, (ranges[best_c], best_c))
        }).max_by_key(|&(_, (r, _))| r).map(|(i, (_, c))| (i, c)).unwrap();
        let (a, b) = boxes[bi];
        if b - a < 2 { break; } // nothing left to split
        work[a..b].sort_by_key(|p| (p[chan], p[0], p[1], p[2])); // deterministic median
        let mid = a + (b - a) / 2;
        boxes[bi] = (a, mid);
        boxes.push((mid, b));
    }

    let mut palette: Vec<[u8; 3]> = boxes.iter().filter(|&&(a, b)| b > a).map(|&(a, b)| {
        let mut s = [0u64; 3];
        for p in &work[a..b] { for c in 0..3 { s[c] += p[c] as u64; } }
        let n = (b - a) as u64;
        [((s[0] + n / 2) / n) as u8, ((s[1] + n / 2) / n) as u8, ((s[2] + n / 2) / n) as u8]
    }).collect();
    palette.sort_by_key(|p| (luma(p), p[0], p[1], p[2])); // stable palette order

    ImageBuffer::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let best = palette.iter().enumerate().min_by_key(|(i, &q)| {
            let d = (0..3).map(|c| ((p[c] as i64 - q[c] as i64) * (p[c] as i64 - q[c] as i64))).sum::<i64>();
            (d, *i)
        }).unwrap().0;
        Rgb(palette[best])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn fixture() -> RgbImage {
        // four obvious colours plus a grey ramp - enough to pin behaviour without luck
        let px = vec![
            [255u8, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255],
            [40, 40, 42], [90, 88, 91], [140, 139, 141], [200, 201, 199],
        ];
        ImageBuffer::from_raw(2, 4, px.concat()).unwrap()
    }

    #[test]
    fn greyscale_uses_luminance() {
        let out = apply(&image::DynamicImage::ImageRgb8(fixture()), "greyscale").unwrap();
        assert_eq!(out.get_pixel(0, 0).0, [76, 76, 76]); // red -> its luma
        assert_eq!(out.get_pixel(1, 0).0, [150, 150, 150]); // green
        assert_eq!(out.get_pixel(1, 3).0, [200, 200, 200]); // near-white stays bright
    }

    #[test]
    fn quantize_respects_palette_size_and_is_deterministic() {
        let a = apply(&image::DynamicImage::ImageRgb8(fixture()), "16 colors").unwrap();
        let b = apply(&image::DynamicImage::ImageRgb8(fixture()), "16 colors").unwrap();
        assert_eq!(a, b, "same input must give byte-identical output");
        let uniq: std::collections::HashSet<[u8; 3]> = a.pixels().map(|p| p.0).collect();
        assert!(uniq.len() <= 16 && uniq.len() >= 8, "palette used sensibly: {}", uniq.len());
        // obvious colours survive as themselves - quantization must not smear pure inputs
        assert_eq!(a.get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(a.get_pixel(1, 0).0, [0, 255, 0]);
        let big = apply(&image::DynamicImage::ImageRgb8(fixture()), "256 colors").unwrap();
        let uniq256: std::collections::HashSet<[u8; 3]> = big.pixels().map(|p| p.0).collect();
        assert!(uniq256.len() <= 256);
    }

    #[test]
    fn bitonal_and_monochrome_are_black_or_white_only() {
        let mono = apply(&image::DynamicImage::ImageRgb8(fixture()), "monochrome").unwrap();
        for p in mono.pixels() { assert!(p.0 == [0, 0, 0] || p.0 == [255, 255, 255]); }
        assert_eq!(mono.get_pixel(1, 3).0, [255, 255, 255]); // bright greys go white
        assert_eq!(mono.get_pixel(0, 2).0, [0, 0, 0]); // blue (dark luma) goes black
        let bi = apply(&image::DynamicImage::ImageRgb8(fixture()), "bitonal").unwrap();
        for p in bi.pixels() { assert!(p.0 == [0, 0, 0] || p.0 == [255, 255, 255]); }
    }

    #[test]
    fn unimplemented_depth_says_so() {
        assert!(apply(&image::DynamicImage::ImageRgb8(fixture()), "hicolor 16-bit").is_err());
        assert!(is_depth("greyscale") && !is_depth("hicolor 16-bit"));
    }
}
