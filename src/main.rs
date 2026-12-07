use std::path::{Path, PathBuf};
use std::time::Instant;
use rayon::prelude::*;

#[path = "legacy.rs"]
mod legacy;
#[path = "cache.rs"]
mod cache;
#[path = "install.rs"]
mod install;
#[path = "descript.rs"]
mod descript;
#[path = "depth.rs"]
mod depth;
#[path = "flip.rs"]
mod flip;
#[path = "levels.rs"]
mod levels;
#[path = "sheet.rs"]
mod sheet;
#[path = "gallery.rs"]
mod gallery;
#[path = "lightbox.rs"]
mod lightbox;
mod clipimg;

const EXTS: &[&str] = &[
    "jpg","jpeg","png","gif","bmp","tif","tiff","webp","ico","tga","qoi","pnm",
    "pcx","dib","dcx","psd","rle",
    "cr2","cr3","crw","nef","nrw","arw","srf","sr2","dng","orf","rw2","raf","pef",
    "srw","mrw","3fr","erf","mef","mos","x3f","raw",
];

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn gather(root: &Path, limit: usize) -> Vec<PathBuf> {
    walkdir::WalkDir::new(root)
        .max_depth(8)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && is_image(e.path()))
        .map(|e| e.path().to_path_buf())
        .take(limit)
        .collect()
}

fn decode_one(p: &Path) -> Result<(u32, u32), String> {
    let img = legacy::load_any(p)?;
    Ok((img.width(), img.height()))
}

