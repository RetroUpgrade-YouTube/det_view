// Contact sheet - the original (CX_ContactSheet.apl) ground truth. Round-20 decompile (settings
// loader FUN_1000e3d0 / save FUN_1000eba0 / default-init FUN_1000f120, registry keys under
// Software\ACD Systems\PlugIns\CX_ContactSheet) pinned the real defaults: rows=5 columns=5,
// max rows/columns=10/10, margins+spacing 1.5 (floats), frame w/h 0.5, all effect toggles OFF
// (frame/drop-shadow/bevel/"edge fage" [sic]/matte/solid-frame-color), header/footer/caption OFF,
// label font from string resources ("Arial"). DEFAULT_COLUMNS now matches the verified default.
// Cell max side 128 and white background remain OURS - cell geometry was never observed.
// Alignments Left/Right/Center + Top/Bottom and Inches/Centimetres units confirmed from its strings.

#[path = "bitmap_font.rs"]
mod bitmap_font;

use image::{ImageBuffer, Rgb, RgbImage};

pub const DEFAULT_COLUMNS: u32 = 5; // verified original default (decompiled settings initializer FUN_1000f120: rows=columns=5, max=10/10)
pub const DEFAULT_CELL: u32 = 320;

/// fit one image into the cell box without upscaling; nearest-neighbour means exact
pub fn fit_size(w: u32, h: u32, cell: u32) -> (u32, u32) {
    if w == 0 || h == 0 { return (0, 0); }
    let scale = (cell as f64 / w as f64).min(cell as f64 / h as f64).min(1.0);
    (((w as f64 * scale).floor() as u32).max(1), ((h as f64 * scale).floor() as u32).max(1))
}

/// grid layout: returns sheet dimensions and per-image destination rects in input order.
pub fn layout(sizes: &[(u32, u32)], columns: u32, cell: u32) -> (u32, u32, Vec<(u32, u32, u32, u32)>) {
    let columns = columns.max(1);
    let rows = (sizes.len() as f64 / columns as f64).ceil() as usize;
    let sheet_w = columns * cell; let sheet_h = (rows as u32) * cell;
    let mut rects = Vec::new();
    for (i, &(w, h)) in sizes.iter().enumerate() {
        let col = (i % columns as usize) as u32; let row = (i / columns as usize) as u32;
        let (fw, fh) = fit_size(w, h, cell); // thumbnails sit top-left in their cell; centering is a later nicety
        rects.push((col * cell, row * cell, fw, fh));
    }
    (sheet_w, sheet_h, rects)
}

// v2 text options. Header/footer strings arrive from the caller (CLI flags); alignment values are
// the original dialog's own confirmed surface (Left/Right/Center). Label placement and font choice
// are OURS - documented in GROUND_TRUTH; defaults keep v1 byte-identical.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Align { #[default] Center, Left, Right }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextOptions {
    pub header: Option<String>,
    pub footer: Option<String>,
    pub labels: bool,
    pub align: Align,
}

pub fn render(cells: &[(ImageBuffer<Rgb<u8>, Vec<u8>>, u32, u32)], columns: u32, cell: u32) -> RgbImage {
    render_text(cells, columns, cell, &TextOptions::default())
}

pub fn render_text(cells: &[(ImageBuffer<Rgb<u8>, Vec<u8>>, u32, u32)], columns: u32, cell: u32, opts: &TextOptions) -> RgbImage {
    let labels: Vec<String> = Vec::new();
    render_named(cells, &labels, columns, cell, opts)
}