fn cmd_desc(target: &Path, text: Option<&str>) -> Result<(), String> {
    // a folder lists its descript.ion; a file shows that file's line; with text, set it
    let (dir, name) = if target.is_dir() {
        (target.to_path_buf(), None)
    } else if target.is_file() {
        (target.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(".")),
         Some(target.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
    } else {
        return Err(format!("no such file or folder: {}", target.display()));
    };

    match (name, text) {
        (None, None) => {
            let map = descript::load(&dir);
            let where_ = dir.join(descript::FILE_NAME);
            println!("{} entries in {}", map.len(), where_.display());
            let mut rows: Vec<(String, String)> = map.into_iter().collect();
            rows.sort();
            for (n, d) in rows { println!("  {:<34} {}", n, d); }
            Ok(())
        }
        (Some(n), None) => {
            let key = n.to_ascii_lowercase();
            match descript::load(&dir).get(&key) {
                Some(d) if !d.is_empty() => { println!("{}: {}", n, d); Ok(()) }
                Some(_) => { println!("{}: (no description)", n); Ok(()) }
                None => { println!("{}: not in descript.ion", n); Ok(()) }
            }
        }
        (Some(n), Some(t)) => descript::set(&dir, &n, t).map(|_| println!("{} -> {} ({})", n, t, dir.display())),
        (None, Some(_)) => Err("give a file to set its description, or a folder to list".into()),
    }
}

fn usage() {
    println!("det_view - fast image viewer core (clean-room, x64)\n");
    println!("USAGE:");
    println!("  det_view bench  <folder> [--limit N]      decode speed: 1 thread vs all cores");
    println!("  det_view info   <file>                    dimensions + decode timing");
    println!("  det_view probe  <file>                    dimensions + sample pixels");
    println!("  det_view rotate <file> [--deg 90|180|270]  rotate in place and save");
    println!("  det_view flip   <file> [--vertical]        mirror in place (default left-right)");
    println!("  det_view levels <in> <out> [flags]         black/white/gamma/brightness/contrast, ranges per the original plugin");
    println!("  det_view lightbox <folder> [--template T] [--base N] [--order file] [--apply]  rename by position template (# = number, * = name)");
    println!("  det_view sheet  <folder> <out.png> [--columns N] [--labels] [--header TEXT] [--footer TEXT] [--align left|center|right]  grid of thumbnails (nearest-fit, deterministic)");
    println!("  det_view html   <folder> <out.htm> [--columns N] [--per-page N]  gallery page + thumbs/ folder (paginates into page_NNNN files when over --per-page)");
    println!("  det_view convert <in> <out> [--depth N]   decode any format, save as another");
    println!("                                 --depth: {} (hicolor 16-bit not ours yet)", depth::NAMES.join(" | "));
    println!("  det_view cache  <purge|stats>             thumbnail cache in %LOCALAPPDATA%");
    println!("  det_view batch-convert <dir> [--to png]   convert a folder into <dir>\\converted");
    println!("  det_view batch-rename <dir> [--prefix p]  sequential rename, --dry to preview");
    println!("  det_view wallpaper <file> [--dry]         set as desktop wallpaper (remembers previous)");
    println!("  det_view wallpaper restore [--dry]        put the remembered wallpaper back");
    println!("  det_view desc   <file|folder> [text]       show or set a description (descript.ion)");
    println!("  det_view /Install [--dry]                 register in HKCU (no admin needed)");
    println!("  det_view /setassoc:all:auto [--dry]       make us the default per format");
    println!("  det_view /uninstall                       undo both");
    println!("\nFormats: {}", EXTS.join(" "));
    println!("WebP is native (no plugin). ACDSee's PlugIns/*.apl format is not used.");
}

fn cmd_bench(folder: &Path, limit: usize) -> std::io::Result<()> {
    let files = gather(folder, limit);
    if files.is_empty() {
        println!("No images found under {}", folder.display());
        return Ok(());
    }
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let total_bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();

    println!("folder      : {}", folder.display());
    println!("images      : {}", files.len());
    println!("size        : {:.1} MiB", total_bytes as f64 / 1_048_576.0);
    println!("cores       : {}", cores);

    // warm the OS file cache so neither pass is penalised by first-touch I/O
    let _ = files.par_iter().for_each(|f| { let _ = std::fs::read(f); });
    println!();

    let t0 = Instant::now();
    let mut ok_serial = 0usize;
    for f in &files {
        if decode_one(f).is_ok() { ok_serial += 1; }
    }
    let serial = t0.elapsed();

    let t1 = Instant::now();
    let ok_par = files.par_iter().filter(|f| decode_one(f).is_ok()).count();
    let parallel = t1.elapsed();

    let rate = |d: std::time::Duration| files.len() as f64 / d.as_secs_f64();
    println!("1 thread    : {:>8.1} ms   {:>8.1} img/s   ok {}", serial.as_secs_f64()*1000.0, rate(serial), ok_serial);
    println!("{} threads   : {:>8.1} ms   {:>8.1} img/s   ok {}", cores, parallel.as_secs_f64()*1000.0, rate(parallel), ok_par);
    println!("speedup     : {:.2}x", serial.as_secs_f64() / parallel.as_secs_f64().max(1e-9));
    Ok(())
}

fn cmd_info(file: &Path) -> Result<(), String> {
    let t = Instant::now();
    let (w, h) = decode_one(file)?;
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    println!("{}", file.display());
    println!("  {}x{}   {} bytes   decoded in {:.2} ms", w, h, size, ms);
    // camera facts, when the file records them
    let e = legacy::exif::summary_from_path(file);
    if !e.make.is_empty() || !e.model.is_empty() || e.iso > 0 {
        println!("  camera : {} {}", e.make, e.model);
        if !e.lens.is_empty() { println!("  lens   : {}", e.lens); }
        if e.iso > 0 { println!("  iso    : {}", e.iso); }
        if e.f_number > 0.0 { println!("  aperture: f/{:.1}", e.f_number); }
        if e.exposure > 0.0 { println!("  shutter: {}s", e.exposure); }
        if e.focal > 0.0 { println!("  focal  : {:.0} mm", e.focal); }
        if !e.date.is_empty() { println!("  taken  : {}", e.date); }
    }
    Ok(())
}

fn cmd_probe(file: &Path) -> Result<(), String> {
    use image::GenericImageView;
    let img = legacy::load_any(file)?;
    println!("{}: {}x{}", file.display(), img.width(), img.height());
    for (x, y) in [(0u32, 0u32), (1, 0), (0, 1)] {
        if x < img.width() && y < img.height() {
            let p = img.get_pixel(x, y);
            println!("  ({},{}) = [{},{},{},{}]", x, y, p[0], p[1], p[2], p[3]);
        }
    }
    Ok(())
}

fn can_encode(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" | "tga" | "ico" | "gif" | "pnm" | "qoi" | "webp")
}

fn cmd_rotate(file: &Path, deg: i64) -> Result<(), String> {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !can_encode(&ext) {
        return Err(format!(
            "cannot write .{} back - rotate supports jpg/png/bmp/tif/tga/ico (decoding .{} works, encoding does not)",
            ext, ext
        ));
    }
    // JPEG: rotate by rewriting the EXIF orientation - no re-encode, no quality loss
    if ext == "jpg" || ext == "jpeg" {
        let turns = match deg {
            90 => 1,
            180 => 2,
            270 => 3,
            _ => return Err(format!("unsupported angle {}", deg)),
        };
        let mut o = 1u8;
        for _ in 0..turns {
            o = legacy::exif::rotate_jpeg_file(file)?;
        }
        let sz = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        let dims = legacy::load_any(file).map(|i| (i.width(), i.height())).unwrap_or((0, 0));
        println!("{}: lossless rotate - EXIF orientation {} ({} bytes, {}x{})", file.display(), o, sz, dims.0, dims.1);
        return Ok(());
    }
    let img = legacy::load_any(file)?;
    let before = (img.width(), img.height());
    let out = match deg {
        90 => img.rotate90(),
        180 => img.rotate180(),
        270 => img.rotate270(),
        _ => return Err(format!("unsupported angle {}", deg)),
    };
    out.save(file).map_err(|e| e.to_string())?;
    println!("{}: {}x{} -> {}x{}", file.display(), before.0, before.1, out.width(), out.height());
    Ok(())
}

fn cmd_flip(file: &Path, vertical: bool) -> Result<(), String> {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !can_encode(&ext) {
        return Err(format!("cannot write .{} back - flip supports jpg/png/bmp/tif/tga/ico", ext));
    }
    let img = legacy::load_any(file)?;
    let out = flip::apply(&img, vertical);
    out.save(file).map_err(|e| e.to_string())?;
    println!("{}: {} ({}x{})", file.display(), if vertical { "flipped top-to-bottom" } else { "flipped left-to-right" }, out.width(), out.height());
    Ok(())
}

fn build_levels(pairs: &[(String, String)]) -> Result<levels::Params, String> {
    let mut p = levels::Params::default();
    for (k, v) in pairs {
        match k.as_str() {
            "black" => p.black = v.parse::<u32>().map_err(|_| format!("--black wants a number, got {v}"))?,
            "white" => p.white = v.parse::<u32>().map_err(|_| format!("--white wants a number, got {v}"))?,
            "gamma" => p.gamma = v.parse::<f64>().map_err(|_| format!("--gamma wants a number, got {v}"))?,
            "brightness" => p.brightness = v.parse::<i32>().map_err(|_| format!("--brightness wants a number, got {v}"))?,
            "contrast" => p.contrast = v.parse::<i32>().map_err(|_| format!("--contrast wants a number, got {v}"))?,
            other => return Err(format!("unexpected level flag --{other}")),
        }
    }
    Ok(p)
}

fn cmd_html(folder: &Path, out: &Path, columns: u32, per_page: Option<u32>) -> Result<(), String> {
    let mut files = gather(folder, usize::MAX);
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name())); // same deterministic order as sheet
    if files.is_empty() { return Err(format!("no images under {}", folder.display())); }
    let page_dir = out.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let thumbs = page_dir.join("thumbs");
    std::fs::create_dir_all(&thumbs).map_err(|e| e.to_string())?;
    let mut entries: Vec<(String, String)> = Vec::new();
    for p in &files {
        let img = legacy::load_any(p)?;
        let (fw, fh) = sheet::fit_size(img.width(), img.height(), sheet::DEFAULT_CELL);
        let fit = image::imageops::resize(&img.to_rgb8().clone(), fw, fh, image::imageops::FilterType::Nearest);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let stem = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        fit.save(thumbs.join(format!("{}.png", stem))).map_err(|e| e.to_string())?;
        entries.push((name, format!("thumbs/{}.png", stem))); // links stay relative so the folder is portable
    }
    if let Some(pp) = per_page.filter(|n| *n > 0) {
        let chunks: Vec<Vec<(String, String)>> = entries.chunks(pp as usize).map(|c| c.to_vec()).collect();
        if chunks.len() > 1 {
            // the original split big galleries into page files (its "page_" prefix strings are verified);
            // numbering style and nav markup are OURS
            let names: Vec<String> = std::iter::once(out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "index.htm".into()))
                .chain((2..=chunks.len() as u32).map(|i| format!("page_{:04}.htm", i)))
                .collect();
            let pages = gallery::render_paged(&chunks, columns as usize, "", "", &names);
            for (f, html) in names.iter().zip(pages) { std::fs::write(page_dir.join(f), html).map_err(|e| e.to_string())?; }
            println!("gallery: {} images -> {} pages (first: {})", entries.len(), names.len(), out.display());
            return Ok(());
        }
    }
    let html = {
        let page_dir = std::path::Path::new(out).parent().unwrap_or(std::path::Path::new("."));
        let folders: Vec<String> = std::fs::read_dir(page_dir).map(|rd| rd.filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.to_ascii_lowercase() != "thumbs")
            .collect()).unwrap_or_default();
        gallery::render_with_folders(&entries, &folders, columns as usize, "", "")
    };
    std::fs::write(out, html).map_err(|e| e.to_string())?;
    println!("gallery: {} images -> {}", entries.len(), out.display());
    Ok(())
}

fn cmd_lightbox(folder: &Path, template: &str, base: i64, order_file: Option<&String>, apply: bool) -> Result<(), String> {
    let mut files = gather(folder, usize::MAX);
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name())); // default order OURS (deterministic); --order overrides like the drag list
    if files.is_empty() { return Err(format!("no images under {}", folder.display())); }
    let mut names: Vec<String> = files.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect();
    if let Some(of) = &order_file {
        let text = std::fs::read_to_string(of).map_err(|e| format!("cannot read --order file: {e}"))?;
        let want: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        if want.is_empty() { return Err("--order file lists nothing".into()); }
        // drag-list semantics: order file defines the sequence; unknown names refused
        let mut ordered: Vec<String> = Vec::new();
        for w in &want { let hit = names.iter().find(|n| n.eq_ignore_ascii_case(w)); match hit { Some(h) => ordered.push(h.clone()), None => return Err(format!("--order lists {} which is not an image under {}", w, folder.display())) } }
        // leftovers keep default order after the listed ones (ours, stated)
        for n in &names { if !ordered.iter().any(|o| o == n) { ordered.push(n.clone()); } }
        names = ordered;
    }
    let plan_rows = lightbox::plan(&names, template, base);
    // verified refusals from the plugin's own strings: empty name and duplicates
    for (from, to) in &plan_rows {
        if to.is_empty() { return Err(format!("empty name refused for {} (plugin refuses empty names)", from)); }
    }
    let mut dup = plan_rows.clone(); dup.sort_by(|a, b| a.1.cmp(&b.1));
    let dups: Vec<&String> = dup.windows(2).filter(|w| w[0].1 == w[1].1).map(|w| &w[0].1).collect();
    if !dups.is_empty() { return Err(format!("duplicate filename{}: {} (plugin asks to confirm/overwrite - CLI refuses, stated)", if dups.len() > 1 {"s"} else {""}, dups.iter().map(|s| s.as_str()).collect::<Vec<&str>>().join(", "))); }

    println!("lightbox plan (template \"{}\", base {}, order {}) - {} files", template, base, if order_file.is_some() { "file" } else { "sorted" }, plan_rows.len());
    for (from, to) in &plan_rows { println!("  {:<34} -> {}", from, to); }
    if !apply { println!("(dry run - add --apply to rename in place)"); return Ok(()); }

    // renames happen in place like the plugin (MoveFileA), same folder
    for (from, to) in &plan_rows {
        let p = folder.join(from);
        std::fs::rename(&p, folder.join(to)).map_err(|e| format!("rename {} -> {} failed: {}", from, to, e))?;
        println!("renamed {} -> {}", from, to);
    }
    Ok(())
}