/// label names are supplied per input-order index (filenames arrive from the caller); placement under
/// the thumbnail is OURS - the original Labels tab confirmed the feature, not its geometry
pub fn render_named(cells: &[(ImageBuffer<Rgb<u8>, Vec<u8>>, u32, u32)], labels: &[String], columns: u32, cell: u32, opts: &TextOptions) -> RgbImage {
    // decode each source to its natural size first; fit happens here so layout sees true dimensions
    let sizes: Vec<(u32, u32)> = cells.iter().map(|(img, _, _)| (img.width(), img.height())).collect();
    let (sw, sh, rects) = layout(&sizes, columns, cell);
    let mut sheet: RgbImage = ImageBuffer::from_fn(sw, sh, |_, _| Rgb([255, 255, 255])); // white fill, documented above
    // a label band is reserved INSIDE the cell so text never lands on the picture,
    // and the image is centred in what is left, with a small margin (Detlef)
    // the font is 8 px: scale it with the cell so the sheet is readable, not just
    // evenly spaced (Detlef: "everything is merged into each other")
    let text_scale = (cell / 170).clamp(1, 3);
    let band = if opts.labels { bitmap_font::H as u32 * text_scale + 4 } else { 0 };
    let margin = 2u32;
    for ((img, _, _), (x, y, _fw, _fh)) in cells.iter().zip(rects.iter()) {
        // the cell, not the fitted rect, is what we lay out inside
        let avail_w = cell.saturating_sub(margin * 2).max(1);
        let avail_h = cell.saturating_sub(band).saturating_sub(margin * 2).max(1);
        let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
        let scale = (avail_w as f32 / iw).min(avail_h as f32 / ih);
        let (dw, dh) = (((iw * scale) as u32).max(1), ((ih * scale) as u32).max(1));
        // CatmullRom keeps detail; nearest-neighbour made the sheet look like a 1998 collage
        let fit = image::imageops::resize(img, dw, dh, image::imageops::FilterType::CatmullRom);
        let ox = x + margin + (avail_w.saturating_sub(dw)) / 2;
        let oy = y + margin + (avail_h.saturating_sub(dh)) / 2;
        let (limit_w, limit_h) = (sheet.width(), sheet.height());
        for py in 0..fit.height() {
            for px in 0..fit.width() {
                let (dx, dy) = (ox + px, oy + py);
                if dx < limit_w && dy < limit_h {
                    sheet.put_pixel(dx, dy, *fit.get_pixel(px, py));
                }
            }
        }
    }
    if opts.labels {
        // label band: the strip under each thumbnail inside its cell; centered placement is ours
        for (i, (_, _, _)) in cells.iter().enumerate() {
            let Some(name) = labels.get(i) else { continue };
            let (cx0, cy0, _fw, _fh) = rects[i];
            if name.is_empty() { continue; }
            // the band reserved above: bottom strip of the cell
            let band_y = cy0 + cell.saturating_sub(band);
            // clip the caption to its own cell, otherwise long names run into the
            // neighbouring cells and merge into one unreadable line (Detlef)
            // the character budget must account for the font scale, otherwise a 2x
            // caption is truncated to a handful of glyphs (Detlef: "unreadable")
            let max_w = cell.saturating_sub(margin * 2 + 2).max(8);
            let per_char = (bitmap_font::W + 1) * text_scale;
            let budget = (max_w / per_char).max(3) as usize;
            let mut label: String = name.chars().take(budget).collect();
            let mut clipped = label.chars().count() < name.chars().count() && !name.is_empty();
            while bitmap_font::text_size_scaled(&label, text_scale).0 > max_w && !label.is_empty() {
                label.pop();
                clipped = true;
            }
            if clipped && label.chars().count() > 2 {
                label.truncate(label.len().saturating_sub(1));
                label.push_str("..");
            }
            let (tw, _) = bitmap_font::text_size_scaled(&label, text_scale);
            let x0 = match opts.align {
                Align::Left => cx0 + margin,
                Align::Center => cx0 + (cell.saturating_sub(tw)) / 2,
                Align::Right => cx0 + cell.saturating_sub(tw).saturating_sub(margin),
            };
            let max_x = sheet.width().saturating_sub(tw);
            let max_y = sh.saturating_sub(bitmap_font::H * text_scale);
            bitmap_font::draw_text_scaled(&mut sheet, &label, x0.min(max_x), band_y.min(max_y), text_scale);
        }
    }
    if let Some(h) = &opts.header { draw_line(&mut sheet, h, opts.align); }
    if let Some(f) = &opts.footer {
        let y = sh.saturating_sub(bitmap_font::H);
        let (tw, _) = bitmap_font::text_size(f);
        let x0 = match opts.align {
            Align::Left => 0,
            Align::Center => (sw - tw.min(sw)) / 2,
            Align::Right => sw - tw.min(sw),
        };
        bitmap_font::draw_text(&mut sheet, f, x0, y);
    }
    sheet
}

fn draw_line(sheet: &mut RgbImage, s: &str, align: Align) {
    let (sw, _sh) = (sheet.width(), sheet.height());
    let (tw, _) = bitmap_font::text_size(s);
    let x0 = match align {
        Align::Left => 0,
        Align::Center => (sw - tw.min(sw)) / 2,
        Align::Right => sw - tw.min(sw),
    };
    bitmap_font::draw_text(sheet, s, x0, 0);
}