fn cmd_sheet(folder: &Path, out: Option<&str>, columns: u32, labels_on: bool, header_text: Option<String>, footer_text: Option<String>, align: &str) -> Result<(), String> {
    // alignment values are the original dialog's own surface; anything else is refused
    let align = match align {
        "left" => sheet::Align::Left,
        "center" => sheet::Align::Center,
        "right" => sheet::Align::Right,
        other => return Err(format!("--align wants left, center or right - got {other}")),
    };
    let mut files = gather(folder, usize::MAX);
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name())); // deterministic order, stated
    if files.is_empty() { return Err(format!("no images under {}", folder.display())); }
    let out_path = PathBuf::from(out.unwrap_or_else(|| ""));
    if out_path == PathBuf::from("") { return Err("give an output file (png/bmp/tif/qoi) as second argument".into()); }
    let ext = out_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !can_encode(&ext) { return Err(format!("cannot write .{} - use png/bmp/tif/tga/ico/qoi", ext)); }
    let cells: Vec<(image::ImageBuffer<image::Rgb<u8>, Vec<u8>>, u32, u32)> = files.iter().map(|p| {
        let img = legacy::load_any(p).ok().unwrap_or_else(|| image::DynamicImage::new_rgb8(1, 1)); // undecodable counted as tiny; render places it
        (img.to_rgb8().clone(), img.width(), img.height())
    }).collect();
    println!("sheet: {} images, {} columns", cells.len(), columns);
    // labels use the same deterministic filename order as the grid; placement is ours (see sheet.rs)
    let labels: Vec<String> = files.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect();
    let opts = sheet::TextOptions { header: header_text, footer: footer_text, labels: labels_on, align };
    let sheet_img = sheet::render_named(&cells, &labels, columns.max(1), sheet::DEFAULT_CELL, &opts);
    sheet_img.save(&out_path).map_err(|e| e.to_string())?;
    println!("{} -> {}", folder.display(), out_path.display());
    Ok(())
}

fn cmd_levels(src: &Path, dst: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    let ext = dst.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !can_encode(&ext) {
        return Err(format!("cannot write .{} - use jpg/png/bmp/tif/tga/ico", ext));
    }
    let p = build_levels(pairs)?;
    levels::validate(&p)?;
    println!("levels: black={} white={} gamma={} brightness={} contrast={}", p.black, p.white, p.gamma, p.brightness, p.contrast);
    let img = legacy::load_any(src)?.to_rgb8().clone();
    let out = levels::apply(&img, &p)?;
    image::DynamicImage::ImageRgb8(out).save(dst).map_err(|e| e.to_string())?;
    println!("{} -> {}", src.display(), dst.display());
    Ok(())
}

fn cmd_convert(src: &Path, dst: &Path, depth: &str) -> Result<(), String> {
    let ext = dst.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !can_encode(&ext) {
        return Err(format!("cannot write .{} - use jpg/png/bmp/tif/tga/ico", ext));
    }
    let img = legacy::load_any(src)?;
    let img = match depth.is_empty() { true => img, false => image::DynamicImage::ImageRgb8(depth::apply(&img, depth)?) }; // alpha lands on white when flattened
    if !depth.is_empty() { println!("depth applied: {}", depth); }
    if ext == "webp" {
        // lossy by default here; the GUI dialog exposes the quality
        let rgba = img.to_rgba8();
        let enc = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height());
        let mem = enc.encode(90.0);
        std::fs::write(dst, &*mem).map_err(|e| e.to_string())?;
    } else {
        img.save(dst).map_err(|e| e.to_string())?;
    }
    let sz = std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
    println!("{} -> {} ({}x{}, {} bytes)", src.display(), dst.display(), img.width(), img.height(), sz);
    Ok(())
}

fn cmd_batch_convert(dir: &Path, to: &str, sub: &str, depth: &str) -> Result<(), String> {
    let out_dir = dir.join(sub);
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_image(p))
        .collect();
    let total = files.len();
    let done = files
        .par_iter()
        .filter_map(|p| {
            let mut img = legacy::load_any(p).ok()?;
            if !depth.is_empty() { img = image::DynamicImage::ImageRgb8(depth::apply(&img, depth).ok()?); }
            let stem = p.file_stem()?.to_string_lossy().to_string();
            let dst = out_dir.join(format!("{}.{}", stem, to));
            img.save(&dst).ok().map(|_| dst)
        })
        .count();
    println!("converted {}/{} into {}", done, total, out_dir.display());
    Ok(())
}

fn cmd_batch_rename(dir: &Path, prefix: &str, start: u32, dry: bool) -> Result<(), String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_image(p))
        .collect();
    files.sort();
    for (i, p) in files.iter().enumerate() {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("bin");
        let new = p.with_file_name(format!("{}{:04}.{}", prefix, start + i as u32, ext));
        if dry {
            println!("{} -> {}", p.file_name().unwrap_or_default().to_string_lossy(), new.file_name().unwrap_or_default().to_string_lossy());
        } else if std::fs::rename(p, &new).is_ok() {
            println!("{} -> {}", p.file_name().unwrap_or_default().to_string_lossy(), new.file_name().unwrap_or_default().to_string_lossy());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn apply_wallpaper(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SPI_SETDESKWALLPAPER=0x14, SPIF_UPDATEINIFILE|SPIF_SENDCHANGE=0x3
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x0014,
            0,
            wide.as_ptr() as *mut _,
            0x0003,
        ) != 0
    }
}