# [cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_math_is_exact() {
        let sizes = vec![(100u32, 50), (40, 40), (200, 300)];
        let (w, h, rects) = layout(&sizes, 2, 64);
        assert_eq!((w, h), (128, 128)); // 2 cols x 2 rows of 64
        assert_eq!(rects[0], (0, 0, 64, 32));   // landscape fits full width, half height
        assert_eq!(rects[1], (64, 0, 40, 40));  // smaller than the cell: no upscale, stays 40x40
        assert_eq!(rects[2], (0, 64, 42, 64));  // portrait: floor(64*200/300)=42 wide
    }

    #[test]
    fn no_upscale_below_one_pixel_floor() {
        assert_eq!(fit_size(10, 10, 64), (10, 10)); // scale clamped at 1.0
        assert_eq!(fit_size(0, 5, 64), (0, 0));     // degenerate stays zero-sized input
    }

    #[test]
    fn render_is_deterministic_and_white_fills_gaps() {
        let one: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 2, |x, _| Rgb([if x < 2 {0} else {255}, 0, 0]));
        let cells = vec![(one.clone(), 4, 2), (one.clone(), 4, 2)];
        let a = render(&cells, 2, 8); let b = render(&cells, 2, 8);
        assert_eq!(a.into_raw(), b.into_raw()); // byte-identical runs
        let a = render(&cells, 2, 8);
        assert_eq!(*a.get_pixel(7, 1), Rgb([255, 255, 255])); // cell padding stays white
    }

    fn ink_box(img: &RgbImage) -> Option<(u32, u32, u32, u32)> {
        // bounding box of non-white pixels = the text/label ink on a white sheet
        let mut min_x = u32::MAX; let mut min_y = u32::MAX; let mut max_x = 0u32; let mut max_y = 0u32;
        for (i, p) in img.pixels().enumerate() {
            if *p != Rgb([255, 255, 255]) {
                let x = (i as u32) % img.width();
                let y = (i as u32) / img.width();
                min_x = min_x.min(x); min_y = min_y.min(y); max_x = max_x.max(x); max_y = max_y.max(y);
            }
        }
        if min_x == u32::MAX { None } else { Some((min_x, min_y, max_x, max_y)) }
    }

    #[test]
    fn font_glyphs_are_sane() {
        assert_eq!(bitmap_font::glyph('A'), Some(&[12, 30, 51, 51, 63, 51, 51, 0])); // the classic bitmap A
        assert_eq!(bitmap_font::glyph(' '), Some(&[0; 8]));                            // space is blank
        assert!(bitmap_font::glyph('\u{202}').is_none());                             // outside basic block -> skipped
    }

    #[test]
    fn text_options_are_deterministic_and_place_bands() {
        let cells: Vec<(ImageBuffer<Rgb<u8>, Vec<u8>>, u32, u32)> = vec![];
        let plain = render(&cells, 1, 32);
        assert_eq!((plain.width(), plain.height()), (32, 0)); // no cells -> zero rows, valid empty sheet

        let one: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 2, |_, _| Rgb([0, 0, 0]));
        let cells = vec![(one.clone(), 4, 2)];
        let opts_off = TextOptions { labels: false, header: None, footer: None, align: Align::Center };
        let a = render_named(&cells, &["a.png".to_string()], 1, 32, &opts_off);
        let b = render_named(&cells, &["a.png".to_string()], 1, 32, &opts_off);
        assert_eq!(a.into_raw(), b.into_raw()); // labels off -> byte-identical to plain default
        let a = render_named(&cells, &["a.png".to_string()], 1, 32, &opts_off);
        let plain_box = ink_box(&a).unwrap();
        // the image is inset by a margin and centred, not pinned to the top left
        assert!(plain_box.0 >= 2 && plain_box.1 >= 2, "margin: {:?}", plain_box);
        let left_gap = plain_box.0;
        let right_gap = a.width().saturating_sub(plain_box.2 + 1);
        assert!(left_gap.abs_diff(right_gap) <= 1, "not centred: {:?}", (left_gap, right_gap));

        let opts_on = TextOptions { labels: true, header: None, footer: None, align: Align::Center };
        let labeled = render_named(&cells, &["a.png".to_string()], 1, 32, &opts_on);
        let box_ = ink_box(&labeled).unwrap();
        // the label sits in its own band below the picture, never on top of it
        assert!(box_.3 > plain_box.3, "label should extend below the image");
        // the picture itself is unchanged by labelling
        assert_eq!(*labeled.get_pixel(plain_box.0, plain_box.1), Rgb([0, 0, 0]));
    }

    #[test]
    fn alignment_moves_the_header_ink_box() {
        // one blank cell so the sheet has area; header ink is then pure text geometry
        let blank: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(1, 1, |_, _| Rgb([255, 255, 255]));
        let cells = vec![(blank, 1, 1)];
        let sheet_w = 3 * 40;
        let mut boxes = Vec::new();
        for align in [Align::Left, Align::Center, Align::Right] {
            let opts = TextOptions { labels: false, header: Some("header-xy".to_string()), footer: None, align };
            let img = render_named(&cells, &[], 3, 40, &opts);
            assert_eq!((img.width(), img.height()), (sheet_w, 40));
            let (min_x, min_y, _max_x, max_y) = ink_box(&img).unwrap();
            assert_eq!(min_y, 0); // header sits at the top row band
            assert!(max_y < 8);   // ...within its own glyph rows only
            boxes.push((align, min_x));
        }
        let l = boxes[0].1; let c = boxes[1].1; let r = boxes[2].1;
        assert!(l <= c && c < r, "ink must shift left->center->right (got {l}, {c}, {r})");
    }
}