#[cfg(not(windows))]
fn apply_wallpaper(_path: &Path) -> bool {
    false
}

/// What the desktop uses right now - read BEFORE we change it, so we can put it back.
// Registry first (that is where Windows keeps it on this machine): WallpaperHKCU, then
// Wallpaper. SPI_GETDESKWALLPAPER answered empty here even with the documented size, so it
// stays only as a last resort.
#[cfg(windows)]
fn current_wallpaper() -> Option<String> {
    if let Ok(Some(v)) = install::hkcu_value("Control Panel\\Desktop", Some("WallpaperHKCU")) { return Some(v); }
    if let Ok(Some(v)) = install::hkcu_value("Control Panel\\Desktop", Some("Wallpaper")) { return Some(v); }
    let mut buf = [0u16; 260]; // MAX_PATH wide chars; uiParam is in CHARACTERS, not bytes
    // SPI_GETDESKWALLPAPER=0x0016
    let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
        0x0016, buf.len() as u32, buf.as_mut_ptr() as *mut _, 0) != 0 };
    if !ok { return None; }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}
#[cfg(not(windows))]
fn current_wallpaper() -> Option<String> { None }

fn cmd_wallpaper(src: &Path, dry: bool) -> Result<(), String> {
    let img = legacy::load_any(src)?;
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("det_view").join("wallpaper");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // unique per set: a remembered path has to survive later sets overwriting things
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let bmp = dir.join(format!("wallpaper-{}.bmp", stamp));
    img.save(&bmp).map_err(|e| e.to_string())?;
    println!("staged {}x{} -> {}", img.width(), img.height(), bmp.display());
    if dry {
        println!("--dry: desktop left untouched");
        return Ok(());
    }
    let prev = current_wallpaper(); // capture BEFORE the change, like the original does
    if apply_wallpaper(&bmp) {
        println!("wallpaper set from {}", src.display());
        if !dry {
            if let Some(p) = prev {
                if install::recall("prevwallpaper")?.is_none() && !p.is_empty() {
                    match install::remember("prevwallpaper", &p) {
                        Ok(()) => println!("  remembered previous wallpaper for restore: {}", p),
                        Err(e) => println!("  note: could not remember previous wallpaper: {}", e),
                    }
                }
            }
        }
        Ok(())
    } else {
        Err("SystemParametersInfoW failed".into())
    }
}

fn cmd_wallpaper_restore(dry: bool) -> Result<(), String> {
    match install::recall("prevwallpaper")? {
        None => { println!("nothing remembered to restore"); Ok(()) }
        Some(p) if p.is_empty() => {
            println!("memory says there was no wallpaper before us - restoring clears the desktop");
            if dry { println!("--dry: desktop left untouched"); return Ok(()); }
            if apply_wallpaper(Path::new("")) { install::forget("prevwallpaper")?; println!("cleared; memory gone"); Ok(()) } else { Err("SystemParametersInfoW failed".into()) }
        }
        Some(p) => {
            println!("remembered previous wallpaper: {}", p);
            if dry { println!("--dry: desktop left untouched"); return Ok(()); }
            let path = PathBuf::from(&p);
            // an empty remembered string means "there was no wallpaper" - SPI reads it as clear
            if apply_wallpaper(&path) {
                install::forget("prevwallpaper")?; // consumed: a second restore says the truth
                println!("restored; memory cleared");
                Ok(())
            } else { Err("SystemParametersInfoW failed".into()) }
        }
    }
}

fn cmd_cache(action: &str) -> Result<(), String> {
    let c = cache::Cache::new(true);
    match action {
        "purge" => {
            let n = c.purge();
            println!("purged {} files", n);
        }
        "verify" => {
            let (ok, bad) = c.verify();
            println!("decoded ok: {}, corrupt: {}", ok, bad);
            if bad > 0 {
                return Err(format!("{} corrupt cache entries", bad));
            }
        }
        "cap" => {
            let n = c.enforce_cap();
            let (files, bytes) = c.stats();
            println!("evicted {} oldest entries, now {} files / {:.1} MiB", n, files, bytes as f64 / 1_048_576.0);
        }
        _ => {
            let (n, bytes) = c.stats();
            println!("{} files, {:.1} MiB in {}", n, bytes as f64 / 1_048_576.0, c.root().display());
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { usage(); return; }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("det_view {} ({}, {})", env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_NAME"), if cfg!(target_pointer_width = "64") { "x64" } else { "x86" });
        return;
    }

    let mut limit = 2000usize;
    let mut deg = 90i64;
    let mut to = String::from("png");
    let mut prefix = String::from("img_");
    let mut start = 1u32;
    let mut dry = false;
    let mut depth = String::new();
    let mut vertical = false;
    let mut columns: Option<u32> = None;
    let mut per_page: Option<u32> = None;   // html pagination (the original split big galleries into page files)
    let mut labels_on = false;      // sheet v2 text options - defaults keep v1 byte-identical
    let mut header_text: Option<String> = None;
    let mut footer_text: Option<String> = None;
    let mut align_text = "center".to_string();
    let mut template = lightbox::DEFAULT_TEMPLATE.to_string(); // verified default from the plugin engine
    let mut base_num: i64 = 1;                                // number for first item (engine math is base+i; CLI default ours)
    let mut order_file: Option<String> = None;
    let mut apply_renames = false;
    let mut lparams: Vec<(String, String)> = Vec::new();
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--limit" && i + 1 < args.len() {
            limit = args[i+1].parse().unwrap_or(limit);
            i += 2;
        } else if args[i] == "--deg" && i + 1 < args.len() {
            deg = args[i+1].parse().unwrap_or(deg);
            i += 2;
        } else if args[i] == "--to" && i + 1 < args.len() {
            to = args[i+1].clone();
            i += 2;
        } else if args[i] == "--prefix" && i + 1 < args.len() {
            prefix = args[i+1].clone();
            i += 2;
        } else if args[i] == "--start" && i + 1 < args.len() {
            start = args[i+1].parse().unwrap_or(start);
            i += 2;
        } else if args[i] == "--per-page" && i + 1 < args.len() {
            per_page = Some(args[i+1].parse::<u32>().map_err(|_| format!("--per-page wants a number, got {}", args[i+1])).unwrap_or(0));
            i += 2;
        } else if args[i] == "--columns" && i + 1 < args.len() {
            columns = Some(args[i+1].parse::<u32>().map_err(|_| format!("--columns wants a number, got {}", args[i+1])).unwrap_or(0));
            i += 2;
        } else if (args[i] == "--black" || args[i] == "--white" || args[i] == "--gamma" || args[i] == "--brightness" || args[i] == "--contrast") && i + 1 < args.len() {
            lparams.push((args[i].trim_start_matches("--").to_string(), args[i+1].clone()));
            i += 2;
        } else if args[i] == "--template" && i + 1 < args.len() {
            template = args[i+1].clone();
            i += 2;
        } else if args[i] == "--base" && i + 1 < args.len() {
            base_num = args[i+1].parse().map_err(|_| format!("--base wants a number, got {}", args[i+1])).unwrap_or(1);
            i += 2;
        } else if args[i] == "--order" && i + 1 < args.len() {
            order_file = Some(args[i+1].clone());
            i += 2;
        } else if args[i] == "--apply" {
            apply_renames = true;
            i += 1;
        } else if args[i] == "--labels" {
            labels_on = true;
            i += 1;
        } else if (args[i] == "--header" || args[i] == "--footer") && i + 1 < args.len() {
            match args[i].trim_start_matches("--") {
                "header" => header_text = Some(args[i+1].clone()),
                _ => footer_text = Some(args[i+1].clone()),
            }
            i += 2;
        } else if args[i] == "--align" && i + 1 < args.len() {
            align_text = args[i+1].to_ascii_lowercase();
            i += 2;
        } else if args[i] == "--vertical" {
            vertical = true;
            i += 1;
        } else if args[i] == "--depth" && i + 1 < args.len() {
            depth = args[i+1].clone();
            i += 2;
        } else if args[i] == "--dry" {
            dry = true;
            i += 1;
        } else if args[i] == "-h" || args[i] == "--help" {
            usage(); return;
        } else {
            positional.push(args[i].clone());
            i += 1;
        }
    }

    let result = match positional.first().map(|s| s.as_str()) {
        Some("clipboard-save") => {
            // save whatever image is on the clipboard (screenshots included)
            match clipimg::read_image() {
                Some(img) => {
                    let out = positional.get(1).map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("clipboard.png"));
                    match clipimg::save_png(&img, &out) {
                        Ok(()) => { println!("{}x{} -> {}", img.width, img.height, out.display()); Ok(()) }
                        Err(e) => Err(e),
                    }
                }
                None => Err("no image on the clipboard".into()),
            }
        }
        Some("bench") => {
            let folder = positional.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            cmd_bench(&folder, limit).map_err(|e| e.to_string())
        }
        Some("info") => match positional.get(1) {
            Some(f) => cmd_info(Path::new(f)),
            None => Err("info needs a file".into()),
        },
        Some("probe") => match positional.get(1) {
            Some(f) => cmd_probe(Path::new(f)),
            None => Err("probe needs a file".into()),
        },
        Some("rotate") => match positional.get(1) {
            Some(f) => cmd_rotate(Path::new(f), deg),
            None => Err("rotate needs a file".into()),
        },
        Some("flip") => match positional.get(1) {
            Some(f) => cmd_flip(Path::new(f), vertical),
            None => Err("flip needs a file".into()),
        },
        Some("html") => match (positional.get(1), positional.get(2)) {
            (Some(f), Some(o)) => cmd_html(Path::new(f), Path::new(o), columns.unwrap_or(sheet::DEFAULT_COLUMNS), per_page),
            _ => Err("html needs <folder> <out.htm>".into()),
        },
        Some("lightbox") => cmd_lightbox(Path::new(positional.get(1).map(|s| s.as_str()).unwrap_or(".")), &template, base_num, order_file.as_ref(), apply_renames),
        Some("sheet") => cmd_sheet(Path::new(positional.get(1).map(|s| s.as_str()).unwrap_or(".")), positional.get(2).map(|s| s.as_str()), columns.unwrap_or(sheet::DEFAULT_COLUMNS), labels_on, header_text, footer_text, &align_text),
        Some("levels") => match (positional.get(1), positional.get(2)) {
            (Some(a), Some(b)) => cmd_levels(Path::new(a), Path::new(b), &lparams),
            _ => Err("levels needs <in> <out>".into()),
        },
        Some("convert") => match (positional.get(1), positional.get(2)) {
            (Some(a), Some(b)) => cmd_convert(Path::new(a), Path::new(b), &depth),
            _ => Err("convert needs <in> <out>".into()),
        },
        Some("cache") => cmd_cache(positional.get(1).map(|s| s.as_str()).unwrap_or("stats")),
        Some("batch-convert") => match positional.get(1) {
            Some(d) => cmd_batch_convert(Path::new(d), &to, "converted", &depth),
            None => Err("batch-convert needs a folder".into()),
        },
        Some("batch-rename") => match positional.get(1) {
            Some(d) => cmd_batch_rename(Path::new(d), &prefix, start, dry),
            None => Err("batch-rename needs a folder".into()),
        },
        Some(v) if v.eq_ignore_ascii_case("/install") || v.eq_ignore_ascii_case("-install") => {
            match std::env::current_exe().map_err(|e| e.to_string()) {
                Ok(exe) => install::install(&exe, dry),
                Err(e) => Err(e),
            }
        }
        Some(v) if v.to_ascii_lowercase().starts_with("/setassoc") || v.to_ascii_lowercase().starts_with("-setassoc") => {
            let spec = v.splitn(2, ':').nth(1).unwrap_or("all:auto").to_ascii_lowercase();
            if spec != "all:auto" {
                Err(format!("only :all:auto is implemented (got: {})", spec))
            } else {
                install::set_assoc_all_auto(dry)
            }
        }
        Some(v) if v.eq_ignore_ascii_case("/uninstall") || v.eq_ignore_ascii_case("-uninstall") =>
            install::uninstall(),
        Some("wallpaper") => match positional.get(1) {
            Some(t) if t.eq_ignore_ascii_case("restore") => cmd_wallpaper_restore(dry),
            Some(f) => cmd_wallpaper(Path::new(f), dry),
            None => Err("wallpaper needs a file, or restore".into()),
        },
        Some("desc") => match positional.get(1) {
            Some(t) => cmd_desc(Path::new(t), positional.get(2).map(|s| s.as_str())),
            None => Err("desc needs a file or folder".into()),
        },
        _ => { usage(); Ok(()) }
    };

    if let Err(e) = result {
        eprintln!("error: {}", e);
        std::process::exit(1);
    }
}
