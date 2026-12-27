#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
// The window is a GUI program, not a console program. Without the attribute above Windows
// gives it an owner console window, and that is the black box that used to sit behind the
// viewer. det_view.exe (the command line tool) stays a console program on purpose.

use eframe::egui;
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "cache.rs"]
mod cache;
#[path = "legacy.rs"]
mod legacy;
#[path = "descript.rs"]
mod descript;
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

#[path = "settings.rs"]
mod settings;

#[path = "clipboard.rs"]
mod clipboard;
mod recycle;
mod update;
mod clipimg;
mod install;
mod dragout;
mod pickdir;

// Diagnostics from a GUI program: the window has no console of its own (see the
// windows_subsystem attribute at the top of this file), so stderr is normally not attached
// and eprintln! would panic on the missing handle. elog! prints when a console IS attached -
// a terminal that started us, see attach_parent_console - and drops the line otherwise.
macro_rules! elog {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

/// Borrow the terminal that started us. A GUI-subsystem process gets no console of its own,
/// so `det_view-gui.exe --verbose` typed into cmd would otherwise lose its output.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS); }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// Start a helper process without flashing a console window: a console program launched from
/// a GUI process is given a fresh console unless it is told not to have one.
#[cfg(windows)]
fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command { cmd }

const THUMB_MAX: u32 = 512;

const EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "ico", "tga",
    "pcx", "dib", "dcx", "psd", "rle", "wmf", "emf",
    // camera raw: the decoders handled these, but the browser filtered them out, so
    // raw files were invisible in the grid (found while testing EXIF columns)
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "dng", "orf", "rw2",
    "raf", "pef", "srw", "mrw", "3fr", "erf", "mef", "mos", "x3f", "raw",
];

fn is_image(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

struct Job {
    idx: usize,
    path: PathBuf,
}

struct Thumb {
    path: PathBuf,
    modified: u64,
    tex: Option<egui::TextureHandle>,
    dims: (u32, u32),
    failed: bool,
    bytes: u64,
}

struct App {
    root: PathBuf,
    dirs: Vec<PathBuf>,
    thumbs: Vec<Thumb>,
    selected: Option<usize>,
    rx: Option<Receiver<(usize, Arc<egui::ColorImage>, (u32, u32), bool)>>,
    preview_rx: Option<Receiver<(usize, Arc<egui::ColorImage>, (u32, u32))>>,
    prefetch_rx: Option<Receiver<(usize, Arc<egui::ColorImage>, (u32, u32))>>,
    prefetch_inflight: std::collections::HashSet<usize>,
    prefetched_for: Option<usize>,
    verbose: bool,
    preview_for: Option<usize>,
    preview_tex: Option<egui::TextureHandle>,
    preview_dims: (u32, u32),
    preview_failed: bool,
    loading: usize,
    thumb_stop: Arc<std::sync::atomic::AtomicU64>,
    thumb_px: f32,
    cache: cache::Cache,
    hits: usize,
    misses: usize,
    view_mode: bool,
    fit: bool,
    slideshow: bool,
    slide_secs: f32,
    last_advance: Instant,
    descripts: std::collections::HashMap<String, String>,
    status: String,
    purge_on_exit: bool,
    lv: levels::Params,
    lb_open: bool,
    lb_sel: std::collections::BTreeSet<usize>,
    dir_edit: Option<(PathBuf, String)>,
    view_list: bool,
    list_anchor: Option<usize>,
    list_order: Vec<usize>,
    inline_edit: Option<(usize, String)>,
    inline_focus: bool,
    inline_sel_len: usize,
    scroll_to_sel: bool,
    band_start: Option<egui::Pos2>,
    press_pos: Option<egui::Pos2>,
    press_dragged: bool,
    logged_start: bool,
    tile_rects: Vec<(usize, egui::Rect)>,
    sheet_for: Option<PathBuf>,
    fs_only_sel: bool,
    path_edit: String,
    path_focus: bool,
    path_editing: bool,
    path_prev: String,
    sel_anchor: Option<usize>,
    focus_path: bool,
    was_list: bool,
    conv_fmt: String,
    gal_px: u32,
    gal_fmt: String,
    gal_show_name: bool,
    gal_strip_ext: bool,
    gal_dialog: bool,
    conv_dir: String,
    conv_overwrite: u8,
    conv_remove: bool,
    conv_quality: u8,
    cols: [bool; 12],
    exif_cache: std::collections::HashMap<PathBuf, legacy::exif::Summary>,
    list_sort: u8,
    list_asc: bool,
    saved_snapshot: String,
    last_save: Instant,
    title_for: Option<PathBuf>,
    dir_edit_focus: bool,
    sheet_cell: u32,
    sheet_cols: u32,
    sheet_per: usize,
    sheet_name: String,
    sheet_dir: String,
    sheet_show_name: bool,
    sheet_show_dims: bool,
    sheet_show_size: bool,
    show_about: bool,
    show_keys: bool,
    props_path: Option<PathBuf>,
    dlg_root: Option<PathBuf>,
    pending_rescan: bool,
    pending_scan: Option<PathBuf>,
    select_after_scan: Vec<PathBuf>,
    update_offer: Option<String>,
    update_pending: Option<(String, String)>,
    clip_image: Option<clipimg::ClipImage>,
    drives_view: bool,
    pane_rect: Option<egui::Rect>,
    last_fit: f32,
    pending_scroll: egui::Vec2,
    reselect_after_scan: Option<usize>,
    visible_range: Option<(usize, usize)>,
    clip_seq: u32,
    clip_prompted: bool,
    update_rx: Option<std::sync::mpsc::Receiver<Result<update::Latest, String>>>,
    update_checked: bool,
    dlg_buf: String,
    dlg_buf_focus: bool,
    dlg_for: Option<PathBuf>,
    show_cache: bool,
    props_tab: u8,
    tf_ops: [bool; 5],
    tf_path: Option<PathBuf>,
    view_zoom: f32,
    dark_ui: bool,
    show_hud: bool,
    enlarge_small: bool,
    bg_task: Option<std::sync::mpsc::Receiver<(String, Option<PathBuf>)>>,
    bg_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    bg_label: String,
    bg_counter: Option<std::sync::Arc<std::sync::atomic::AtomicUsize>>,
    bg_total: usize,
    last_out: Option<PathBuf>,
    lb_template: String,
    lb_order: Vec<String>,
    ok_pending: bool,
    theme_mode: u8, // 0 auto (follows system), 1 dark, 2 light - the toggle is ours; egui's built-in themes
    theme_key: Option<(u8, bool)>,
    preview_cache: std::collections::HashMap<PathBuf, (Arc<egui::ColorImage>, egui::TextureHandle, u32, u32)>,
    pc_order: std::collections::VecDeque<PathBuf>, // LRU order for preview_cache
    lv_preview_tex: Option<egui::TextureHandle>,
    lv_preview_dims: (u32, u32),
    lv_dirty: bool,
    last_lv: Instant,
    lv_pending: bool,
    lv_for: Option<usize>,
    pv_zoom: f32,
    pv_for: Option<usize>,
    clipboard: Vec<PathBuf>,
    dlg: Option<Dlg>,
    show_options: bool,
    opt_tab: u8,
    auto_refresh: bool,
    show_left: bool,
    show_right: bool,
    show_labels: bool,
    empty_click_clears: bool,
    sel_set: std::collections::BTreeSet<usize>,
    show_system: bool,
    dir_sig: (usize, u64),
    last_poll: Instant,
    rename_tpl: String,
    rename_history: Vec<String>,
    rename_start: u32,
    full_screen: bool,
    full_screen_applied: bool,
    /// Which tile the mouse went down on. A drag that starts on a picture is a drag to
    /// another program, not a selection box (Detlef: the rubber band ate every drag).
    press_tile: Option<usize>,
    /// Tile rectangles as they were at the end of the previous frame: the press happens
    /// before this frame has drawn anything, so the current ones are not known yet.
    prev_tile_rects: Vec<(usize, egui::Rect)>,
    /// Columns the grid is currently laid out in, so UP and DOWN can move by a row.
    grid_cols: usize,
    /// The folder we came out of, so going up leaves it selected in the pane (Detlef).
    mark_dir: Option<PathBuf>,
    mark_dir_scroll: bool,
    /// Full screen status bar: B toggles it and the choice is remembred.
    fs_status: bool,
    /// External editor, Options > Editor (wishlist).
    editor_cmd: String,
    /// Programs found in the folder the user picked for the editor.
    editor_pick: Vec<PathBuf>,
    /// Slideshow cross fade in seconds; 0 is off.
    fade_secs: f32,
    fade_prev: Option<(PathBuf, Instant)>,
    /// Random order for the slide show (wishlist).
    random_slides: bool,
    /// DET_VIEW_GEO=1: write the rectangle of every named control to %TEMP% once in a
    /// while, so an automated test can click names instead of guessing pixels.
    geo: Vec<(String, egui::Rect)>,
    geo_scale: f32,
    geo_on: bool,
    geo_frame: u32,
    geo_last: String,
    /// The files a tool (sheet, gallery, lightbox, transform, convert) was opened for.
    /// Captured at the click, so nothing that happens while the dialog is open can change
    /// which images the tool works on (Detlef: the buttons dropped the selection).
    tool_files: Vec<PathBuf>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let purge_on_exit = std::env::args().any(|a| a == "--purge");
        let no_cache = std::env::args().any(|a| a == "--no-cache");
        // no parameter: start where the user last was (Detlef), else the working dir
        let explicit = std::env::args().skip(1).find(|a| !a.starts_with("--")).map(PathBuf::from);
        let arg = explicit.unwrap_or_else(|| {
            let saved = settings::load();
            saved.get("last_dir")
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        });

        // passing a file opens its folder with that image already in view mode
        let (root, open_file) = if arg.is_file() {
            (arg.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(".")), Some(arg))
        } else {
            (arg, None)
        };

        let mut app = App {
            root: root.clone(),
            dirs: Vec::new(),
            thumbs: Vec::new(),
            selected: None,
            rx: None,
            preview_rx: None,
            prefetch_rx: None,
            prefetch_inflight: std::collections::HashSet::new(),
            prefetched_for: None,
            verbose: std::env::args().any(|a| a == "--verbose"),
            preview_for: None,
            preview_tex: None,
            preview_dims: (1, 1),
            preview_failed: false,
            loading: 0,
            thumb_stop: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            thumb_px: 150.0, // 33% larger: 4K screens need it (Detlef)
            cache: cache::Cache::new(!no_cache),
            hits: 0,
            misses: 0,
            view_mode: false,
            fit: true,
            slideshow: false,
            slide_secs: 3.0,
            last_advance: Instant::now(),
            descripts: std::collections::HashMap::new(),
            status: String::new(),
            purge_on_exit,
            lv: levels::Params::default(),
            lb_open: std::env::var("DET_VIEW_LIGHTBOX").or_else(|_| std::env::var("ACDVIEW_LIGHTBOX")).is_ok(), // test hook (ours)
            lb_template: lightbox::DEFAULT_TEMPLATE.to_string(),
            lb_sel: std::collections::BTreeSet::new(),
            dir_edit: None,
            view_list: false,
            list_anchor: None,
            list_order: Vec::new(),
            inline_edit: None,
            inline_focus: false,
            inline_sel_len: 0,
            scroll_to_sel: false,
            band_start: None,
            press_pos: None,
            press_dragged: false,
            logged_start: false,
            tile_rects: Vec::new(),
            sheet_for: None,
            fs_only_sel: true,
            path_edit: String::new(),
            path_focus: false,
            path_editing: false,
            path_prev: String::new(),
            sel_anchor: None,
            focus_path: false,
            was_list: false,
            conv_fmt: "png".to_string(),
            gal_px: 220,
            gal_fmt: "JPG".to_string(),
            gal_show_name: true,
            gal_strip_ext: false,
            gal_dialog: false,
            conv_dir: String::new(),
            conv_overwrite: 0,
            conv_remove: false,
            conv_quality: 90,
            cols: [true, true, true, true, true, true, false, false, false, false, false, false],
            exif_cache: std::collections::HashMap::new(),
            list_sort: 0,
            list_asc: true,
            saved_snapshot: String::new(),
            last_save: Instant::now(),
            title_for: None,
            dir_edit_focus: false,
            sheet_cell: 320,
            sheet_cols: 5,
            sheet_per: 0,
            sheet_name: "sheet_###.png".to_string(),
            sheet_dir: String::new(),
            sheet_show_name: true,
            sheet_show_dims: true,
            sheet_show_size: true,
            show_about: false,
            show_keys: false,
            props_path: None,
            dlg_root: None,
            pending_rescan: false,
            pending_scan: None,
            select_after_scan: Vec::new(),
            update_offer: None,
            update_pending: None,
            clip_image: None,
            drives_view: false,
            pane_rect: None,
            last_fit: 1.0,
            pending_scroll: egui::Vec2::ZERO,
            reselect_after_scan: None,
            visible_range: None,
            clip_seq: 0,
            clip_prompted: false,
            update_rx: None,
            update_checked: false,
            dlg_buf: String::new(),
            dlg_buf_focus: false,
            dlg_for: None,
            show_cache: false,
            props_tab: 0,
            tf_ops: [false; 5],
            tf_path: None,
            view_zoom: 1.0,
            dark_ui: true,
            show_hud: false,
            enlarge_small: true,
            bg_task: None,
            bg_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            bg_label: String::new(),
            bg_counter: None,
            bg_total: 0,
            last_out: None,
            lb_order: Vec::new(),
            ok_pending: false,
            theme_mode: 0,
            theme_key: None,
            preview_cache: std::collections::HashMap::new(),
            pc_order: std::collections::VecDeque::new(),
            lv_preview_tex: None,
            lv_preview_dims: (1, 1),
            lv_dirty: false,
            last_lv: Instant::now(),
            lv_pending: false,
            lv_for: None,
            pv_zoom: 1.0,
            pv_for: None,
            clipboard: Vec::new(),
            dlg: None,
            show_options: false,
            opt_tab: 1,
            auto_refresh: true,
            show_left: true,
            show_right: true,
            show_labels: false,
            empty_click_clears: true,
            sel_set: std::collections::BTreeSet::new(),
            show_system: false,
            dir_sig: (0, 0),
            last_poll: Instant::now(),
            rename_tpl: "###".to_string(),
            rename_history: Vec::new(),
            rename_start: 1,
            full_screen: false,
            full_screen_applied: false,
            press_tile: None,
            prev_tile_rects: Vec::new(),
            grid_cols: 1,
            mark_dir: None,
            mark_dir_scroll: false,
            fs_status: false,
            editor_cmd: String::new(),
            editor_pick: Vec::new(),
            fade_secs: 0.35,
            fade_prev: None,
            random_slides: false,
            geo: Vec::new(),
            geo_scale: 1.0,
            geo_on: std::env::var("DET_VIEW_GEO").map(|v| v == "1").unwrap_or(false),
            geo_frame: 0,
            geo_last: String::new(),
            tool_files: Vec::new(),
        };
        // optional starting adjustments, so a preset can be launched and inspected
        for (flag, slot) in [
            ("--gamma", 0u8), ("--black", 1), ("--white", 2),
            ("--brightness", 3), ("--contrast", 4),
        ] {
            let mut it = std::env::args();
            while let Some(a) = it.next() {
                if a == flag {
                    if let Some(v) = it.next() {
                        match slot {
                            0 => app.lv.gamma = v.parse().unwrap_or(app.lv.gamma),
                            1 => app.lv.black = v.parse().unwrap_or(app.lv.black),
                            2 => app.lv.white = v.parse().unwrap_or(app.lv.white),
                            3 => app.lv.brightness = v.parse().unwrap_or(app.lv.brightness),
                            _ => app.lv.contrast = v.parse().unwrap_or(app.lv.contrast),
                        }
                    }
                }
            }
        }
        {
            let mut it = std::env::args();
            while let Some(a) = it.next() {
                if a == "--zoom" {
                    if let Some(v) = it.next() {
                        app.pv_zoom = v.parse().unwrap_or(1.0);
                    }
                }
            }
        }
        app.apply_settings();

        // --theme dark|light|grey|auto for screenshots and for people who want to pin it
        {
            let mut it = std::env::args();
            while let Some(a) = it.next() {
                if a == "--theme" {
                    match it.next().unwrap_or_default().as_str() {
                        "dark" => { app.theme_mode = 1; }
                        "light" => { app.theme_mode = 2; }
                        "grey" | "gray" => { app.theme_mode = 3; }
                        _ => { app.theme_mode = 0; }
                    }
                }
            }
        }
        if std::env::args().any(|a| a == "--options") {
            app.show_options = true;
        }
        // "gallery only": the layout Detlef asked for - maximum space for the grid
        if std::env::args().any(|a| a == "--gallery") {
            app.show_left = false;
            app.show_right = false;
            app.show_labels = true;
        }
        if std::env::args().any(|a| a == "--fullscreen") {
            // full screen means the image, not the browser with the toolbar still on
            app.full_screen = true;
            app.view_mode = true;
            app.full_screen_applied = false;
        }
        // egui's default bar is a thin overlay that fades away; a browser needs a
        // permanent one you can grab and drag for wide jumps.
        {
            let ctx = &cc.egui_ctx;
            ctx.style_mut(|st| {
                st.spacing.scroll.bar_width = 14.0;
                st.spacing.scroll.floating = false;
                st.spacing.scroll.bar_inner_margin = 2.0;
                st.spacing.scroll.bar_outer_margin = 2.0;
            });
        }
        app.lv_pending = app.lv != levels::Params::default();

        app.scan_now(root);
        if let Some(f) = open_file {
            if let Some(idx) = app.thumbs.iter().position(|t| t.path == f) {
                app.selected = Some(idx);
                app.view_mode = true;
            }
        }
        app
    }

    fn dir_sig_set(&self) -> (usize, u64) { self.dir_sig }

    /// Fingerprint of the folder: entry count, newest mtime AND a hash of the names.
    /// A rename in Explorer changes neither of the first two, so it must be in the hash.
    fn dir_sig(&self) -> (usize, u64) {
        use std::hash::{Hash, Hasher};
        let mut count = 0usize;
        let mut newest = 0u64;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            let mut names: Vec<String> = Vec::new();
            for e in rd.flatten() {
                count += 1;
                names.push(e.file_name().to_string_lossy().to_string());
                if let Ok(m) = e.metadata() {
                    if let Ok(t) = m.modified() {
                        if let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) {
                            newest = newest.max(d.as_secs());
                        }
                    }
                }
            }
            names.sort();
            for n in names { n.hash(&mut h); }
        }
        (count, h.finish() ^ newest)
    }

    /// Request a folder load. The work happens at the start of the next frame: doing it
    /// inline freed textures the current frame had already painted, which wgpu rejects
    /// ("Texture ... has been destroyed") - the transform and lightbox crashes.
    fn scan(&mut self, root: PathBuf) {
        self.pending_scan = Some(root);
    }

    fn scan_now(&mut self, root: PathBuf) {
        // selection survives refreshes - remembered by path and restored after rebuild (ours)
        let keep = self.selected.and_then(|i| self.thumbs.get(i)).map(|t| t.path.clone());
        self.root = root.clone();
        self.thumbs.clear();
        self.exif_cache.clear();
        // a new folder starts with nothing selected (Detlef)
        self.sel_set.clear();
        self.tool_files.clear();
        self.list_anchor = None;
        self.selected = None;
        self.hits = 0;
        self.misses = 0;
        // descript.ion is retired (Detlef): XMP or AI-generated keywords are the future
        self.descripts = std::collections::HashMap::new();

        let skip_system = !self.show_system;
        let previous_dirs = self.dirs.clone();
        // NOTE: an empty folder is a valid answer. Treating "no subfolders" as a failed
        // read kept the PREVIOUS folder's list, so the folder you just entered stayed in
        // the pane (Detlef's ERROR1).
        let dir_read = std::fs::read_dir(&root);
        let read_failed = dir_read.is_err();
        self.dirs = dir_read
            .map(|rd| rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter(|e| {
                    if !skip_system { return true; }
                    let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                    // system folders in a drive root look like an accident waiting to happen
                    !(n == "$recycle.bin" || n == "system volume information" || n == "recycler"
                      || n == "recovery" || n == "config.msi" || n == "msocache"
                      || n == "documents and settings" || n == "perflogs")
                })
                .map(|e| e.path())
                .collect())
            .unwrap_or_default();
        // only a real read failure keeps the old list; an empty folder must show empty
        if read_failed {
            self.dirs = previous_dirs;
        }
        // Windows ordering: case-insensitive, underscores and digits first
        self.dirs.sort_by(|a, b| {
            let an = a.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let bn = b.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            an.cmp(&bn)
        });

        let files: Vec<PathBuf> = std::fs::read_dir(&root)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file() && is_image(p)).collect())
            .unwrap_or_default();

        self.thumbs = files
            .iter()
            .map(|p| {
                let md = std::fs::metadata(&p).ok();
                Thumb {
                    bytes: md.as_ref().map(|m| m.len()).unwrap_or(0),
                    modified: md.as_ref().and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()).unwrap_or(0),
                    path: p.clone(), tex: None, dims: (0, 0), failed: false,
                }
            })
            .collect();

        // Jobs carry paths only: cache lookup happens on the worker threads too.
        // Reading every cached PNG on the UI thread blocked the first paint
        // (~44 ms per 150 files here) and scaled badly on large folders.
        let jobs: Vec<Job> = self.thumbs.iter().enumerate()
            .map(|(i, t)| Job { idx: i, path: t.path.clone() })
            .collect();
        if let Some(kp) = &keep {
            self.selected = self.thumbs.iter().position(|t| &t.path == kp);
        }
        if self.selected.is_none() && !self.thumbs.is_empty() {
            self.selected = Some(0);
        }
        // the worker pool is finite: feed it the images nearest the current position
        // first, so the viewport fills before the far end of a 600-image folder
        // the viewport wins: whatever is on screen is decoded first, then the rows
        // immediately around it, then the rest (Detlef: empty tiles while scrolling)
        let (lo, hi) = self.visible_range.unwrap_or_else(|| {
            let c = self.selected.unwrap_or(0);
            (c, c)
        });
        let centre = (lo + hi) / 2;
        let mut jobs = jobs;
        jobs.sort_by_key(|j: &Job| {
            let outside = if j.idx < lo { lo - j.idx } else if j.idx > hi { j.idx - hi } else { 0 };
            (outside, j.idx.abs_diff(centre))
        });
        self.dir_sig = self.dir_sig();
        self.loading = jobs.len();
        self.misses = jobs.len() - self.hits;

        if jobs.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let cache = self.cache.clone();
        // a new folder bumps the generation; workers from the old folder see the
        // mismatch and stop, so the folder you are looking at gets the cores (Detlef)
        let gen = self.thumb_stop.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let stop = self.thumb_stop.clone();
        std::thread::spawn(move || {
            // decode across cores via portable rayon (no GPU specifics) - ours
            jobs.into_par_iter().for_each(|job| {
                if stop.load(std::sync::atomic::Ordering::Relaxed) != gen { return; }
                let Job { idx, path } = job;
                // cache hit: decode the stored PNG (still off the UI thread)
                if let Some((ow, oh, png)) = cache.get(&path) {
                    let msg = match image::load_from_memory(&png) {
                        Ok(img) => {
                            let rgba = img.to_rgba8();
                            let ci = egui::ColorImage::from_rgba_unmultiplied(
                                [rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
                            (idx, Arc::new(ci), (ow, oh), true)
                        }
                        Err(_) => (idx, Arc::new(egui::ColorImage::new([1, 1], egui::Color32::DARK_RED)), (0, 0), true),
                    };
                    let _ = tx.send(msg);
                    return;
                }
                let msg = match legacy::load_thumb(&path).map(|img| {
                    // a raw preview carries the camera rotation in its EXIF; without this
                    // the thumbnails were sideways while full screen was correct (Detlef)
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if legacy::raw::EXTS.contains(&ext.as_str()) {
                        use std::io::Read;
                        if let Ok(mut f) = std::fs::File::open(&path) {
                            let mut head = vec![0u8; 2 * 1024 * 1024];
                            let n = f.read(&mut head).unwrap_or(0);
                            head.truncate(n);
                            let o = legacy::exif::orientation_from_bytes(&head);
                            if o > 1 { return legacy::exif::apply_orientation(img, o); }
                        }
                    }
                    img
                }) {
                    Ok(img) => {
                        let dims = (img.width(), img.height());
                        let th = img.thumbnail(THUMB_MAX, THUMB_MAX).to_rgba8();
                        cache.put(&path, dims.0, dims.1, th.width(), th.height(), th.as_raw());
                        let ci = egui::ColorImage::from_rgba_unmultiplied(
                            [th.width() as usize, th.height() as usize], th.as_raw());
                        (idx, Arc::new(ci), dims, false)
                    }
                    Err(_) => (idx, Arc::new(egui::ColorImage::new([1, 1], egui::Color32::DARK_RED)), (0, 0), false),
                };
                let _ = tx.send(msg);
            });
        });
    }

    fn upload(&mut self, ctx: &egui::Context, i: usize, ci: &egui::ColorImage, dims: (u32, u32)) {
        if let Some(t) = self.thumbs.get_mut(i) {
            if dims == (0, 0) {
                // undecodable: keep tex None so the cell draws the ERR placeholder
                t.failed = true;
                t.tex = None;
                return;
            }
            t.dims = dims;
            t.tex = Some(ctx.load_texture(format!("t{}", i), ci.clone(), egui::TextureOptions::LINEAR));
        }
    }

    fn drain(&mut self, ctx: &egui::Context) {
        let current = self.thumb_stop.load(std::sync::atomic::Ordering::Relaxed);
        let mut done: Vec<(usize, Arc<egui::ColorImage>, (u32, u32), bool)> = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                done.push(msg);
            }
        }
        let _ = current;
        let n = done.len();
        for (i, ci, dims, hit) in done {
            if hit { self.hits += 1; }
            self.upload(ctx, i, &ci, dims);
        }
        self.loading = self.loading.saturating_sub(n);
        if n > 0 {
            ctx.request_repaint();
        }
    }

    /// Load the full image for the preview pane, off the UI thread.
    fn start_preview(&mut self, i: usize) {
        let Some(t) = self.thumbs.get(i) else { return };
        let path = t.path.clone();
        // cached texture from a previous visit: instant, no decode/upload round-trip (ours)
        if let Some((_, tex, w, h)) = self.preview_cache.get(&path).cloned() {
            self.touch_pc(path);
            self.preview_for = Some(i);
            self.preview_tex = Some(tex);
            self.preview_dims = (w, h);
            self.preview_failed = false;
            self.preview_rx = None;
            return;
        }
        let (tx, rx) = channel();
        self.preview_rx = Some(rx);
        self.preview_for = Some(i);
        self.preview_tex = None;
        self.preview_failed = false;
        std::thread::spawn(move || {
            match legacy::load_any(&path) {
                Ok(img) => {
                    let dims = (img.width(), img.height());
                    let small = img.thumbnail(1600, 1600).to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [small.width() as usize, small.height() as usize], small.as_raw());
                    let _ = tx.send((i, Arc::new(ci), dims));
                }
                // signal failure so the pane stops saying "loading"
                Err(_) => {
                    let _ = tx.send((i, Arc::new(egui::ColorImage::new([1, 1], egui::Color32::BLACK)), (0, 0)));
                }
            }
        });
    }

    /// Warm the two images either side of the current one so arrow-key and wheel
    /// navigation in full screen shows the picture instead of "loading" - the thing
    /// that makes the old viewer feel instant.
    fn prefetch_around(&mut self, centre: usize) {
        if self.prefetched_for == Some(centre) { return; }
        // a batch already in flight: let it land, and schedule again on the next move
        // (overwriting the receiver used to discard the results that were being decoded)
        if self.prefetch_rx.is_some() { return; }
        self.prefetched_for = Some(centre);
        if self.thumbs.is_empty() { return; }
        let lo = centre.saturating_sub(2);
        let hi = (centre + 2).min(self.thumbs.len() - 1);
        let mut want: Vec<(usize, PathBuf)> = Vec::new();
        for k in lo..=hi {
            if k == centre { continue; }
            let Some(t) = self.thumbs.get(k) else { continue };
            if self.preview_cache.contains_key(&t.path) { continue; }
            if self.prefetch_inflight.contains(&k) { continue; }
            want.push((k, t.path.clone()));
        }
        if want.is_empty() { return; }
        if self.verbose {
            elog!("[det_view] prefetching {} image(s) around #{}", want.len(), centre + 1);
        }
        let (tx, rx) = channel();
        self.prefetch_rx = Some(rx);
        for (k, path) in want {
            self.prefetch_inflight.insert(k);
            let tx = tx.clone();
            std::thread::spawn(move || {
                if let Ok(img) = legacy::load_any(&path) {
                    let dims = (img.width(), img.height());
                    let small = img.thumbnail(1600, 1600).to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [small.width() as usize, small.height() as usize], small.as_raw());
                    let _ = tx.send((k, Arc::new(ci), dims));
                }
            });
        }
    }

    fn drain_prefetch(&mut self, ctx: &egui::Context) {
        let mut msgs = Vec::new();
        if let Some(rx) = &self.prefetch_rx {
            while let Ok(m) = rx.try_recv() { msgs.push(m); }
        }
        if msgs.is_empty() { return; }
        if self.verbose { elog!("[det_view] prefetch ready: {} image(s) cached", msgs.len()); }
        for (k, ci, dims) in msgs {
            self.prefetch_inflight.remove(&k);
            let tex = ctx.load_texture(
                format!("prefetch{}", k), (*ci).clone(), egui::TextureOptions::LINEAR);
            if let Some(t) = self.thumbs.get(k) {
                self.preview_cache.insert(t.path.clone(), (ci, tex.clone(), dims.0, dims.1));
                self.touch_pc(t.path.clone());
            }
            // the user is already looking at this one: show it now
            if self.selected == Some(k) && self.preview_tex.is_none() && self.preview_rx.is_none() {
                self.preview_tex = Some(tex);
                self.preview_dims = dims;
                self.preview_for = Some(k);
            }
        }
        ctx.request_repaint();
    }

    fn drain_preview(&mut self, ctx: &egui::Context) {
        let mut got = None;
        if let Some(rx) = &self.preview_rx {
            if let Ok(m) = rx.try_recv() {
                got = Some(m);
            }
        }
        if let Some((i, ci, dims)) = got {
            if dims == (0, 0) {
                self.preview_failed = true;
                self.preview_tex = None;
                self.preview_rx = None;
                ctx.request_repaint();
                return;
            }
            self.preview_dims = dims;
            let tex = ctx.load_texture(
                format!("preview{}", i), (*ci).clone(), egui::TextureOptions::LINEAR);
            if let Some(t) = self.thumbs.get(i) {
                self.preview_cache.insert(t.path.clone(), (ci, tex.clone(), dims.0, dims.1));
                self.touch_pc(t.path.clone()); // LRU cap 12 - dropped handles free their GPU texture
            }
            self.preview_tex = Some(tex);
            self.lv_dirty = true; // live box base may have arrived with this image (ours)
            self.preview_rx = None;
            ctx.request_repaint();
        }
    }

    /// LRU bookkeeping for the preview texture cache (ours).
    fn touch_pc(&mut self, path: PathBuf) {
        self.pc_order.retain(|p| p != &path);
        self.pc_order.push_back(path);
        while self.pc_order.len() > 12 {
            if let Some(old) = self.pc_order.pop_front() {
                self.preview_cache.remove(&old);
            }
        }
    }

    /// Apply the tested levels LUT to an egui ColorImage - same map_value math as apply().
    fn lv_apply_ci(ci: &egui::ColorImage, p: &levels::Params) -> egui::ColorImage {
        let mut out = egui::ColorImage::new([ci.size[0], ci.size[1]], egui::Color32::BLACK);
        for (o, s) in out.pixels.iter_mut().zip(ci.pixels.iter()) {
            *o = egui::Color32::from_rgba_unmultiplied(
                levels::map_value(s.r(), p),
                levels::map_value(s.g(), p),
                levels::map_value(s.b(), p),
                s.a(),
            );
        }
        out
    }

    /// Recompute the adjusted preview from a base image.
    /// Falls back to decoding the file when the preview cache has nothing yet,
    /// which is what made the sliders silently do nothing before.
    fn lv_refresh(&mut self, ctx: &egui::Context) {
        let Some(path) = self.sel_path() else { return };
        let base: Option<std::sync::Arc<egui::ColorImage>> =
            if let Some((ci, _, _, _)) = self.preview_cache.get(&path) {
                Some(ci.clone())
            } else {
                legacy::load_any(&path).ok().map(|img| {
                    let small = img.thumbnail(1024, 1024).to_rgba8();
                    std::sync::Arc::new(egui::ColorImage::from_rgba_unmultiplied(
                        [small.width() as usize, small.height() as usize], small.as_raw()))
                })
            };
        let Some(base) = base else { return };
        let applied = Self::lv_apply_ci(&base, &self.lv);
        self.lv_preview_dims = (applied.size[0] as u32, applied.size[1] as u32);
        self.lv_preview_tex = Some(ctx.load_texture("lvpreview", applied, egui::TextureOptions::LINEAR));
        self.lv_dirty = false;
    }

    /// A key press straight from the frame's raw input. Widgets such as TextEdit call
    /// consume_key() and remove the event from the derived list, which is why DEL and
    /// CTRL+C died while a field had focus. The raw list cannot be consumed.
    fn raw_key(ctx: &egui::Context, key: egui::Key, need_ctrl: bool) -> bool {
        ctx.input(|i| i.raw.events.iter().any(|e| match e {
            egui::Event::Key { key: k, pressed: true, modifiers, .. } => {
                *k == key && (!need_ctrl || modifiers.command)
            }
            _ => false,
        }))
    }

    /// Copy files from the clipboard into the current folder, refusing to overwrite.
    fn paste_into_root(&mut self, files: &[std::path::PathBuf]) {
        let (mut done, mut skipped) = (0usize, 0usize);
        for src in files {
            let Some(name) = src.file_name() else { skipped += 1; continue };
            let dst = self.root.join(name);
            if dst == *src { skipped += 1; continue; }
            if dst.exists() { skipped += 1; continue; }
            if std::fs::copy(src, &dst).is_ok() { done += 1 } else { skipped += 1 }
        }
        self.status = format!("pasted {} file(s), {} skipped", done, skipped);
        let root = self.root.clone();
        self.scan(root);
        // Explorer leaves the pasted items selected; remember them for the next scan
        self.select_after_scan = files.iter()
            .map(|f| self.root.join(f.file_name().unwrap_or_default()))
            .collect();
    }

    /// Append a line to %APPDATA%\det_view\input.log when DET_VIEW_INPUT_LOG is set.
    /// Written facts beat guesses: this records what the window actually received.
    fn input_log(msg: &str) {
        if std::env::var_os("DET_VIEW_INPUT_LOG").is_none() { return; }
        let Some(base) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else { return };
        let dir = base.join("det_view");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("input.log")) {
            use std::io::Write;
            let _ = writeln!(f, "{} {}", Self::stamp(), msg);
        }
    }

    fn stamp() -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("[{:05}]", now % 100000)
    }

    /// True while CTRL+V is physically held. egui-winit only emits Event::Paste when the
    /// clipboard contains text, so a clipboard full of files produced no event at all and
    /// CTRL+V looked dead (drag-and-drop worked, which proved the copy code was fine).
    #[cfg(windows)]
    fn ctrl_v_held() -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_V};
        unsafe {
            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
            let v = (GetAsyncKeyState(VK_V as i32) as u16) & 0x8000 != 0;
            ctrl && v
        }
    }

    #[cfg(not(windows))]
    fn ctrl_v_held() -> bool { false }


    /// The next number not already used in this folder - so a series never collides on
    /// the first try (Detlef: "change START AT to the next available value").
    fn next_free_start(&self) -> u32 {
        let mut highest = 0u32;
        for t in &self.thumbs {
            let name = t.path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let digits: String = name.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.chars().rev().collect::<String>().parse::<u32>() {
                highest = highest.max(n);
            }
        }
        highest + 1
    }

    /// Ask GitHub for the newest release. \`announce\` also reports "up to date".
    fn check_updates(&mut self, announce: bool) {
        self.status = "checking for updates...".into();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::latest());
        });
        match rx.recv_timeout(std::time::Duration::from_secs(12)) {
            Ok(Ok(latest)) => {
                let current = env!("CARGO_PKG_VERSION");
                let skipped = settings::load().get("skipped_update")
                    .map(|v| v == latest.tag.as_str()).unwrap_or(false);
                if update::is_newer(&latest.tag, current) && (announce || !skipped) {
                    if skipped {
                        self.status = format!("{} is available (previously skipped)", latest.tag);
                    }
                    self.update_offer = Some(latest.url.clone());
                    self.dlg = Some(Dlg::UpdateOffer(latest.tag.clone(), latest.url.clone()));
                    self.status = format!("update available: {}", latest.tag);
                } else if announce {
                    self.dlg = Some(Dlg::Notice(format!(
                        "DET_VIEW {} is the newest version.", current)));
                    self.status = "up to date".into();
                } else {
                    self.status = "up to date".into();
                }
            }
            Ok(Err(e)) => {
                if announce {
                    self.dlg = Some(Dlg::Notice(format!("Could not check for updates: {e}")));
                }
                self.status = format!("update check failed: {e}");
            }
            Err(_) => {
                if announce {
                    self.dlg = Some(Dlg::Notice("The update check timed out.".into()));
                }
                self.status = "update check timed out".into();
            }
        }
    }

    /// clipboard-YYYYMMDD-HHMMSS.png, so two screenshots do not collide.
    fn default_clip_name(&self) -> String {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let (y, mo, d, h, mi, s) = Self::civil_from_unix(secs);
        format!("clipboard-{:04}{:02}{:02}-{:02}{:02}{:02}.png", y, mo, d, h, mi, s)
    }

    fn civil_from_unix(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
        let days = (secs / 86_400) as i64;
        let rem = (secs % 86_400) as u32;
        let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
        // Howard Hinnant's civil_from_days
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        ((if m <= 2 { y + 1 } else { y }), m, d, h, mi, s)
    }

    /// Every drive letter that exists, the way Explorer lists them.
    fn drives() -> Vec<char> {
        ('A'..='Z')
            .filter(|c| std::path::Path::new(&format!("{}:\\", c)).exists())
            .collect()
    }

    /// First number whose generated name is still free - counting only names this
    /// template would produce, so "AAA###" starts at 001 even if 800_7995.NEF exists.
    fn lightbox_next_free(&self, tmpl: &str) -> u32 {
        for n in 1..100_000usize {
            let name = lightbox::apply_template("", tmpl, n, 1);
            let taken = self.thumbs.iter().any(|t| {
                t.path.file_name().map(|f| f.to_string_lossy() == name).unwrap_or(false)
            });
            if !taken { return n as u32; }
        }
        1
    }

    fn step(&mut self, delta: i32) {
        if self.thumbs.is_empty() {
            return;
        }
        if self.view_list && !self.list_order.is_empty() {
            let pos = self.selected
                .and_then(|s| self.list_order.iter().position(|i| *i == s))
                .unwrap_or(0) as i32;
            let next = (pos + delta).rem_euclid(self.list_order.len() as i32) as usize;
            self.sel_set.clear();
            self.scroll_to_sel = true;
            self.selected = Some(self.list_order[next]);
            self.preview_for = None;
            return;
        }
        // only in full screen does next/prev walk the selection; in the grid it must
        // walk the folder. With a clicked image the old check cycled one item - which
        // made the arrow keys look dead (Detlef, three times)
        if self.view_mode && self.fs_only_sel && self.sel_set.len() > 1 {
            let sel: Vec<usize> = self.sel_set.iter().copied().collect();
            let pos = sel.iter().position(|i| Some(*i) == self.selected).unwrap_or(0) as i32;
            let next = (pos + delta).rem_euclid(sel.len() as i32) as usize;
            self.sel_set.clear();
            self.sel_set.insert(sel[next]);
            self.selected = Some(sel[next]);
            self.preview_for = None;
            self.scroll_to_sel = true;
            return;
        }
        let cur = self.selected.unwrap_or(0) as i32;
        let next = (cur + delta).rem_euclid(self.thumbs.len() as i32);
        // a plain move is a single selection: leaving sel_set populated made the
        // "current" image appear stuck (Detlef)
        self.sel_set.clear();
        self.scroll_to_sel = true;
        self.selected = Some(next as usize);
    }

    /// UP / DOWN move by a whole row in the thumbnail grid; in the list and in full
    /// screen they are the same one-item step as LEFT and RIGHT (Detlef: UP moved the
    /// selection sideways).
    fn step_rows(&mut self, rows: i32) {
        if self.view_mode || self.view_list {
            self.step(rows);
        } else {
            let cols = self.grid_cols.max(1) as i32;
            self.step(rows * cols);
        }
    }

    /// One cursor move plus the modifier bookkeeping (SHIFT extends, CTRL adds).
    fn nav_move(&mut self, ctx: &egui::Context, rows: Option<i32>, cols: i32) {
        let shift = ctx.input(|i| i.modifiers.shift);
        let from = self.sel_anchor.or(self.selected);
        match rows {
            Some(r) => self.step_rows(r),
            None => self.step(cols),
        }
        if shift {
            if let (Some(a), Some(b)) = (from, self.selected) {
                // keep the anchor fixed and rebuild the range in VISUAL order
                self.select_visual_range(a, b);
                self.sel_anchor = Some(a);
            }
        } else if ctx.input(|i| i.modifiers.command) {
            // CTRL: keep what was selected and add the item the cursor lands on
            if let Some(b) = self.selected { self.sel_set.insert(b); }
        } else {
            self.sel_anchor = self.selected;
        }
        self.last_advance = Instant::now();
    }

    /// Select the visual span between two items (list view) or the index span (grid).
    fn select_visual_range(&mut self, a: usize, b: usize) {
        if self.view_list && !self.list_order.is_empty() {
            let pa = self.list_order.iter().position(|i| *i == a).unwrap_or(0);
            let pb = self.list_order.iter().position(|i| *i == b).unwrap_or(0);
            let (lo, hi) = if pa <= pb { (pa, pb) } else { (pb, pa) };
            self.sel_set.clear();
            for k in lo..=hi { if let Some(i) = self.list_order.get(k) { self.sel_set.insert(*i); } }
        } else {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            self.sel_set.clear();
            for k in lo..=hi { self.sel_set.insert(k); }
        }
    }

    fn sel_indices(&self) -> Vec<usize> {
        if self.sel_set.is_empty() {
            self.selected.into_iter().collect()
        } else {
            self.sel_set.iter().copied().collect()
        }
    }

    /// every selected file, in on-screen order
    fn sel_paths(&self) -> Vec<PathBuf> {
        self.sel_indices().iter()
            .filter_map(|i| self.thumbs.get(*i))
            .map(|t| t.path.clone())
            .collect()
    }

    fn sel_path(&self) -> Option<PathBuf> {
        self.selected.and_then(|i| self.thumbs.get(i)).map(|t| t.path.clone())
    }

    fn do_flip_sel(&mut self, vertical: bool) {
        // every selected image, not just the first one (Detlef)
        let paths = self.sel_paths();
        if paths.is_empty() { return; }
        let (mut done, mut failed) = (0usize, 0usize);
        let mut last_err = String::new();
        for p in &paths {
            match legacy::load_any(p).and_then(|img| {
                flip::apply(&img, vertical).save(p).map_err(|e| e.to_string())
            }) {
                Ok(()) => { done += 1; self.preview_cache.remove(p); }
                Err(e) => { failed += 1; last_err = e; }
            }
        }
        self.preview_for = None;
        self.lv_dirty = true;
        self.pending_rescan = true;
        // keep the same files selected after the reload (Detlef)
        self.select_after_scan = self.sel_set.iter()
            .filter_map(|i| self.thumbs.get(*i).map(|t| t.path.clone()))
            .collect();
        self.status = if failed == 0 {
            format!("{} {} image(s)", if vertical { "flipped" } else { "mirrored" }, done)
        } else {
            format!("{} done, {} failed: {}", done, failed, last_err)
        };
    }

    fn do_levels_apply(&mut self) {
        let Some(p) = self.sel_path() else { return };
        if let Err(e) = levels::validate(&self.lv) { self.status = e; return; }
        let img = match legacy::load_any(&p) { Ok(i) => i, Err(e) => { self.status = e; return } };
        let buf = img.to_rgb8().clone();
        let out = match levels::apply(&buf, &self.lv) { Ok(o) => o, Err(e) => { self.status = e; return } };
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let dst = p.parent().unwrap().join(format!("{stem}.levels.png"));
        match image::DynamicImage::ImageRgb8(out).save(&dst) {
            Ok(()) => { self.status = format!("levels -> {}", dst.file_name().unwrap_or_default().to_string_lossy()); self.lv_dirty = true; let root = self.root.clone(); self.scan(root); }
            Err(e) => self.status = format!("levels failed: {e}"),
        }
    }

    /// Capture the files a tool should work on: the selection, or the whole folder when
    /// nothing is picked. Called when the tool is opened, never while it runs.
    fn tool_scope(&mut self) {
        let sel = self.sel_paths();
        self.tool_files = if sel.is_empty() { self.action_files() } else { sel };
    }

    /// The last image a slide show may show.
    fn show_last_index(&self) -> usize {
        if self.sel_set.len() > 1 {
            self.sel_set.iter().next_back().copied().unwrap_or(0)
        } else {
            self.thumbs.len().saturating_sub(1)
        }
    }

    fn action_files(&self) -> Vec<PathBuf> {
        // same deterministic filename order as the CLI commands
        let mut v: Vec<PathBuf> = self.thumbs.iter().map(|t| t.path.clone()).collect();
        v.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        v
    }

    /// Format conversion for the selection (or the whole folder when nothing is
    /// selected). Runs on a worker thread: the old ACDSee dialog this mirrors could
    /// sit on 200 files for a while.
    fn do_convert(&mut self) {
        // one selected file converts that file; nothing selected converts the folder
        let mut files = if self.tool_files.is_empty() { self.action_files() } else { self.tool_files.clone() };
        if files.is_empty() { files = self.action_files(); }
        if files.is_empty() { self.status = "nothing to convert".into(); return; }
        let fmt = self.conv_fmt.clone();
        let dir = if self.conv_dir.trim().is_empty() { self.root.clone() } else { std::path::PathBuf::from(self.conv_dir.trim()) };
        let overwrite = self.conv_overwrite;
        let remove_orig = self.conv_remove;
        let quality = self.conv_quality.clamp(1, 100);
        self.bg_cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let cancel_conv = self.bg_cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        self.bg_counter = Some(counter.clone());
        self.bg_total = files.len();
        self.bg_label = format!("converting {} image(s) to {}...", files.len(), fmt.to_uppercase());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&dir);
            let image_fmt = match fmt.as_str() {
                "jpg" | "jpeg" => image::ImageFormat::Jpeg,
                "bmp" => image::ImageFormat::Bmp,
                "gif" => image::ImageFormat::Gif,
                "tif" | "tiff" => image::ImageFormat::Tiff,
                "webp" => image::ImageFormat::WebP,
                _ => image::ImageFormat::Png,
            };
            let (mut done, mut skipped, mut failed) = (0usize, 0usize, 0usize);
            let mut first: Option<std::path::PathBuf> = None;
            for src in &files {
                if cancel_conv.load(std::sync::atomic::Ordering::Relaxed) { break; }
                let counter = counter.clone();
                let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let dst = dir.join(format!("{}.{}", stem, if fmt == "jpeg" { "jpg" } else { &fmt }));
                if dst == *src { skipped += 1; counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed); continue; }
                if dst.exists() {
                    if overwrite == 2 { skipped += 1; counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed); continue; }
                    if overwrite == 0 { skipped += 1; counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed); continue; } // "ask" skips; nothing prompts in a worker
                }
                let img = match legacy::load_any(src) { Ok(i) => i, Err(_) => { failed += 1; continue } };
                let rgb = img.to_rgb8();
                let saved = (|| -> Result<(), String> {
                    if image_fmt == image::ImageFormat::WebP {
                        // the image crate only writes WebP losslessly; libwebp honours the slider
                        let rgba = image::DynamicImage::ImageRgb8(rgb.clone()).to_rgba8();
                        let enc = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height());
                        let mem = enc.encode(quality as f32);
                        return std::fs::write(&dst, &*mem).map_err(|e| e.to_string());
                    }
                    let mut f = std::fs::File::create(&dst).map_err(|e| e.to_string())?;
                    if image_fmt == image::ImageFormat::Jpeg {
                        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality);
                        enc.encode_image(&rgb).map_err(|e| e.to_string())
                    } else {
                        image::DynamicImage::ImageRgb8(rgb).write_to(&mut f, image_fmt).map_err(|e| e.to_string())
                    }
                })();
                match saved {
                    Ok(()) => {
                        done += 1;
                        if first.is_none() { first = Some(dst.clone()); }
                        if remove_orig { let _ = std::fs::remove_file(src); }
                    }
                    Err(_) => failed += 1,
                }
                counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            let msg = format!("converted {} -> {} images in {} ({} skipped, {} failed)",
                              fmt.to_uppercase(), done, dir.display(), skipped, failed);
            let _ = tx.send((msg, first));
        });
        self.bg_task = Some(rx);
    }

    /// Contact sheet with options (size, columns, images per sheet, file name with a
    /// counter, output folder). Runs on a worker thread: on a small machine the old
    /// version froze the window with no feedback.
    /// Everything worth remembering between runs.
    fn settings_map(&self) -> std::collections::HashMap<String, String> {
        let mut m = std::collections::HashMap::new();
        m.insert("theme".to_string(), self.theme_mode.to_string());
        m.insert("thumb_px".to_string(), format!("{:.0}", self.thumb_px));
        m.insert("show_left".to_string(), (self.show_left as u8).to_string());
        m.insert("show_right".to_string(), (self.show_right as u8).to_string());
        m.insert("show_labels".to_string(), (self.show_labels as u8).to_string());
        m.insert("show_system".to_string(), (self.show_system as u8).to_string());
        m.insert("empty_click_clears".to_string(), (self.empty_click_clears as u8).to_string());
        m.insert("purge_on_exit".to_string(), (self.purge_on_exit as u8).to_string());
        m.insert("fit".to_string(), (self.fit as u8).to_string());
        m.insert("slide_secs".to_string(), format!("{:.1}", self.slide_secs));
        m.insert("fs_status".to_string(), (self.fs_status as u8).to_string());
        m.insert("random_slides".to_string(), (self.random_slides as u8).to_string());
        m.insert("editor_cmd".to_string(), self.editor_cmd.clone());
        m.insert("sheet_cell".to_string(), self.sheet_cell.to_string());
        m.insert("sheet_cols".to_string(), self.sheet_cols.to_string());
        m.insert("sheet_per".to_string(), self.sheet_per.to_string());
        m.insert("sheet_name".to_string(), self.sheet_name.clone());
        m.insert("sheet_dir".to_string(), self.sheet_dir.clone());
        m.insert("sheet_show_name".to_string(), (self.sheet_show_name as u8).to_string());
        m.insert("sheet_show_dims".to_string(), (self.sheet_show_dims as u8).to_string());
        m.insert("sheet_show_size".to_string(), (self.sheet_show_size as u8).to_string());
        m.insert("rename_tpl".to_string(), self.rename_tpl.clone());
        m.insert("rename_history".to_string(), self.rename_history.join("\u{1}"));
        m.insert("rename_start".to_string(), self.rename_start.to_string());
        m.insert("lb_template".to_string(), self.lb_template.clone());
        m.insert("view_list".to_string(), (self.view_list as u8).to_string());
        m.insert("conv_fmt".to_string(), self.conv_fmt.clone());
        m.insert("gal_px".to_string(), self.gal_px.to_string());
        m.insert("gal_fmt".to_string(), self.gal_fmt.clone());
        m.insert("gal_show_name".to_string(), (self.gal_show_name as u8).to_string());
        m.insert("gal_strip_ext".to_string(), (self.gal_strip_ext as u8).to_string());
        m.insert("conv_dir".to_string(), self.conv_dir.clone());
        m.insert("conv_overwrite".to_string(), self.conv_overwrite.to_string());
        m.insert("conv_remove".to_string(), (self.conv_remove as u8).to_string());
        m.insert("conv_quality".to_string(), self.conv_quality.to_string());
        m.insert("enlarge_small".to_string(), (self.enlarge_small as u8).to_string());
        m.insert("last_dir".to_string(), self.root.display().to_string());
        m.insert("cols".to_string(), self.cols.iter().map(|c| if *c { "1" } else { "0" }).collect::<String>());
        m.insert("list_sort".to_string(), self.list_sort.to_string());
        m
    }

    /// Restore the saved layout. Called before command line flags, so an explicit
    /// --theme or --gallery on the command line still wins.
    fn apply_settings(&mut self) {
        let m = settings::load();
        if m.is_empty() { return; }
        let num = |k: &str| m.get(k).and_then(|v| v.parse::<u32>().ok());
        if let Some(v) = num("theme") { self.theme_mode = v as u8; }
        if let Some(v) = num("thumb_px") { self.thumb_px = v as f32; }
        if let Some(v) = num("show_left") { self.show_left = v == 1; }
        if let Some(v) = num("show_right") { self.show_right = v == 1; }
        if let Some(v) = num("show_labels") { self.show_labels = v == 1; }
        if let Some(v) = num("show_system") { self.show_system = v == 1; }
        if let Some(v) = num("empty_click_clears") { self.empty_click_clears = v == 1; }
        if let Some(v) = num("purge_on_exit") { self.purge_on_exit = v == 1; }
        if let Some(v) = num("fit") { self.fit = v == 1; }
        if let Some(v) = m.get("slide_secs").and_then(|v| v.parse::<f32>().ok()) { self.slide_secs = v; }
        if let Some(v) = num("fs_status") { self.fs_status = v == 1; }
        if let Some(v) = num("random_slides") { self.random_slides = v == 1; }
        if let Some(v) = m.get("editor_cmd") { self.editor_cmd = v.clone(); }
        if let Some(v) = num("sheet_cell") { self.sheet_cell = v; }
        if let Some(v) = num("sheet_cols") { self.sheet_cols = v; }
        if let Some(v) = num("sheet_per") { self.sheet_per = v as usize; }
        if let Some(v) = m.get("sheet_name") { self.sheet_name = v.clone(); }
        if let Some(v) = m.get("sheet_dir") { self.sheet_dir = v.clone(); }
        if let Some(v) = num("sheet_show_name") { self.sheet_show_name = v == 1; }
        if let Some(v) = num("sheet_show_dims") { self.sheet_show_dims = v == 1; }
        if let Some(v) = num("sheet_show_size") { self.sheet_show_size = v == 1; }
        if let Some(v) = m.get("rename_tpl") { self.rename_tpl = v.clone(); }
        if let Some(v) = m.get("rename_history") {
            self.rename_history = v.split('\u{1}').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
        }
        if let Some(v) = num("rename_start") { self.rename_start = v; }
        if let Some(v) = m.get("lb_template") { self.lb_template = v.clone(); }
        if let Some(v) = num("view_list") { self.view_list = v == 1; }
        if let Some(v) = m.get("conv_fmt") { self.conv_fmt = v.clone(); }
        if let Some(v) = num("gal_px") { self.gal_px = v.clamp(80, 800); }
        if let Some(v) = m.get("gal_fmt") { self.gal_fmt = v.clone(); }
        if let Some(v) = num("gal_show_name") { self.gal_show_name = v == 1; }
        if let Some(v) = num("gal_strip_ext") { self.gal_strip_ext = v == 1; }
        if let Some(v) = m.get("conv_dir") { self.conv_dir = v.clone(); }
        if let Some(v) = num("conv_overwrite") { self.conv_overwrite = v as u8; }
        if let Some(v) = num("conv_remove") { self.conv_remove = v == 1; }
        if let Some(v) = num("conv_quality") { self.conv_quality = v.clamp(1, 100) as u8; }
        if let Some(v) = num("enlarge_small") { self.enlarge_small = v == 1; }
        if let Some(v) = m.get("cols") {
            let flags: Vec<char> = v.chars().collect();
            for (i, slot) in self.cols.iter_mut().enumerate() {
                if let Some(c) = flags.get(i) { *slot = *c == '1'; }
            }
        }
        if let Some(v) = num("list_sort") { self.list_sort = v as u8; }
        self.saved_snapshot = format!("{:?}", {
            let mut v: Vec<(String, String)> = self.settings_map().into_iter().collect();
            v.sort();
            v
        });
    }

    /// Save as you go: anything that changed is written within a second.
    fn save_settings_if_changed(&mut self) {
        let map = self.settings_map();
        let mut sorted: Vec<(String, String)> = map.clone().into_iter().collect();
        sorted.sort();
        let snap = format!("{:?}", sorted);
        if snap != self.saved_snapshot && self.last_save.elapsed() > std::time::Duration::from_millis(800) {
            settings::save(&map);
            self.saved_snapshot = snap;
            self.last_save = Instant::now();
        }
    }

    /// Details view: folders and images as sortable rows. Columns beyond the file
    /// facts are camera data (EXIF), parsed on demand and cached per file.
    fn render_list(&mut self, ui: &mut egui::Ui) {
        let text_col = ui.visuals().text_color();
        let weak_col = ui.visuals().weak_text_color();
        const HEADERS: [(usize, &str); 12] = [
            (0, "Name"), (1, "Size"), (2, "Type"), (3, "Modified"), (4, "Image properties"),
            (5, "Description"), (6, "Camera"), (7, "Lens"), (8, "ISO"), (9, "Aperture"),
            (10, "Shutter"), (11, "Focal"),
        ];
        let mut new_sort: Option<u8> = None;
        ui.horizontal(|ui| {
            for (col, label) in HEADERS {
                if col != 0 && !self.cols[col] { continue; }
                let arrow = if self.list_sort == col as u8 { if self.list_asc { "  ^" } else { "  v" } } else { "" };
                if ui.button(format!("{}{}", label, arrow)).clicked() { new_sort = Some(col as u8); }
            }
            ui.menu_button("columns", |ui| {
                for (col, label) in HEADERS {
                    if col == 0 { continue; }
                    ui.checkbox(&mut self.cols[col], label);
                }
            });
        });
        ui.separator();
        if let Some(col) = new_sort {
            if self.list_sort == col { self.list_asc = !self.list_asc; } else { self.list_sort = col; self.list_asc = true; }
        }
        let mut goto: Option<PathBuf> = None;
        let mut open_img: Option<usize> = None;
        let sort = self.list_sort;
        let asc = self.list_asc;
        let descs = self.descripts.clone();
        let cols = self.cols;
        let want_exif = cols[6] || cols[7] || cols[8] || cols[9] || cols[10] || cols[11];

        // one pass to fetch what the rows need (only when those columns are visible)
        let tex_by_row: Vec<Option<egui::TextureHandle>> = self.thumbs.iter().map(|t| t.tex.clone()).collect();
        let mut rows: Vec<(usize, String, u64, u64, String, (u32, u32), String, legacy::exif::Summary)> =
            self.thumbs.iter().enumerate().map(|(i, t)| {
                let name = t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let ext = t.path.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
                let key = name.to_ascii_lowercase();
                let ex = if want_exif {
                    if let Some(c) = self.exif_cache.get(&t.path) { c.clone() }
                    else {
                        let got = legacy::exif::summary_from_path(&t.path);
                        self.exif_cache.insert(t.path.clone(), got.clone());
                        got
                    }
                } else {
                    legacy::exif::Summary::default()
                };
                (i, name, t.bytes, t.modified, ext, t.dims, descs.get(&key).cloned().unwrap_or_default(), ex)
            }).collect();

        match sort {
            1 => rows.sort_by(|a, b| a.2.cmp(&b.2)),
            2 => rows.sort_by(|a, b| a.4.cmp(&b.4)),
            3 => rows.sort_by(|a, b| a.3.cmp(&b.3)),
            4 => rows.sort_by(|a, b| (a.5.0 * a.5.1).cmp(&(b.5.0 * b.5.1))),
            5 => rows.sort_by(|a, b| a.6.cmp(&b.6)),
            6 => rows.sort_by(|a, b| camera_label(&a.7).cmp(&camera_label(&b.7))),
            8 => rows.sort_by(|a, b| a.7.iso.cmp(&b.7.iso)),
            9 => rows.sort_by(|a, b| a.7.f_number.partial_cmp(&b.7.f_number).unwrap_or(std::cmp::Ordering::Equal)),
            10 => rows.sort_by(|a, b| a.7.exposure.partial_cmp(&b.7.exposure).unwrap_or(std::cmp::Ordering::Equal)),
            11 => rows.sort_by(|a, b| a.7.focal.partial_cmp(&b.7.focal).unwrap_or(std::cmp::Ordering::Equal)),
            _ => rows.sort_by(|a, b| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase())),
        }
        if !asc { rows.reverse(); }

        let mut ctx_act_list: Option<Act> = None;
        let mut empty_act_list: Option<Act> = None;
        let mut drag_out: Option<Vec<PathBuf>> = None;
        let mut ctx_menu_convert = false;
        let mut ctx_menu_props = false;
        let mut anchor: Option<usize> = self.list_anchor;
        // remember the order the rows are drawn in: UP/DOWN must walk the visible list
        self.list_order = rows.iter().map(|r| r.0).collect();
        self.tile_rects.clear();
        let pane_rect = ui.available_rect_before_wrap();
        let list_w = ui.available_width();
        let bg = ui.interact(pane_rect, egui::Id::new("list_bg"), egui::Sense::click_and_drag());
        egui::ScrollArea::vertical()
            .auto_shrink([false, false]) // bar at the pane edge, not hugging the last column
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .drag_to_scroll(false)
            .show(ui, |ui| {
                egui::Grid::new("detail_rows").striped(true).num_columns(12).spacing([18.0, 3.0]).show(ui, |ui| {
                    // ".." first, so the parent folder is always reachable
                    if let Some(parent) = self.root.parent().map(|p| p.to_path_buf()) {
                        let up = ui.horizontal(|ui| {
                            Self::draw_icon(ui, 0);
                            ui.selectable_label(false, "..")
                        }).inner;
                        if up.clicked() { goto = Some(parent.clone()); }
                        if up.double_clicked() { goto = Some(parent); }
                        for col in 1..12 { if cols[col] { ui.label(""); } }
                        ui.end_row();
                    }
                    for d in &self.dirs {
                        let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let w = 230.0_f32;
                        let resp = Self::pane_row(ui, 0, &name, w, self.dark_ui, false);
                        if resp.clicked() { goto = Some(d.clone()); }
                        if resp.double_clicked() { goto = Some(d.clone()); }
                        for col in 1..12 { if cols[col] { ui.label(""); } }
                        ui.end_row();
                    }
                    for (i, name, bytes, modified, ext, dims, desc, ex) in &rows {
                        let sel = is_sel_now(*i, &self.sel_set, self.selected);
                        let resp = ui.selectable_label(sel, name.clone());
                        if resp.hovered() && self.inline_edit.is_none() {
                            if let Some(tex) = tex_by_row.get(*i).cloned().flatten() {
                                if let Some(pos) = ui.ctx().pointer_hover_pos() {
                                    egui::Area::new(egui::Id::new("hover_preview"))
                                        .order(egui::Order::Tooltip)
                                        .fixed_pos(pos + egui::vec2(18.0, 18.0))
                                        .show(ui.ctx(), |ui| {
                                            egui::Frame::popup(&ui.ctx().style()).show(ui, |ui| {
                                                ui.add(egui::Image::new((tex.id(), tex.size_vec2()))
                                                    .max_size(egui::vec2(200.0, 160.0)));
                                            });
                                        });
                                }
                            }
                        }
                        if sel && self.scroll_to_sel {
                            // keep the current image in sight when switching views
                            ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
                            self.scroll_to_sel = false;
                        }
                        // remember which tiles are actually on screen, so decoding can
                        // follow the viewport instead of the selection (600 raw files)
                        if let Some(pr) = self.pane_rect {
                            if pr.intersects(resp.rect) {
                                let (lo, hi) = self.visible_range.unwrap_or((*i, *i));
                                self.visible_range = Some((lo.min(*i), hi.max(*i)));
                            }
                        }
                        // a full-width hit box, so the band can find this row
                        self.tile_rects.push((*i, egui::Rect::from_min_max(
                            egui::pos2(resp.rect.left(), resp.rect.top() - 1.0),
                            egui::pos2(resp.rect.left() + list_w, resp.rect.bottom() + 1.0))));
                        if resp.clicked() {
                            let mods = ui.input(|ii| ii.modifiers);
                            if !mods.shift && !mods.command { self.sel_anchor = Some(*i); }
                            if mods.shift {
                                // shift extends from the anchor, as in every file list
                                let a = anchor.unwrap_or(*i);
                                self.sel_set.clear();
                                for k in a.min(*i)..=a.max(*i) { self.sel_set.insert(k); }
                            } else if mods.command {
                                if self.sel_set.contains(i) { self.sel_set.remove(i); } else { self.sel_set.insert(*i); }
                                anchor = Some(*i);
                            } else {
                                self.sel_set.clear();
                                self.sel_set.insert(*i);
                                anchor = Some(*i);
                            }
                            self.selected = Some(*i);
                        }
                        // right-click selects before the menu opens
                        if resp.secondary_clicked() && !sel {
                            self.selected = Some(*i);
                            self.sel_set.clear();
                            self.sel_set.insert(*i);
                            anchor = Some(*i);
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Open").clicked() { open_img = Some(*i); ui.close_menu(); }
                            if ui.button("Slide Show").clicked() { ctx_act_list = Some(Act::SlideShow); ui.close_menu(); }
                            if ui.button("Slide Show Random").clicked() { ctx_act_list = Some(Act::SlideShowRandom); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Edit...").clicked() { ctx_act_list = Some(Act::Edit); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Cut").clicked() { ctx_act_list = Some(Act::Cut); ui.close_menu(); }
                            if ui.button("Copy").clicked() { ctx_act_list = Some(Act::Copy); ui.close_menu(); }
                            if ui.button("Copy To...").clicked() { ctx_act_list = Some(Act::CopyTo); ui.close_menu(); }
                            if ui.button("Move To...").clicked() { ctx_act_list = Some(Act::MoveTo); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Delete").clicked() { ctx_act_list = Some(Act::Delete); ui.close_menu(); }
                            if ui.button("Rename").clicked() { ctx_act_list = Some(Act::Rename); ui.close_menu(); }
                            if ui.button("Transform...").clicked() { ctx_act_list = Some(Act::Transform); ui.close_menu(); }
                            if ui.button("Lightbox...").clicked() { ctx_act_list = Some(Act::Lightbox); ui.close_menu(); }
                            if ui.button("Convert to...").clicked() { ctx_menu_convert = true; ui.close_menu(); }
                            if ui.button("Properties...").clicked() { ctx_menu_props = true; ui.close_menu(); }
                        });
                        if resp.double_clicked() { open_img = Some(*i); }
                        if cols[1] { ui.label(format!("{} KB", (bytes / 1024).max(1))); }
                        if cols[2] { ui.label(egui::RichText::new(ext).color(weak_col)); }
                        if cols[3] { ui.label(egui::RichText::new(fmt_time(*modified)).color(weak_col)); }
                        if cols[4] {
                            ui.label(egui::RichText::new(format!("{}x{}x24b", dims.0, dims.1))
                                .color(if dims.0 == 0 { weak_col } else { text_col }));
                        }
                        if cols[5] { ui.label(egui::RichText::new(desc).color(weak_col)); }
                        if cols[6] { ui.label(egui::RichText::new(camera_label(ex)).color(text_col)); }
                        if cols[7] { ui.label(egui::RichText::new(if ex.lens.is_empty() { String::new() } else { ex.lens.clone() }).color(weak_col)); }
                        if cols[8] { ui.label(egui::RichText::new(if ex.iso > 0 { ex.iso.to_string() } else { String::new() }).color(weak_col)); }
                        if cols[9] { ui.label(egui::RichText::new(fmt_aperture(ex)).color(weak_col)); }
                        if cols[10] { ui.label(egui::RichText::new(fmt_shutter(ex)).color(weak_col)); }
                        if cols[11] { ui.label(egui::RichText::new(fmt_focal(ex)).color(weak_col)); }
                        ui.end_row();
                    }
                });
            });
        self.list_anchor = anchor;
        if let Some(a) = ctx_act_list { let c = ui.ctx().clone(); self.apply_act(a, &c); }
        if ctx_menu_convert { self.dlg = Some(Dlg::Convert); }
        if ctx_menu_props { self.props_tab = 0; self.dlg = Some(Dlg::Props); }
        // rubber band, same behaviour as the grid (Explorer semantics)
        // marquee driven from the pointer, exactly like the thumbnail grid
        let (pressed, release_now, cur_pos) = ui.input(|i| (
            i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.interact_pos()));
        if pressed {
            self.press_pos = cur_pos;
            self.press_dragged = false;
            self.press_tile = cur_pos.and_then(|p| self.prev_tile_rects.iter()
                .find(|(_, r)| r.contains(p)).map(|(i, _)| *i));
        }
        if let (Some(start), Some(cur)) = (self.press_pos, cur_pos) {
            if !self.press_dragged && (cur - start).length() > 6.0 {
                self.press_dragged = true;
                match self.press_tile {
                    Some(i) => {
                        if !self.sel_set.contains(&i) {
                            self.sel_set.clear();
                            self.sel_set.insert(i);
                        }
                        self.selected = Some(i);
                        drag_out = Some(self.sel_paths());
                    }
                    None => self.band_start = Some(start),
                }
            }
        }
        if release_now { self.press_pos = None; self.press_tile = None; }
        if let Some(start) = self.band_start {
            if let Some(cur) = ui.input(|i| i.pointer.interact_pos()) {
                let band = egui::Rect::from_two_pos(start, cur);
                ui.painter().rect_filled(band, 0.0, egui::Color32::from_rgba_unmultiplied(90, 150, 255, 70));
                ui.painter().rect_stroke(band, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(120, 180, 255)));
                if release_now {
                    let subtract = ui.input(|i| i.modifiers.command);
                    if !subtract { self.sel_set.clear(); }
                    let mut first = None;
                    for (i, r) in &self.tile_rects {
                        if r.intersects(band) {
                            if subtract { self.sel_set.remove(i); } else { self.sel_set.insert(*i); }
                            if first.is_none() { first = Some(*i); }
                        }
                    }
                    if !subtract { self.selected = first; }
                    self.band_start = None;
                    self.press_dragged = false;
                }
            }
        }
        // (the empty-click clearing is done once, at frame level, where the pane rectangle
        //  is known - doing it here cleared the selection on every click anywhere)
        // right-click on empty space: the folder actions, as in the thumbnail view.
        // They ran through a variable that had already been applied, so nothing happened.
        bg.context_menu(|ui| {
            if ui.button("Paste").clicked() { empty_act_list = Some(Act::Paste); ui.close_menu(); }
            if ui.button("New Folder").clicked() { empty_act_list = Some(Act::NewFolder); ui.close_menu(); }
            if ui.button("Select all files").clicked() { empty_act_list = Some(Act::SelectAll); ui.close_menu(); }
            if ui.button("Refresh").clicked() { empty_act_list = Some(Act::Refresh); ui.close_menu(); }
        });
        if let Some(a) = empty_act_list { let c = ui.ctx().clone(); self.apply_act(a, &c); }
        self.prev_tile_rects = self.tile_rects.clone();
        if let Some(paths) = drag_out.take() { dragout::drag_files(paths); }
        if let Some(i) = open_img {
            self.selected = Some(i);
            self.view_mode = true;
            self.full_screen = true;
            self.full_screen = true;
        }
        if let Some(p) = goto { self.scan(p); }
    }

    /// Caption size follows the thumbnail size, so zooming in also makes the text
    /// under the thumbnails readable instead of staying at 10 px.
    fn caption_px(cell: f32) -> f32 {
        (cell * 0.085).clamp(9.5, 20.0)
    }

    /// A small drawn icon: a folder or a drive. Text glyphs are unreliable across
    /// fonts, so these are painted shapes.
    /// A folder/drive row the way Explorer draws it: icon at the left, name left-bound
    /// right after it, no frame, and the whole line is clickable (important for short
    /// names - Detlef).
    fn pane_row(ui: &mut egui::Ui, kind: u8, label: &str, width: f32, dark: bool, selected: bool) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::click());
        // the folder we came out of stays highlighted, as the Windows tree does (Detlef)
        if selected {
            ui.painter().rect_filled(rect, 2.0,
                if dark { egui::Color32::from_rgb(38, 52, 74) } else { egui::Color32::from_rgb(205, 220, 240) });
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, 2.0,
                if dark { egui::Color32::from_gray(58) } else { egui::Color32::from_gray(226) });
        }
        let c = if kind == 0 { egui::Color32::from_rgb(214, 178, 92) } else { egui::Color32::from_rgb(150, 170, 200) };
        let icon = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 2.0), egui::vec2(14.0, 14.0));
        if kind == 0 {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(icon.min + egui::vec2(0.0, 4.0), icon.max), 2.0, c);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(icon.min + egui::vec2(1.0, 2.0), egui::vec2(6.0, 3.0)), 1.0, c);
        } else {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(icon.min + egui::vec2(0.0, 3.0), icon.max - egui::vec2(0.0, 2.0)), 2.0, c);
        }
        let text_col = if dark { egui::Color32::from_gray(225) } else { egui::Color32::from_gray(30) };
        let clip = ui.painter().with_clip_rect(rect);
        clip.text(egui::pos2(icon.max.x + 6.0, rect.center().y), egui::Align2::LEFT_CENTER,
            label, egui::FontId::proportional(13.0), text_col);
        resp
    }

    fn draw_icon_resp(ui: &mut egui::Ui, kind: u8) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
        let c = if kind == 0 { egui::Color32::from_rgb(214, 178, 92) } else { egui::Color32::from_rgb(150, 170, 200) };
        let p = ui.painter();
        if kind == 0 {
            let body = egui::Rect::from_min_max(rect.min + egui::vec2(1.0, 5.0), rect.max - egui::vec2(1.0, 1.0));
            p.rect_filled(body, 2.0, c);
            let tab = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 3.0), egui::vec2(6.0, 3.0));
            p.rect_filled(tab, 1.0, c);
        } else {
            let body = egui::Rect::from_min_max(rect.min + egui::vec2(1.0, 4.0), rect.max - egui::vec2(1.0, 2.0));
            p.rect_filled(body, 2.0, c);
        }
        resp
    }

    fn draw_icon(ui: &mut egui::Ui, kind: u8) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        let c = if kind == 0 { egui::Color32::from_rgb(214, 178, 92) } else { egui::Color32::from_rgb(150, 170, 200) };
        let p = ui.painter();
        if kind == 0 {
            // folder: a body with a small tab
            let body = egui::Rect::from_min_max(rect.min + egui::vec2(1.0, 4.0), rect.max - egui::vec2(1.0, 1.0));
            p.rect_filled(body, 2.0, c);
            let tab = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 2.0), egui::vec2(6.0, 3.0));
            p.rect_filled(tab, 1.0, c);
        } else {
            // drive: a flat box with a slot
            let body = egui::Rect::from_min_max(rect.min + egui::vec2(1.0, 3.0), rect.max - egui::vec2(1.0, 2.0));
            p.rect_filled(body, 2.0, c);
            p.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(3.0, 8.0), egui::vec2(8.0, 1.5)), 0.5,
                egui::Color32::from_gray(60));
        }
    }

    fn do_sheet(&mut self) {
        // the captured scope: the selection the button was pressed for (Detlef)
        let files = if self.tool_files.is_empty() { self.action_files() } else { self.tool_files.clone() };
        if files.is_empty() { self.status = "nothing to put on a sheet".into(); return; }
        let cell = self.sheet_cell.clamp(48, 1024);
        let cols = self.sheet_cols.clamp(1, 20);
        let per = if self.sheet_per == 0 { files.len().max(1) } else { self.sheet_per.max(1) };
        let dir = if self.sheet_dir.trim().is_empty() {
            self.root.clone()
        } else {
            std::path::PathBuf::from(self.sheet_dir.trim())
        };
        let pattern = self.sheet_name.clone();
        let (show_name, show_dims, show_size) = (self.sheet_show_name, self.sheet_show_dims, self.sheet_show_size);
        self.bg_cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let cancel_sheet = self.bg_cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.bg_label = format!("building contact sheet(s) from {} images...", files.len());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&dir);
            let mut made: Vec<std::path::PathBuf> = Vec::new();
            for (n, chunk) in files.chunks(per).enumerate() {
                if cancel_sheet.load(std::sync::atomic::Ordering::Relaxed) { break; }
                // load one image at a time so Cancel works on a 1230-image folder: the
                // old code checked only between sheets, which was never (Detlef)
                let mut cells: Vec<(image::ImageBuffer<image::Rgb<u8>, Vec<u8>>, u32, u32)> = Vec::new();
                let mut cancelled = false;
                for p in chunk.iter() {
                    if cancel_sheet.load(std::sync::atomic::Ordering::Relaxed) { cancelled = true; break; }
                    if let Ok(img) = legacy::load_any(p) {
                        cells.push((img.to_rgb8().clone(), img.width(), img.height()));
                    }
                }
                if cancelled { break; }
                if cells.is_empty() { continue; }
                // labels: the original's Labels tab, now selectable per line
                let labels: Vec<String> = if cells.len() == chunk.len() {
                    chunk.iter().zip(cells.iter()).map(|(p, c)| {
                        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let mut parts: Vec<String> = Vec::new();
                        if show_name { parts.push(name); }
                        if show_dims { parts.push(format!("{}x{}", c.1, c.2)); }
                        if show_size {
                            let kb = std::fs::metadata(p).map(|m| m.len() / 1024).unwrap_or(0).max(1);
                            parts.push(format!("{} KB", kb));
                        }
                        parts.join("   ")
                    }).collect()
                } else {
                    Vec::new()
                };
                let opts = sheet::TextOptions { labels: !labels.is_empty(), ..Default::default() };
                let out = if labels.is_empty() { sheet::render(&cells, cols, cell) }
                          else { sheet::render_named(&cells, &labels, cols, cell, &opts) };
                // a run of # becomes the sheet number: sheet_###.png -> sheet_001.png
                let mut name = lightbox::apply_template("", &pattern, n, 1);
                let mut dst = dir.join(&name);
                // never overwrite silently: continue the series after the last existing file
                let mut bump = 0u32;
                while dst.exists() && bump < 999 {
                    bump += 1;
                    name = lightbox::apply_template("", &pattern, n + bump as usize, 1);
                    dst = dir.join(&name);
                }
                if image::DynamicImage::ImageRgb8(out).save(&dst).is_ok() { made.push(dst); }
            }
            let msg = if made.is_empty() {
                "contact sheet: nothing could be written".to_string()
            } else if made.len() == 1 {
                format!("contact sheet done -> {}", made[0].display())
            } else {
                format!("contact sheet done: {} sheets in {}", made.len(), dir.display())
            };
            let _ = tx.send((msg, made.into_iter().next()));
        });
        self.bg_task = Some(rx);
    }

    /// HTML gallery on a worker thread with a completion message naming the page.
    fn do_gallery(&mut self) {
        let files = if self.tool_files.is_empty() { self.action_files() } else { self.tool_files.clone() };
        if files.is_empty() { self.status = "nothing to put in a gallery".into(); return; }
        let page_dir = self.root.clone();
        self.bg_cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let cancel_gal = self.bg_cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let (gal_px, gal_fmt, gal_show_name, gal_strip) = (self.gal_px, self.gal_fmt.clone(), self.gal_show_name, self.gal_strip_ext);
        self.bg_label = format!("building HTML gallery from {} images...", files.len());
        std::thread::spawn(move || {
            let thumbs = page_dir.join("thumbs");
            let dst = page_dir.join("ImageMap.htm");
            // rebuilding must not leave last run's images behind
            if thumbs.exists() {
                if let Ok(rd) = std::fs::read_dir(&thumbs) {
                    for e in rd.flatten() { let _ = std::fs::remove_file(e.path()); }
                }
            }
            if std::fs::create_dir_all(&thumbs).is_err() {
                let _ = tx.send(("HTML gallery: cannot create the thumbs folder".to_string(), None));
                return;
            }
            let mut entries: Vec<(String, String, String)> = Vec::new();
            for p in &files {
                if cancel_gal.load(std::sync::atomic::Ordering::Relaxed) { break; }
                let img = match legacy::load_any(p) { Ok(i) => i, Err(_) => continue };
                let (fw, fh) = sheet::fit_size(img.width(), img.height(), gal_px);
                let fit = image::imageops::resize(&img.to_rgb8(), fw, fh, image::imageops::FilterType::CatmullRom);
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                // the thumbnail format follows the dialog
                let ext = gal_fmt.to_ascii_lowercase();
                let out_path = thumbs.join(format!("{}.{}", stem, ext));
                let written = if ext == "webp" {
                    let rgba = image::DynamicImage::ImageRgb8(fit.clone()).to_rgba8();
                    match std::fs::File::create(&out_path) {
                        Ok(mut f) => image::DynamicImage::ImageRgb8(fit.clone()).write_to(&mut f, image::ImageFormat::WebP).is_ok(),
                        Err(_) => false,
                    }
                } else if ext == "png" {
                    image::DynamicImage::ImageRgb8(fit.clone()).save(&out_path).is_ok()
                } else {
                    let mut f = match std::fs::File::create(&out_path) { Ok(f) => f, Err(_) => continue };
                    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 92);
                    enc.encode_image(&fit).is_ok()
                };
                if !written { continue; }
                let caption = if gal_show_name {
                    if gal_strip { stem.clone() } else { name.clone() }
                } else { String::new() };
                entries.push((name, format!("thumbs/{}.{}", stem, ext), caption));
            }
            // subfolders are listed too, so the page is not a dead end
            let folders: Vec<String> = std::fs::read_dir(&page_dir).map(|rd| rd.filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    let l = n.to_ascii_lowercase();
                    l != "thumbs" && l != "$recycle.bin" && l != "system volume information"
                })
                .collect()).unwrap_or_default();
            let opts = gallery::Options { show_names: gal_show_name, thumb_px: gal_px, fmt: gal_fmt.clone() };
            let html = gallery::render_modern(&entries, &folders, "", "", &opts);
            let msg = match std::fs::write(&dst, html) {
                Ok(()) => format!("HTML gallery done: {} images -> {}", entries.len(), dst.display()),
                Err(e) => format!("HTML gallery failed: {e}"),
            };
            let _ = tx.send((msg, Some(dst)));
        });
        self.bg_task = Some(rx);
    }

    fn batch_convert(&mut self) {
        let dir = self.root.clone();
        let out = dir.join("converted");
        if std::fs::create_dir_all(&out).is_err() {
            self.status = "cannot create converted/".into();
            return;
        }
        let files: Vec<PathBuf> = self.thumbs.iter().map(|t| t.path.clone()).collect();
        let total = files.len();
        let done = files
            .par_iter()
            .filter_map(|p| {
                let img = legacy::load_any(p).ok()?;
                let stem = p.file_stem()?.to_string_lossy().to_string();
                img.save(out.join(format!("{}.png", stem))).ok().map(|_| ())
            })
            .count();
        self.status = format!("converted {}/{} -> converted\\", done, total);
    }

    /// Rotates every selected file. JPEGs take the lossless EXIF path; other
    /// formats are re-encoded (PNG/BMP/TIFF are lossless formats anyway).
    /// Apply a sequence of transforms to every selected file. JPEG rotations rewrite the
    /// EXIF orientation, so they stay lossless; anything else is decoded and re-encoded.
    fn apply_transforms(&mut self, ops: &[u8]) {
        let paths = if self.tool_files.is_empty() { self.sel_paths() } else { self.tool_files.clone() };
        if paths.is_empty() || ops.is_empty() { return; }
        let (mut ok, mut failed, mut last) = (0usize, 0usize, String::new());
        for path in &paths {
            let mut good = true;
            for op in ops {
                // one image must never take the window down: a panic is caught, logged
                // by the crash hook, and the run continues (Detlef saw a crash after
                // the rotation had already been written)
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    apply_one_transform(path, *op)
                }));
                match outcome {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => { good = false; last = e; break; }
                    Err(_) => {
                        good = false;
                        last = "internal error while transforming".to_string();
                        break;
                    }
                }
            }
            if good { ok += 1; } else { failed += 1; }
        }
        // NO texture is dropped here: the preview and thumbnails were already painted this
        // frame, and wgpu rejects a frame that references a destroyed texture. The deferred
        // reload clears them at the start of the next frame instead.
        self.preview_for = None;
        self.lv_dirty = true;
        self.pending_rescan = true;
        self.status = if failed == 0 {
            format!("transformed {} image(s)", ok)
        } else {
            format!("{} done, {} failed: {}", ok, failed, last)
        };
    }

    fn rotate_selected(&mut self) {
        let paths = self.sel_paths();
        if paths.is_empty() { return; }
        let mut ok = 0usize;
        let mut err: Option<String> = None;
        for path in &paths {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext == "jpg" || ext == "jpeg" {
                match legacy::exif::rotate_jpeg_file(path) {
                    Ok(_) => ok += 1,
                    Err(e) => err = Some(e),
                }
            } else {
                match legacy::load_any(path) {
                    Ok(img) => {
                        if img.rotate90().save(path).is_ok() { ok += 1 } else { err = Some("save failed".into()) }
                    }
                    Err(e) => err = Some(e),
                }
            }
        }
        self.preview_for = None;
        self.pending_rescan = true;
        self.status = match err {
            Some(e) => format!("rotated {}/{} - {}", ok, paths.len(), e),
            None => format!("rotated {} file(s)", ok),
        };
    }
}

#[cfg(windows)]
static PASTE_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn paste_watcher() {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_V};
    std::thread::spawn(move || {
        let mut was_down = false;
        loop {
            let down = unsafe {
                ((GetAsyncKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0)
                    && ((GetAsyncKeyState(VK_V as i32) as u16) & 0x8000 != 0)
            };
            if down && !was_down { PASTE_WANTED.store(true, Ordering::SeqCst); }
            was_down = down;
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    });
}

/// One transform, on a file. JPEG rotations rewrite the orientation tag (lossless);
/// anything else is decoded and re-encoded.
fn apply_one_transform(path: &std::path::Path, op: u8) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_jpeg = ext == "jpg" || ext == "jpeg";
    let unit = |r: Result<u8, String>| -> Result<(), String> { r.map(|_| ()) };
    match op {
        0 => {
            if is_jpeg {
                (0..3).try_for_each(|_| legacy::exif::rotate_jpeg_file(path).map(|_| ()))
            } else {
                legacy::load_any(path).and_then(|i| i.rotate270().save(path).map_err(|e| e.to_string()))
            }
        }
        1 => {
            if is_jpeg {
                (0..2).try_for_each(|_| legacy::exif::rotate_jpeg_file(path).map(|_| ()))
            } else {
                legacy::load_any(path).and_then(|i| i.rotate180().save(path).map_err(|e| e.to_string()))
            }
        }
        2 => {
            if is_jpeg { unit(legacy::exif::rotate_jpeg_file(path)) }
            else { legacy::load_any(path).and_then(|i| i.rotate90().save(path).map_err(|e| e.to_string())) }
        }
        3 => legacy::load_any(path).and_then(|i| flip::apply(&i, false).save(path).map_err(|e| e.to_string())),
        _ => legacy::load_any(path).and_then(|i| flip::apply(&i, true).save(path).map_err(|e| e.to_string())),
    }
}

/// A random element of the pool that is not the one showing now.
fn pick_random(pool: &[usize], avoid: usize) -> Option<usize> {
    if pool.is_empty() { return None; }
    if pool.len() == 1 { return pool.first().copied(); }
    // a deterministic pseudo random source is enough here; the point is "not in order"
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let mut idx = nanos % pool.len();
    if pool[idx] == avoid { idx = (idx + 1) % pool.len(); }
    Some(pool[idx])
}

fn is_sel_now(i: usize, set: &std::collections::BTreeSet<usize>, selected: Option<usize>) -> bool {
    set.contains(&i) || (set.is_empty() && selected == Some(i))
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Open, SlideShow, SlideShowRecursive,
    Cut, Copy, Paste, Delete, SelectAll,
    CopyTo, MoveTo, Rename, Describe, Props,
    InstallOnPc, RemoveFromPc, CheckUpdates,
    NewFolder, Refresh, Thumb(u32), Options,
    Sheet, Gallery, Lightbox, Levels, Plugins, CacheStats,
    About, Exit, AutoRefresh, Associate, OpenFolder, Convert, Shortcuts, Cache, Transform,
    SlideShowRandom, Edit,
}

enum Dlg {
    Transform,
    Props,
    Convert,
    OpenFolder(String),
    SheetOptions,
    RenameSeries,
    Rename(String),
    CopyTo(String),
    MoveTo(String),
    Describe(String),
    ConfirmDelete,
    Notice(String),
    UpdateOffer(String, String), // tag, release page
    ConfirmUninstall,
    ConfirmPermanentDelete,
    ClipboardImage,
}

impl App {
    fn unique_dir(&self, name: &str) -> PathBuf {
        let mut p = self.root.join(name);
        let mut n = 1;
        while p.exists() {
            p = self.root.join(format!("{} ({})", name, n));
            n += 1;
        }
        p
    }

    fn apply_act(&mut self, a: Act, ctx: &egui::Context) {
        match a {
            Act::Open => {
                if self.selected.is_some() { self.view_mode = true; }
            }
            Act::SlideShowRandom => {
                self.random_slides = true;
                self.apply_act(Act::SlideShow, ctx);
            }
            Act::Edit => {
                // external editor (Detlef's wishlist): the configured program gets the
                // selected files as arguments
                let files = if self.tool_files.is_empty() { self.sel_paths() } else { self.tool_files.clone() };
                if self.editor_cmd.trim().is_empty() {
                    self.dlg = Some(Dlg::Notice(
                        "No external editor set.\n\nTools > Options > Editor: pick the program \
                         (Photoshop, Affinity, GIMP ...) and this menu entry sends the selected \
                         images to it.".into()));
                } else if files.is_empty() {
                    self.status = "edit: nothing selected".into();
                } else {
                    let mut cmd = std::process::Command::new(self.editor_cmd.trim());
                    for f in &files { cmd.arg(f); }
                    match hidden(&mut cmd).spawn() {
                        Ok(_) => self.status = format!("sent {} file(s) to {}", files.len(), self.editor_cmd.trim()),
                        Err(e) => self.dlg = Some(Dlg::Notice(format!("Could not start the editor: {e}"))),
                    }
                }
            }
            Act::SlideShow => {
                // the button relabelled itself but nothing was shown (Detlef)
                self.random_slides = false;
                self.slideshow = true;
                self.last_advance = Instant::now();
                self.view_mode = true;
                self.full_screen = true;
                if self.selected.is_none() && !self.thumbs.is_empty() { self.selected = Some(0); }
            }
            Act::SlideShowRecursive => {
                // the original walks subfolders; we say so instead of pretending
                self.slideshow = true;
                self.last_advance = Instant::now();
                self.status = "slide show (recursive flattening not implemented yet)".into();
            }
            Act::Cut | Act::Copy => {
                self.clipboard = self.sel_paths();
                if self.clipboard.is_empty() {
                    self.status = "nothing selected to copy".into();
                } else {
                    let ok = clipboard::set_files(&self.clipboard);
                    if ok {
                        self.status = format!("{} file(s) on the clipboard", self.clipboard.len());
                    } else {
                        self.dlg = Some(Dlg::Notice(
                            "Could not write the Windows clipboard. Another program is holding \
                             it - close it and try again.".into()));
                    }
                }
            }
            Act::Paste => {
                let mut sources = clipboard::get_files();
                if sources.is_empty() { sources = self.clipboard.clone(); }
                let (mut done, mut failed) = (0usize, 0usize);
                for src in sources {
                    let Some(name) = src.file_name() else { failed += 1; continue };
                    let mut dst = self.root.join(name);
                    let mut n = 2;
                    while dst.exists() {
                        let stem = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        let ext = std::path::Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                        dst = self.root.join(format!("{} ({}){}", stem, n, ext));
                        n += 1;
                        if n > 999 { break; }
                    }
                    if std::fs::copy(&src, &dst).is_ok() { done += 1 } else { failed += 1 }
                }
                self.status = format!("pasted {} file(s){}", done,
                    if failed > 0 { format!(", {failed} failed") } else { String::new() });
                let root = self.root.clone();
                self.scan(root);
            }
            Act::Delete => {
                if self.sel_path().is_some() { self.dlg = Some(Dlg::ConfirmDelete); }
            }
            Act::CopyTo => {
                self.dlg_buf = self.root.display().to_string();
                self.dlg = Some(Dlg::CopyTo(self.root.display().to_string()));
            }
            Act::MoveTo => {
                self.dlg_buf = self.root.display().to_string();
                self.dlg = Some(Dlg::MoveTo(self.root.display().to_string()));
            }
            Act::InstallOnPc => {
                match install::copy_to_programs().and_then(|d| install::make_shortcuts().map(|_| d)) {
                    Ok(dir) => {
                        self.dlg = Some(Dlg::Notice(format!(
                            "Installed to {}\n\nShortcuts were created on the Desktop and in the \
                             Start Menu. This portable copy keeps working as it is.",
                            dir.display())));
                    }
                    Err(e) => self.dlg = Some(Dlg::Notice(format!("Installation failed: {e}"))),
                }
            }
            Act::RemoveFromPc => {
                self.dlg = Some(Dlg::ConfirmUninstall);
                return;
            }
            Act::CheckUpdates => {
                self.check_updates(true);
            }
            Act::Rename => {
                if self.sel_paths().is_empty() && !self.thumbs.is_empty() {
                    // "no image selected" means "all images" (original behaviour)
                    self.sel_set = (0..self.thumbs.len()).collect();
                    self.dlg = Some(Dlg::RenameSeries);
                } else if self.sel_paths().len() > 1 {
                    self.dlg = Some(Dlg::RenameSeries);
                } else if self.view_list {
                    // the list has no caption band, so rename happens in a dialog there
                    if let Some(p) = self.sel_path() {
                        let n = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                        self.dlg_buf = n.clone();
                        self.dlg_for = Some(p);
                        self.dlg = Some(Dlg::Rename(n));
                    }
                } else if let Some(i) = self.selected {
                    // Explorer-style: rename in place, name preselected without the extension
                    let full = self.thumbs.get(i)
                        .and_then(|t| t.path.file_name())
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_default();
                    // the extension stays visible and editable (JPEG -> JPG is legal);
                    // only the name part is preselected
                    self.inline_sel_len = self.thumbs.get(i)
                        .and_then(|t| t.path.file_stem())
                        .map(|f| f.to_string_lossy().chars().count())
                        .unwrap_or(full.chars().count());
                    self.inline_edit = Some((i, full));
                    self.inline_focus = true;
                }
            }
            Act::Describe => {
                if let Some(p) = self.sel_path() {
                    let key = p.file_name().map(|f| f.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    let cur = self.descripts.get(&key).cloned().unwrap_or_default();
                    self.dlg_buf = cur.clone();
                    self.dlg = Some(Dlg::Describe(cur));
                }
            }
            Act::Convert => {
                self.tool_scope();
                self.dlg = Some(Dlg::Convert);
            }
            Act::Transform => {
                self.tool_scope();
                self.tf_ops = [false; 5];
                self.tf_path = self.tool_files.first().cloned();
                if !self.tool_files.is_empty() { self.dlg = Some(Dlg::Transform); }
            }
            Act::OpenFolder => {
                // "Open" should mean open a folder - Open and Preview were the same
                // thing before (Detlef)
                self.dlg_buf = self.root.display().to_string();
                self.dlg = Some(Dlg::OpenFolder(self.root.display().to_string()));
            }
            Act::Props => {
                // the path is captured now: the dialog used to follow the selection, so a
                // click that cleared the selection closed it (Detlef)
                self.props_path = self.sel_path();
                self.props_tab = 0;
                if self.props_path.is_some() { self.dlg = Some(Dlg::Props); }
            }
            Act::Convert => {
                self.tool_scope();
                self.dlg = Some(Dlg::Convert);
            }
            Act::OpenFolder => {
                // "Open" should mean open a folder - Open and Preview were the same
                // thing before (Detlef)
                self.dlg = Some(Dlg::OpenFolder(self.root.display().to_string()));
            }
            Act::Props => {
                if let Some(p) = self.sel_path() {
                    let md = std::fs::metadata(&p).ok();
                    let dims = self.thumbs.get(self.selected.unwrap_or(0)).map(|t| t.dims).unwrap_or((0, 0));
                    let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
                    let modified = md.as_ref().and_then(|m| m.modified().ok())
                        .map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
                        .unwrap_or(0);
                    let _ = modified;
                    self.status = format!("{}  {}x{}  {} bytes  {}", p.display(), dims.0, dims.1, size,
                        p.parent().map(|d| d.display().to_string()).unwrap_or_default());
                }
            }
            Act::NewFolder => {
                let dir = self.unique_dir("New Folder");
                match std::fs::create_dir(&dir) {
                    Ok(()) => {
                        self.status = format!("created {} - type the name, Enter to keep, Esc to cancel", dir.display());
                        let root = self.root.clone();
                        self.scan(root);
                        // "set the cursor on the name so it can be renamed easily" (Detlef)
                        self.dir_edit = Some((dir, "New Folder".to_string()));
                        self.dir_edit_focus = true;
                    }
                    Err(e) => self.status = format!("new folder failed: {e}"),
                }
            }
            Act::Refresh => {
                let root = self.root.clone();
                self.scan(root);
                self.status = "refreshed".into();
            }
            Act::Thumb(px) => self.thumb_px = px as f32,
            Act::Options => self.show_options = true,
            Act::Sheet => {
                self.tool_scope();
                if self.verbose {
                    elog!("[act] Sheet: sel_set={} selected={:?} sel_paths={} tool_files={}",
                        self.sel_set.len(), self.selected, self.sel_paths().len(), self.tool_files.len());
                }
                self.dlg = Some(Dlg::SheetOptions);
            }
            Act::Gallery => {
                self.tool_scope();
                self.gal_dialog = true;
            }
            Act::Lightbox => {
                // start from the current selection each time it is opened
                self.tool_scope();
                self.lb_order.clear();
                self.lb_sel.clear();
                self.lb_open = true;
            }
            Act::Levels => {
                self.status = "levels: use the sliders in the right panel".into();
            }
            Act::Plugins => {
                self.status = "built-in decoders: jpg png gif bmp tif tga ico webp pcx dib dcx psd rle".into();
            }
            Act::CacheStats => {
                let (n, b) = self.cache.stats();
                self.status = format!("cache: {} files, {:.1} MiB", n, b as f64 / 1_048_576.0);
            }
            Act::Shortcuts => {
                self.show_keys = true;
            }
            Act::Cache => {
                self.show_cache = true;
            }
            Act::About => {
                self.show_about = true;
            }
            Act::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Act::AutoRefresh => {}
            Act::Associate => {
                // per-user associations: no admin needed, easy to undo
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
                let mut ok = 0usize;
                for ext in ["jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp"] {
                    let key = format!("HKCU\\Software\\Classes\\.{}", ext);
                    let a = hidden(&mut std::process::Command::new("reg"))
                        .args(["add", &key, "/ve", "/d", "DET_VIEW.image", "/f"]).status();
                    if a.map(|s| s.success()).unwrap_or(false) { ok += 1; }
                }
                let _ = hidden(&mut std::process::Command::new("reg"))
                    .args(["add", "HKCU\\Software\\Classes\\DET_VIEW.image", "/ve", "/d", "DET_VIEW image", "/f"]).status();
                let cmd = format!("\"{}\" --fullscreen \"%1\"", exe);
                let _ = hidden(&mut std::process::Command::new("reg"))
                    .args(["add", "HKCU\\Software\\Classes\\DET_VIEW.image\\shell\\open\\command", "/ve", "/d", &cmd, "/f"]).status();
                self.status = format!("associated {} image types -> open full screen (undo: delete HKCU\\Software\\Classes\\DET_VIEW.image)", ok);
            }
            Act::SelectAll => {
                // this only printed a message - it never selected anything
                self.sel_set = (0..self.thumbs.len()).collect();
                self.selected = if self.thumbs.is_empty() { None } else { Some(0) };
                self.status = format!("{} file(s) selected", self.sel_set.len());
            }
        }
    }

    /// Dialog windows: rename, copy/move to, describe, delete confirm, options.
    /// Any window that must block the interface behind it.
    fn any_modal(&self) -> bool {
        self.dlg.is_some() || self.lb_open || self.show_about || self.show_options
            || self.show_cache
    }

    fn show_dialogs(&mut self, ctx: &egui::Context) {
        // Modality: a full-screen layer under the dialog eats every click, so the window
        // behind cannot be used while a dialog is open (Detlef: dialogs were not blocking).
        if self.any_modal() {
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("modal_dim"))
                .order(egui::Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                    ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha(70));
                });
        }
        // every dialog is tied to the folder it was opened in; a folder change closes
        // it instead of letting it read files that are no longer there (Detlef saw
        // crashes in Transform, Lightbox and Image properties)
        if self.dlg.is_some() || self.lb_open || self.gal_dialog {
            match &self.dlg_root {
                None => self.dlg_root = Some(self.root.clone()),
                Some(r) if r != &self.root => {
                    self.dlg = None;
                    self.lb_open = false;
                    self.gal_dialog = false;
                    self.dlg_root = None;
                    self.props_path = None;
                    self.tf_path = None;
                    return;
                }
                _ => {}
            }
        } else {
            self.dlg_root = None;
        }
        if matches!(self.dlg, Some(Dlg::Transform)) {
            self.show_transform_dialog(ctx);
            return;
        }
        if matches!(self.dlg, Some(Dlg::Props)) {
            self.show_props_dialog(ctx);
            return;
        }
        if matches!(self.dlg, Some(Dlg::Convert)) {
            self.show_convert_dialog(ctx);
            return;
        }
        if matches!(self.dlg, Some(Dlg::SheetOptions)) {
            self.show_sheet_dialog(ctx);
            return;
        }
        if matches!(self.dlg, Some(Dlg::RenameSeries)) {
            self.show_rename_series(ctx);
            return;
        }
        if let Some(d) = self.dlg.take() {
            let mut keep = true;
            let mut cancel = false;
            let mut commit = false;
            let mut apply_update: Option<String> = None;
            // follow the selection while the dialog is open, but only when the name
            // field is not being typed in
            if matches!(d, Dlg::Rename(_)) && !self.dlg_buf_focus {
                if let Some(p) = self.sel_path() {
                    if self.dlg_for.as_ref() != Some(&p) {
                        self.dlg_buf = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        self.dlg_for = Some(p);
                    }
                }
            }
            let title = match &d {
                Dlg::RenameSeries => "Rename series",
                Dlg::SheetOptions => "Contact sheet",
                Dlg::Rename(_) => "Rename",
                Dlg::OpenFolder(_) => "Open folder",
                Dlg::Convert => "Format conversion",
                Dlg::Props => "Image properties",
                Dlg::Transform => "Transform",
                Dlg::CopyTo(_) => "Copy To...",
                Dlg::MoveTo(_) => "Move To...",
                Dlg::Describe(_) => "Describe...",
                Dlg::ConfirmDelete => "Delete",
                Dlg::Notice(_) => "DET_VIEW",
                Dlg::UpdateOffer(..) => "Update available",
                Dlg::ConfirmUninstall => "Uninstall",
                Dlg::ConfirmPermanentDelete => "Delete permanently",
                Dlg::ClipboardImage => "Image on the clipboard",
            };
            egui::Window::new(title).collapsible(false).resizable(false).open(&mut keep).show(ctx, |ui| {
                match &d {
                    Dlg::Notice(msg) => {
                        ui.label(msg.clone());
                    }
                    Dlg::ClipboardImage => {
                        ui.label("An image is on the clipboard - a screenshot, for example.");
                        ui.add_space(4.0);
                        ui.label("Save it as a PNG in this folder?");
                        ui.horizontal(|ui| {
                            ui.label("file name:");
                            let r = ui.text_edit_singleline(&mut self.dlg_buf);
                            if !self.dlg_buf_focus && self.dlg_buf.is_empty() {
                                self.dlg_buf = self.default_clip_name();
                                r.request_focus();
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Saving does not touch the clipboard contents.").small());
                    }
                    Dlg::ClipboardImage => { self.status = "save the clipboard image".into(); }
                    Dlg::ConfirmPermanentDelete => {
                        let n = self.sel_paths().len().max(1);
                        ui.label(format!("Permanently delete {} file(s)?", n));
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(
                            "This does not use the Recycle Bin and cannot be undone.").small());
                    }
                    Dlg::ConfirmUninstall => {
                        ui.label("Remove the installed copy of DET_VIEW?");
                        ui.add_space(4.0);
                        ui.label(format!("Folder: {}", install::programs_dir().display()));
                        ui.label("The Desktop and Start Menu shortcuts are removed too.");
                        ui.label("This running copy is not deleted while it is open.");
                    }
                    Dlg::UpdateOffer(tag, url) => {
                        ui.label(format!("DET_VIEW {} is available - this is {}.",
                            tag, env!("CARGO_PKG_VERSION")));
                        ui.add_space(4.0);
                        ui.label("Update now downloads the new build and restarts DET_VIEW.");
                        ui.label("Your settings, cache and images are not touched.");
                        let mut skip = settings::load().get("skipped_update")
                            .map(|v| v == tag.as_str()).unwrap_or(false);
                        if ui.checkbox(&mut skip, "Don't ask again for this version").changed() {
                            let mut m = settings::load();
                            if skip { m.insert("skipped_update".to_string(), tag.clone()); }
                            else { m.remove("skipped_update"); }
                            settings::save(&m);
                        }
                        ui.add_space(6.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            apply_update = Some(tag.clone());
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Update now").clicked() {
                                apply_update = Some(tag.clone());
                                ui.close_menu();
                            }
                            if ui.button("Download page").clicked() {
                                let _ = hidden(&mut std::process::Command::new("cmd"))
                                    .args(["/C", "start", "", url]).spawn();
                            }
                        });
                    }
                    Dlg::ConfirmDelete => {
                        let n = self.sel_path().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(format!("Move {} file(s) to the Recycle Bin?", n));
                        ui.label(egui::RichText::new("(the original uses the recycle bin; this does not)").weak());
                    }
                    Dlg::CopyTo(_) | Dlg::MoveTo(_) => {
                        ui.label("target folder:");
                        let r = ui.text_edit_singleline(&mut self.dlg_buf);
                        self.dlg_buf_focus = r.has_focus();
                    }
                    Dlg::Rename(_) => {
                        ui.label("new name:");
                        let r = ui.text_edit_singleline(&mut self.dlg_buf);
                        self.dlg_buf_focus = r.has_focus();
                        if let Some(src) = self.sel_path() {
                            let target = src.with_file_name(self.dlg_buf.trim());
                            if target != src && target.exists() {
                                ui.label(egui::RichText::new("that name already exists - it would be replaced")
                                    .color(egui::Color32::from_rgb(220, 120, 80)));
                            }
                        }
                    }
                    Dlg::Describe(_) => {
                        ui.label("description:");
                        let r = ui.text_edit_singleline(&mut self.dlg_buf);
                        self.dlg_buf_focus = r.has_focus();
                    }
                    Dlg::OpenFolder(_) => {
                        ui.label("folder:");
                        let r = ui.text_edit_singleline(&mut self.dlg_buf);
                        self.dlg_buf_focus = r.has_focus();
                    }
                    _ => {}
                }
                if !matches!(d, Dlg::UpdateOffer(..)) {
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter)) { commit = true; }
                        if ui.button("Cancel").clicked() { cancel = true; }
                    });
                }
            });
            if cancel { keep = false; }
            if let Some(tag) = apply_update.take() {
                self.status = format!("downloading {}...", tag);
                match update::stage_update(&tag) {
                    Ok(script) => {
                        use std::os::windows::process::CommandExt;
                        // detach so the copy can happen after this process exits
                        let _ = std::process::Command::new("cmd")
                            .args(["/C", &script.display().to_string()])
                            .creation_flags(0x0800_0000)
                            .spawn();
                        self.dlg = None;
                        std::process::exit(0);
                    }
                    Err(e) => {
                        self.dlg = Some(Dlg::Notice(format!(
                            "The update could not be prepared: {e}\n\nTry the Download page instead.")));
                    }
                }
            }
            if commit {
                let buf = self.dlg_buf.trim().to_string();
                match d {
                    Dlg::Props | Dlg::Transform | Dlg::UpdateOffer(..) | Dlg::Notice(_) => {}
                    Dlg::ClipboardImage => {
                        if let Some(img) = self.clip_image.clone() {
                            let name = if buf.is_empty() { self.default_clip_name() } else { buf.clone() };
                            let name = if name.to_ascii_lowercase().ends_with(".png") { name } else { format!("{}.png", name) };
                            let path = self.root.join(&name);
                            if path.exists() {
                                self.status = format!("not saved: {} already exists", name);
                            } else {
                                match clipimg::save_png(&img, &path) {
                                    Ok(()) => {
                                        self.status = format!("saved {}", name);
                                        self.select_after_scan = vec![path.clone()];
                                        let root = self.root.clone();
                                        self.scan(root);
                                    }
                                    Err(e) => self.status = format!("could not save: {e}"),
                                }
                            }
                            self.clip_image = None;
                        }
                    }
                    Dlg::ConfirmPermanentDelete => {
                        let targets = self.sel_paths();
                        match recycle::delete(&targets, true) {
                            Ok(()) => {
                                self.status = format!("permanently deleted {} file(s)", targets.len());
                                self.reselect_after_scan = self.selected;
                                self.sel_set.clear();
                                let root = self.root.clone();
                                self.scan(root);
                            }
                            Err(e) => self.status = format!("delete failed: {e}"),
                        }
                    }
                    Dlg::ConfirmPermanentDelete => {
                        let targets = self.sel_paths();
                        match recycle::delete(&targets, true) {
                            Ok(()) => {
                                self.status = format!("permanently deleted {} file(s)", targets.len());
                                self.sel_set.clear();
                                let root = self.root.clone();
                                self.scan(root);
                            }
                            Err(e) => self.status = format!("delete failed: {e}"),
                        }
                    }
                    Dlg::ConfirmUninstall => {
                        let mut problems = Vec::new();
                        if let Err(e) = install::remove_app() { problems.push(e); }
                        if let Err(e) = install::uninstall() { problems.push(e); }
                        // if we ARE the installed copy, the folder can only go after exit
                        let here = std::env::current_exe().ok()
                            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
                        let installed = install::programs_dir();
                        if here.as_deref() == Some(installed.as_path()) {
                            let _ = install::schedule_self_removal();
                            std::process::exit(0);
                        }
                        self.status = if problems.is_empty() {
                            "uninstalled".into()
                        } else {
                            format!("uninstall: {}", problems.join("; "))
                        };
                    }
                    Dlg::Convert => { self.do_convert(); }
                    Dlg::OpenFolder(_) => {
                        let target = PathBuf::from(&buf);
                        if target.is_dir() { self.scan(target); }
                        else { self.status = format!("not a folder: {buf}"); }
                    }
                    Dlg::ConfirmDelete => {
                        // Explorer deletes the whole selection, to the Recycle Bin
                        let targets = self.sel_paths();
                        match recycle::delete(&targets, false) {
                            Ok(()) => {
                                self.status = format!("{} file(s) moved to the Recycle Bin", targets.len());
                                self.reselect_after_scan = self.selected;
                                self.sel_set.clear();
                                let root = self.root.clone();
                                self.scan(root);
                            }
                            Err(e) => self.status = format!("delete failed: {e}"),
                        }
                    }
                    Dlg::CopyTo(_) | Dlg::MoveTo(_) => {
                        let move_it = matches!(d, Dlg::MoveTo(_));
                        if let Some(src) = self.sel_path() {
                            let dst_dir = PathBuf::from(&buf);
                            if let Some(name) = src.file_name() {
                                let dst = dst_dir.join(name);
                                let r = if move_it { std::fs::rename(&src, &dst) } else { std::fs::copy(&src, &dst).map(|_| ()) };
                                match r {
                                    Ok(()) => {
                                        self.status = format!("{} -> {}", if move_it { "moved" } else { "copied" }, dst.display());
                                        let root = self.root.clone();
                                        self.scan(root);
                                    }
                                    Err(e) => self.status = format!("failed: {e}"),
                                }
                            }
                        }
                    }
                    Dlg::Rename(_) => {
                        if let Some(src) = self.sel_path() {
                            let dst = src.with_file_name(&buf);
                            if buf.is_empty() {
                                self.status = "rename needs a name".into();
                            } else if dst != src && dst.exists() {
                                // never silently replace an existing file
                                self.status = format!("rename refused: {} already exists", buf);
                            } else {
                                match std::fs::rename(&src, &dst) {
                                    Ok(()) => {
                                        self.status = format!("renamed -> {}", buf);
                                        let root = self.root.clone();
                                        self.scan(root);
                                    }
                                    Err(e) => self.status = format!("rename failed: {e}"),
                                }
                            }
                        }
                    }
                    Dlg::Notice(_) => {}
                    Dlg::RenameSeries | Dlg::SheetOptions => {}
                    Dlg::Describe(_) => {
                        if let Some(src) = self.sel_path() {
                            let name = src.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                            match descript::set(&self.root, &name, &buf) {
                                Ok(()) => {
                                    self.descripts = descript::load(&self.root);
                                    self.status = format!("description saved for {name}");
                                }
                                Err(e) => self.status = format!("describe failed: {e}"),
                            }
                        }
                    }
                }
                self.dlg = None;
                self.dlg_buf_focus = false;
            } else if keep {
                self.dlg = Some(d);
            }
        }

        if self.show_options {
            let mut open = true;
            egui::Window::new("Options").open(&mut open).default_width(560.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (lbl, idx) in [("Thumbnails", 1u8), ("Viewer", 2), ("Slide Show", 3), ("Display", 4), ("Editor", 5)] {
                        ui.selectable_value(&mut self.opt_tab, idx, lbl);
                    }
                });
                ui.separator();
                match self.opt_tab {
                    1 => {
                        ui.label("Thumbnail size");
                        ui.add(egui::Slider::new(&mut self.thumb_px, 64.0..=384.0).text("px"));
                        ui.checkbox(&mut self.auto_refresh, "Auto-refresh folder listing");
                        ui.checkbox(&mut self.empty_click_clears, "Clicking empty space clears the selection");
                    }
                    2 => {
                        ui.checkbox(&mut self.fit, "Shrink to fit window when opening an image");
                        ui.checkbox(&mut self.enlarge_small, "Enlarge smaller images to fill the window");
                        ui.label("Viewer background follows the theme.");
                    }
                    3 => {
                        ui.add(egui::Slider::new(&mut self.slide_secs, 0.5..=10.0).text("seconds per image"));
                        ui.checkbox(&mut self.random_slides, "Random order");
                        ui.checkbox(&mut self.slideshow, "Slide show running");
                        ui.label(egui::RichText::new(
                            "The show walks the selection, or the folder when nothing is selected, and stops after the last image.").weak());
                    }
                    5 => {
                        ui.label("Program that EDIT... sends the selected images to:");
                        ui.text_edit_singleline(&mut self.editor_cmd);
                        ui.horizontal(|ui| {
                            if ui.button("Browse for folder...").clicked() {
                                if let Some(dir) = pickdir::pick_folder("Folder that holds the editor") {
                                    self.editor_pick = pickdir::exes_in(&dir);
                                }
                            }
                            if !self.editor_pick.is_empty() {
                                ui.menu_button("found programs", |ui| {
                                    for exe in self.editor_pick.clone() {
                                        let label = exe.file_name().map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        if ui.button(label).clicked() {
                                            self.editor_cmd = exe.display().to_string();
                                            ui.close_menu();
                                        }
                                    }
                                });
                            }
                            if !self.editor_cmd.trim().is_empty() {
                                if ui.button("Test with this folder").clicked() {
                                    let mut cmd = std::process::Command::new(self.editor_cmd.trim());
                                    cmd.arg(self.root.clone());
                                    match hidden(&mut cmd).spawn() {
                                        Ok(_) => self.status = "editor started".into(),
                                        Err(e) => self.status = format!("editor failed: {e}"),
                                    }
                                }
                            }
                        });
                        ui.label(egui::RichText::new(
                            "The right-click menu entry EDIT... passes every selected file as an argument.").weak());
                    }
                    _ => {
                        ui.horizontal(|ui| {
                            for (lbl, mode) in [("auto", 0u8), ("dark", 1), ("light", 2), ("grey", 3)] {
                                ui.selectable_value(&mut self.theme_mode, mode, lbl);
                            }
                        });
                        ui.checkbox(&mut self.purge_on_exit, "Purge thumbnail cache on exit");
                        let mut cached = self.cache.enabled;
                        if ui.checkbox(&mut cached, "Keep a thumbnail cache on disk").changed() {
                            self.cache = cache::Cache::new(cached);
                            if !cached { self.cache.purge(); }
                            let root = self.root.clone();
                            self.scan(root);
                        }
                        ui.label(egui::RichText::new(
                            "Purge on exit empties the cache when the window closes; a folder opened afterwards is decoded again once and cached again.").weak());
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new("Browser / File List / Filing / Miscellaneous tabs are not implemented yet.").small().weak());
            });
            self.show_options = open;
        }
    }

    /// Rename a whole selection with a running number - the original's "Rename series".
    /// Contact sheet options: thumbnail size, columns, images per sheet, file name
    /// (with a # counter) and output folder.
    /// Format conversion dialog, mirroring the right-click Convert of the original.
    /// Image properties: a preview and the file facts on one tab, EXIF on a second that
    /// only appears when the file records any. Erase EXIF works on JPEGs.
    fn show_props_dialog(&mut self, ctx: &egui::Context) {
        if self.props_path.is_none() { self.props_path = self.sel_path(); }
        let Some(path) = self.props_path.clone() else { self.dlg = None; return };
        let e = if let Some(c) = self.exif_cache.get(&path) { c.clone() } else {
            let got = legacy::exif::summary_from_path(&path);
            self.exif_cache.insert(path.clone(), got.clone());
            got
        };
        let has_exif = !e.make.is_empty() || !e.model.is_empty() || e.iso > 0 || e.f_number > 0.0;
        let md = std::fs::metadata(&path).ok();
        let bytes = md.as_ref().map(|m| m.len()).unwrap_or(0);
        let created = md.as_ref().and_then(|m| m.created().ok())
            .map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).unwrap_or(0);
        let modified = md.as_ref().and_then(|m| m.modified().ok())
            .map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)).unwrap_or(0);
        let dims = self.thumbs.get(self.selected.unwrap_or(0)).map(|t| t.dims).unwrap_or((0, 0));
        let thumb_tex = self.thumbs.get(self.selected.unwrap_or(0)).and_then(|t| t.tex.clone());
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let is_jpeg = path.extension().map(|x| {
            let x = x.to_string_lossy().to_ascii_lowercase();
            x == "jpg" || x == "jpeg"
        }).unwrap_or(false);
        let mut win_open = true;
        let mut close_btn = false;
        let mut want_convert = false;
        let mut erase = false;
        egui::Window::new("Image properties").collapsible(false).resizable(true)
            .default_width(520.0)
            .default_pos([240.0, 140.0]).open(&mut win_open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.props_tab, 0, "Info");
                    if has_exif && ui.selectable_value(&mut self.props_tab, 1, "EXIF").clicked() {}
                    if !has_exif { self.props_tab = 0; }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    // little preview, like Photoshop's File Information
                    match &thumb_tex {
                        Some(tex) => {
                            let size = egui::vec2(160.0, 120.0);
                            ui.add(egui::Image::new((tex.id(), tex.size_vec2())).max_size(size));
                        }
                        None => { ui.allocate_space(egui::vec2(160.0, 120.0)); }
                    }
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(name.clone()).strong());
                        egui::Grid::new("props_grid").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                            if self.props_tab == 0 {
                                ui.label("Pixel size");
                                ui.label(format!("{} x {}", dims.0, dims.1));
                                ui.end_row();
                                ui.label("File size");
                                ui.label(if bytes >= 1_048_576 { format!("{:.2} MB", bytes as f64 / 1_048_576.0) }
                                          else { format!("{} KB", (bytes / 1024).max(1)) });
                                ui.end_row();
                                ui.label("Created");
                                ui.label(fmt_time(created));
                                ui.end_row();
                                ui.label("Modified");
                                ui.label(fmt_time(modified));
                                ui.end_row();
                                ui.label("Folder");
                                ui.label(path.parent().map(|p| p.display().to_string()).unwrap_or_default());
                                ui.end_row();
                            } else {
                                ui.label("Camera");
                                ui.label(camera_label(&e));
                                ui.end_row();
                                ui.label("Lens");
                                ui.label(&e.lens);
                                ui.end_row();
                                ui.label("ISO");
                                ui.label(if e.iso > 0 { e.iso.to_string() } else { String::new() });
                                ui.end_row();
                                ui.label("Aperture");
                                ui.label(fmt_aperture(&e));
                                ui.end_row();
                                ui.label("Shutter");
                                ui.label(fmt_shutter(&e));
                                ui.end_row();
                                ui.label("Focal length");
                                ui.label(fmt_focal(&e));
                                ui.end_row();
                                ui.label("Taken");
                                ui.label(&e.date);
                                ui.end_row();
                            }
                        });
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Convert to...").clicked() { want_convert = true; }
                    if ui.add_enabled(is_jpeg && has_exif, egui::Button::new("Remove EXIF"))
                        .on_hover_text("strips the EXIF block; JPEG only, the image data is untouched")
                        .clicked() { erase = true; }
                    if ui.button("Close").clicked() { close_btn = true; }
                });
            });
        if close_btn { win_open = false; }
        if want_convert { self.dlg = Some(Dlg::Convert); return; }
        if erase {
            match legacy::exif::strip_app1(&path) {
                Ok(n) if n > 0 => {
                    self.exif_cache.remove(&path);
                    self.status = format!("removed EXIF ({} bytes)", n);
                }
                Ok(_) => self.status = "no EXIF block found".into(),
                Err(e) => self.status = format!("EXIF removal failed: {e}"),
            }
        }
        if !win_open { self.dlg = None; self.props_path = None; }
    }

    /// Transform dialog, after the original: a mini preview and the five toggles.
    fn show_transform_dialog(&mut self, ctx: &egui::Context) {
        if self.tf_path.is_none() { self.tf_path = self.sel_path(); }
        let Some(path) = self.tf_path.clone() else { self.dlg = None; return };
        if !path.exists() { self.tf_path = None; self.dlg = None; return; }
        let n = { let s = self.sel_paths(); if s.is_empty() { 1 } else { s.len() } };
        let thumb = self.thumbs.get(self.selected.unwrap_or(0)).and_then(|t| t.tex.clone());
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut win_open = true;
        let mut ok = false;
        let mut cancel = false;
        egui::Window::new("Transform").collapsible(false).resizable(false)
            .default_pos([280.0, 180.0]).open(&mut win_open).show(ctx, |ui| {
                ui.label(egui::RichText::new(name).strong());
                ui.label(egui::RichText::new(if n > 1 { format!("applies to all {} selected images", n) }
                                             else { "applies to the selected image".to_string() }).weak());
                ui.add_space(6.0);
                let box_size = egui::vec2(220.0, 170.0);
                let (rect, _) = ui.allocate_exact_size(box_size, egui::Sense::hover());
                ui.painter().rect_filled(rect, 3.0, egui::Color32::from_gray(24));
                if let Some(tex) = &thumb {
                    let (w, h) = (tex.size_vec2().x, tex.size_vec2().y);
                    // which way round is the result? the toggles compose in order
                    let mut swap = false;
                    let (mut a, mut b) = (1.0f32, 0.0f32); // u' = a*u + ... simplified below
                    let _ = (&mut a, &mut b);
                    for (i, on) in self.tf_ops.iter().enumerate() {
                        if *on && (i == 0 || i == 2) { swap = !swap; }
                    }
                    let (iw, ih) = if swap { (h, w) } else { (w, h) };
                    let s = (box_size.x / iw).min(box_size.y / ih).min(if swap { box_size.x / ih } else { 1.0 } * 100.0);
                    let size = egui::vec2(iw * s.min(box_size.x / iw), ih * s.min(box_size.y / ih));
                    let target = egui::Rect::from_center_size(rect.center(), size);
                    // map each source corner to its place in the result
                    let mut mesh = egui::Mesh::with_texture(tex.id());
                    let mut corner = |u: f32, v: f32| {
                        let (mut x, mut y) = (u, v);
                        for (i, on) in self.tf_ops.iter().enumerate() {
                            if !*on { continue; }
                            let (nx, ny) = match i {
                                0 => (y, 1.0 - x),          // turn left
                                1 => (1.0 - x, 1.0 - y),    // 180
                                2 => (1.0 - y, x),          // turn right
                                3 => (1.0 - x, y),          // mirror horizontal
                                _ => (x, 1.0 - y),          // mirror vertical
                            };
                            x = nx; y = ny;
                        }
                        let pos = egui::pos2(
                            target.min.x + x * target.width(),
                            target.min.y + y * target.height(),
                        );
                        (pos, egui::pos2(u, v))
                    };
                    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                        let (pos, uv) = corner(u, v);
                        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: egui::Color32::WHITE });
                    }
                    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
                    ui.painter().add(egui::Shape::mesh(mesh));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (i, label) in ["Turn left", "180", "Turn right", "Mirror H", "Mirror V"].iter().enumerate() {
                        let btn = egui::Button::new(*label).selected(self.tf_ops[i]);
                        if ui.add(btn).clicked() {
                            let now = !self.tf_ops[i];
                            self.tf_ops[i] = now;
                            // turning both ways at once is meaningless: the last click wins
                            if now && i == 0 { self.tf_ops[2] = false; }
                            if now && i == 2 { self.tf_ops[0] = false; }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new("JPEG rotations are lossless; other formats are re-encoded.").weak());
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Apply").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
        if ok {
            let mut ops: Vec<u8> = Vec::new();
            for (i, on) in self.tf_ops.iter().enumerate() { if *on { ops.push(i as u8); } }
            self.dlg = None;
            self.tf_ops = [false; 5];
            self.apply_transforms(&ops);
            return;
        }
        if cancel || !win_open { self.dlg = None; self.tf_ops = [false; 5]; self.tf_path = None; }
    }

    fn show_convert_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let sel = self.sel_paths();
        let n = if sel.is_empty() { self.action_files().len() } else { sel.len() };
        let scope = if sel.is_empty() { "in this folder" } else { "selected" };
        egui::Window::new("Format conversion").collapsible(false).resizable(false)
            .default_pos([240.0, 150.0]).open(&mut open).show(ctx, |ui| {
                ui.label(format!("{} image(s) {}.", n, scope));
                egui::Grid::new("conv").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Destination format");
                    ui.horizontal(|ui| {
                        for (label, val) in [("PNG", "png"), ("JPG", "jpg"), ("BMP", "bmp"), ("GIF", "gif"), ("TIFF", "tif"), ("WEBP", "webp")] {
                            ui.selectable_value(&mut self.conv_fmt, val.to_string(), label);
                        }
                    });
                    ui.end_row();
                    ui.label("To folder");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.conv_dir);
                        // the shell's own folder picker: no path typing needed
                        if ui.button("Browse...").clicked() {
                            if let Some(dir) = pickdir::pick_folder("Convert into this folder") {
                                self.conv_dir = dir.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("If the file exists");
                    let same_dir = self.conv_dir.trim().is_empty()
                        || std::path::Path::new(self.conv_dir.trim()) == self.root.as_path();
                    ui.add_enabled_ui(same_dir, |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.conv_overwrite, 1, "Overwrite");
                            ui.selectable_value(&mut self.conv_overwrite, 2, "Skip");
                        });
                    });
                    ui.end_row();
                    ui.label("Quality");
                    let has_quality = self.conv_fmt == "jpg" || self.conv_fmt == "webp";
                    ui.add_enabled(has_quality,
                        egui::Slider::new(&mut self.conv_quality, 1..=100).suffix(" %"))
                        .on_disabled_hover_text("this format has no quality setting");
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.conv_remove, "Remove the original after a successful conversion");
                    ui.end_row();
                });
                ui.label(egui::RichText::new("An empty folder converts beside the originals.").weak());
                ui.label(egui::RichText::new("Quality applies to JPG and WebP.").weak());
                ui.label(egui::RichText::new("PCX and TGA are read-only here; DNG needs a raw encoder, so TIFF is the archival choice.").weak());
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Convert").clicked() { ok = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
        if ok { self.dlg = None; self.do_convert(); }
        else if cancel || !open { self.dlg = None; }
    }

    /// About box: version, decoders, licence. A normal dialog, closable with ESC.
    /// Blocking progress dialog for contact sheet / gallery / conversion: it dims the
    /// rest of the window and can be cancelled with the button or ESC.
    fn show_progress_dialog(&mut self, ctx: &egui::Context) {
        if self.bg_task.is_none() { return; }
        let mut cancel = false;
        let label = self.bg_label.clone();
        // dim everything behind, and swallow clicks so the window really is blocked
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("bg_dim"))
            .fixed_pos(screen.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                ui.painter().rect_filled(screen, 0.0, egui::Color32::from_black_alpha(150));
            });
        egui::Window::new("Working").collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
                if let Some(counter) = &self.bg_counter {
                    let done = counter.load(std::sync::atomic::Ordering::Relaxed);
                    let total = self.bg_total.max(1);
                    let frac = (done as f32 / total as f32).clamp(0.0, 1.0);
                    ui.add_space(6.0);
                    ui.add(egui::ProgressBar::new(frac).show_percentage()
                        .text(format!("{} / {}", done, total)));
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("ESC or Cancel stops after the current image.").weak());
                ui.add_space(6.0);
                if ui.button("Cancel").clicked() { cancel = true; }
            });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel || esc {
            self.bg_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.status = "cancelling...".into();
        }
    }

    /// Tools > Cache: the settings that used to be loose on the toolbar, plus the
    /// statistics that used to hide under a Database menu.
    fn show_cache_window(&mut self, ctx: &egui::Context) {
        if !self.show_cache { return; }
        let mut open = true;
        egui::Window::new("Cache").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            let mut on = self.cache.enabled;
            if ui.checkbox(&mut on, "Cache thumbnails to disk").changed() {
                self.cache = cache::Cache::new(on);
                let root = self.root.clone();
                self.scan(root);
            }
            ui.separator();
            let (files, bytes) = self.cache.stats();
            ui.label(format!("{} files, {:.1} MiB on disk", files, bytes as f64 / 1_048_576.0));
            ui.label(egui::RichText::new(cache::Cache::dir_hint()).weak());
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Purge now").clicked() {
                    let n = self.cache.purge();
                    self.status = format!("purged {} thumbs", n);
                }
                if ui.button("Close").clicked() { self.show_cache = false; }
            });
        });
        if !open { self.show_cache = false; }
    }

    /// Help > Keyboard shortcuts.
    fn show_keys_window(&mut self, ctx: &egui::Context) {
        if !self.show_keys { return; }
        let mut open = true;
        egui::Window::new("Keyboard shortcuts").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            egui::Grid::new("keys").num_columns(2).spacing([18.0, 4.0]).striped(true).show(ui, |ui| {
                for (k, what) in [
                    ("Arrow keys", "move the selection / previous and next image"),
                    ("Shift + arrows", "extend the selection"),
                    ("PAGE UP / PAGE DOWN", "previous / next image"),
                    ("RETURN", "open full screen, and return to the grid"),
                    ("ESC", "leave full screen or close a dialog"),
                    ("Mouse wheel", "previous / next image in full screen"),
                    ("CTRL + wheel", "zoom in full screen"),
                    ("+ / -", "zoom in and out"),
                    ("C", "zoom 100% (fit toggles)"),
                    ("CTRL+C / CTRL+V", "copy and paste files"),
                    ("F2", "rename"),
                    ("Delete", "delete the selection"),
                    ("F5", "refresh the folder"),
                    ("CTRL+A", "select all"),
                ] {
                    ui.label(egui::RichText::new(k).strong());
                    ui.label(what);
                    ui.end_row();
                }
            });
            ui.separator();
            ui.label(egui::RichText::new("Right-click for file operations: convert, properties, copy, move, delete.").weak());
        });
        if !open { self.show_keys = false; }
    }

    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about { return; }
        let mut open = true;
        let mut about_install = false;
        let mut about_purge = false;
        egui::Window::new("About DET_VIEW").collapsible(false).resizable(false)
            .default_pos([260.0, 160.0]).open(&mut open).show(ctx, |ui| {
                ui.heading(format!("DET_VIEW {}", env!("CARGO_PKG_VERSION")));
                if install::app_installed() {
                    ui.label(egui::RichText::new(
                        format!("Installed in {}", install::programs_dir().display())).small());
                } else {
                    ui.label(egui::RichText::new("Running as a portable folder").small());
                    if ui.button("Install me").on_hover_text(
                        "copy to %LOCALAPPDATA%\\Programs and add Desktop / Start Menu shortcuts").clicked() {
                        about_install = true;
                    }
                }
                ui.label("A fast image browser and viewer for Windows x64.");
                ui.label(egui::RichText::new("MIT licensed - https://github.com/RetroUpgrade-YouTube/det_view").weak());
                ui.horizontal(|ui| {
                    if ui.button("Clear cache").on_hover_text("delete the thumbnail cache").clicked() {
                        about_purge = true;
                    }
                    ui.label(egui::RichText::new(format!("{} files", self.thumbs.len())).weak());
                });
                ui.separator();
                ui.label(egui::RichText::new("Decoders built in").strong());
                ui.label("JPEG, PNG, GIF, BMP, TIFF, WebP, ICO, TGA, PCX, DIB, DCX, PSD, Utah RLE, WMF, EMF");
                ui.label("Camera raw: CR2, CR3, CRW, NEF, NRW, ARW, SRF, SR2, DNG, ORF, RW2, RAF, PEF, SRW, MRW, 3FR, ERF, MEF, MOS, X3F");
                ui.label(egui::RichText::new("RAW uses dcraw when a dcraw.exe sits next to the program, otherwise the built-in decoder, otherwise the camera preview.").weak());
                ui.separator();
                let (cache_files, cache_bytes) = self.cache.stats();
                ui.label(format!("Thumbnail cache: {} files, {:.1} MiB", cache_files, cache_bytes as f64 / 1_048_576.0));
                ui.label(egui::RichText::new(cache::Cache::dir_hint()).weak());
                ui.separator();
                ui.label(format!("Settings: {}", settings::path().map(|p| p.display().to_string()).unwrap_or_default()));
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() { self.show_about = false; }
                });
            });
        if about_purge {
            let n = self.cache.purge();
            self.status = format!("purged {} cached thumbnail(s)", n);
        }
        if about_install {
            match install::copy_to_programs().and_then(|d| install::make_shortcuts().map(|_| d)) {
                Ok(dir) => self.status = format!("installed to {}", dir.display()),
                Err(e) => self.status = format!("install failed: {e}"),
            }
        }
        if !open { self.show_about = false; }
    }

    /// HTML gallery options before anything is written.
    fn show_gallery_dialog(&mut self, ctx: &egui::Context) {
        if !self.gal_dialog { return; }
        let mut win_open = true;
        let mut build = false;
        let mut cancel = false;
        let n = { let s = self.sel_paths(); if s.is_empty() { self.action_files().len() } else { s.len() } };
        egui::Window::new("HTML gallery").collapsible(false).resizable(false)
            .default_pos([260.0, 170.0]).open(&mut win_open).show(ctx, |ui| {
                ui.label(format!("{} image(s)", n));
                ui.checkbox(&mut self.gal_show_name, "file name under each image");
                ui.checkbox(&mut self.gal_strip_ext, "hide the file extension in the caption");
                let existing: Vec<&str> = ["ImageMap.htm", "thumbs"]
                    .into_iter().filter(|n| self.root.join(n).exists()).collect();
                if !existing.is_empty() {
                    ui.label(egui::RichText::new(format!("{} already exists here and will be replaced",
                        existing.join(" and "))).color(egui::Color32::from_rgb(220, 150, 60)));
                }
                ui.horizontal(|ui| {
                    ui.label("Image size");
                    ui.add(egui::Slider::new(&mut self.gal_px, 80..=800).suffix(" px"));
                });
                ui.horizontal(|ui| {
                    ui.label("Image format");
                    for f in ["JPG", "WebP", "PNG"] {
                        ui.selectable_value(&mut self.gal_fmt, f.to_string(), f);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Build").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) { build = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
        if build { self.gal_dialog = false; self.do_gallery(); }
        if cancel || !win_open { self.gal_dialog = false; }
    }

    fn show_sheet_dialog(&mut self, ctx: &egui::Context) {
        if self.sheet_for.as_ref() != Some(&self.root) {
            // the folder changed under the dialog: close instead of building the wrong sheet
            if self.sheet_for.is_some() { self.dlg = None; return; }
            self.sheet_for = Some(self.root.clone());
        }
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let sel = self.sel_paths();
        let total = if sel.is_empty() { self.action_files().len() } else { sel.len() };
        let scope = if sel.is_empty() { "images in this folder" } else { "selected images" };
        egui::Window::new("Contact sheet").collapsible(false).resizable(false)
            .default_pos([220.0, 140.0]).open(&mut open).show(ctx, |ui| {
                ui.label(format!("{} {}.", total, scope));
                egui::Grid::new("sheet_opts").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Thumbnail size");
                    ui.add(egui::DragValue::new(&mut self.sheet_cell).speed(4.0).range(48..=1024).suffix(" px"));
                    ui.end_row();
                    ui.label("Columns");
                    ui.add(egui::DragValue::new(&mut self.sheet_cols).speed(0.2).range(1..=20));
                    ui.end_row();
                    ui.label("Labels");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.sheet_show_name, "file name");
                        ui.checkbox(&mut self.sheet_show_dims, "pixels");
                        ui.checkbox(&mut self.sheet_show_size, "file size");
                    });
                    ui.end_row();
                    ui.label("Images per sheet");
                    ui.add(egui::DragValue::new(&mut self.sheet_per).speed(1.0).range(0..=5000));
                    ui.end_row();
                    ui.label("File name");
                    ui.text_edit_singleline(&mut self.sheet_name);
                    ui.end_row();
                    ui.label("Folder");
                    ui.text_edit_singleline(&mut self.sheet_dir);
                    ui.end_row();
                });
                ui.label(egui::RichText::new("A run of # becomes the sheet number: sheet_###.png gives sheet_001.png, sheet_002.png ...").weak());
                ui.label(egui::RichText::new("Images per sheet 0 = everything on one sheet. Empty folder = beside the images.").weak());
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Build").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });
        if ok {
            self.dlg = None;
            self.do_sheet();
        } else if cancel || !open {
            self.dlg = None;
        }
    }

    fn show_rename_series(&mut self, ctx: &egui::Context) {
        // F2 with nothing selected means "this folder" (Detlef renames a folder of 1230
        // images); an emptied selection must not close the dialog while it is open
        let sel = self.sel_paths();
        let scope = if sel.is_empty() { self.action_files() } else { sel };
        let names: Vec<String> = scope.iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect();
        if names.is_empty() {
            self.status = "rename: nothing in this folder to rename".into();
            return;
        }
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let mut tpl = self.rename_tpl.clone();
        // the number the user typed wins. Forcing it to the first free number meant a
        // folder of 1230 images could never start below 10000 (Detlef).
        let mut start = if self.rename_start == 0 { self.next_free_start() } else { self.rename_start };

        egui::Window::new("Rename series").collapsible(false).resizable(false)
            .open(&mut open).show(ctx, |ui| {
                ui.label("Use #'s for the running number, * for the original name.");
                ui.horizontal(|ui| {
                    ui.label("Template:");
                    ui.text_edit_singleline(&mut tpl);
                    // the last five templates, the way the original remembered them
                    if !self.rename_history.is_empty() {
                        let mut pick: Option<String> = None;
                        ui.menu_button("history", |ui| {
                            for t in self.rename_history.clone() {
                                if ui.button(&t).clicked() { pick = Some(t); ui.close_menu(); }
                            }
                        });
                        if let Some(t) = pick { tpl = t; }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Start at:");
                    ui.add(egui::DragValue::new(&mut start).speed(1.0).range(0..=999999));
                });
                ui.separator();
                let plan = lightbox::plan(&names, &tpl, start as i64);
                let existing: std::collections::BTreeSet<String> =
                    names.iter().map(|n| n.to_ascii_lowercase()).collect();
                let clashes = plan.iter().filter(|(o, n)|
                    existing.contains(&n.to_ascii_lowercase()) && !o.eq_ignore_ascii_case(n)).count();
                if clashes > 0 {
                    ui.label(egui::RichText::new(format!(
                        "{} target name(s) already exist - shown in red. Pick a different start number.",
                        clashes)).color(egui::Color32::from_rgb(235, 105, 85)));
                }
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    egui::Grid::new("rename_series").striped(true).show(ui, |ui| {
                        ui.label(egui::RichText::new("Old name").strong());
                        ui.label(egui::RichText::new("New name").strong());
                        ui.end_row();
                        for (o, n) in &plan {
                            ui.label(o);
                            // a name that is already taken is red, so an automatic
                            // correction is visible instead of silent (Detlef)
                            let clash = existing.contains(&n.to_ascii_lowercase())
                                && !o.eq_ignore_ascii_case(n);
                            if clash {
                                ui.label(egui::RichText::new(n).color(egui::Color32::from_rgb(235, 105, 85)));
                            } else {
                                ui.label(n);
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });

        self.rename_tpl = tpl;
        self.rename_start = start;
        if ok && !self.rename_tpl.is_empty() {
            self.rename_history.retain(|t| t != &self.rename_tpl);
            self.rename_history.insert(0, self.rename_tpl.clone());
            self.rename_history.truncate(5);
        }

        if ok {
            let plan = lightbox::plan(&names, &self.rename_tpl, self.rename_start as i64);
            let dir = self.root.clone();
            let (mut done, mut failed) = (0usize, 0usize);
            for (old, new) in plan {
                if old == new { continue; }
                if std::fs::rename(dir.join(&old), dir.join(&new)).is_ok() { done += 1 } else { failed += 1 }
            }
            self.status = if failed > 0 {
                format!("renamed {}, {} failed (name in use?)", done, failed)
            } else {
                format!("renamed {} file(s)", done)
            };
            self.sel_set.clear();
            let root = self.root.clone();
            self.scan(root);
            self.dlg = None;
        } else if cancel || !open {
            self.dlg = None;
        }
    }

    /// The File/Edit/View/Go/Tools/Plug-ins/Database/Help bar.
    fn menu_bar(&mut self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New Folder").clicked() { act = Some(Act::NewFolder); ui.close_menu(); }
                if ui.button("Open Folder...").clicked() { act = Some(Act::OpenFolder); ui.close_menu(); }
                if ui.button("Preview").clicked() { act = Some(Act::Open); ui.close_menu(); }
                ui.separator();
                if ui.button("Properties...").clicked() { act = Some(Act::Props); ui.close_menu(); }
                ui.separator();
                if ui.button("Exit").clicked() { act = Some(Act::Exit); ui.close_menu(); }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Cut").clicked() { act = Some(Act::Cut); ui.close_menu(); }
                if ui.button("Copy").clicked() { act = Some(Act::Copy); ui.close_menu(); }
                if ui.button("Paste").clicked() { act = Some(Act::Paste); ui.close_menu(); }
                if ui.button("Delete").clicked() { act = Some(Act::Delete); ui.close_menu(); }
                ui.separator();
                if ui.button("Select All Files").clicked() { act = Some(Act::SelectAll); ui.close_menu(); }
                ui.separator();
                if ui.button("Copy To...").clicked() { act = Some(Act::CopyTo); ui.close_menu(); }
                if ui.button("Move To...").clicked() { act = Some(Act::MoveTo); ui.close_menu(); }
                if ui.button("Rename").clicked() { act = Some(Act::Rename); ui.close_menu(); }

            });
            ui.menu_button("View", |ui| {
                if ui.button("Thumbnails").clicked() { act = Some(Act::Thumb(112)); ui.close_menu(); }
                if ui.button("Large Icons").clicked() { act = Some(Act::Thumb(192)); ui.close_menu(); }
                if ui.button("Small Icons").clicked() { act = Some(Act::Thumb(72)); ui.close_menu(); }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.view_list, false, "Thumbnails");
                    ui.selectable_value(&mut self.view_list, true, "Details");
                });
                ui.checkbox(&mut self.show_left, "Drives and folders pane");
                ui.checkbox(&mut self.show_right, "Preview and adjustments pane");
                ui.checkbox(&mut self.show_labels, "File size and dimensions under thumbnails");
                if ui.checkbox(&mut self.show_system, "Show system folders").changed() {
                    let root = self.root.clone();
                    self.scan(root);
                }
                ui.checkbox(&mut self.fit, "Fit to window");
                ui.checkbox(&mut self.full_screen, "Full screen image (F11)");
                ui.separator();
                ui.checkbox(&mut self.auto_refresh, "Auto-Refresh");
                ui.separator();
                if ui.button("Refresh").clicked() { act = Some(Act::Refresh); ui.close_menu(); }
            });

            ui.menu_button("Tools", |ui| {
                if ui.button("Options...").clicked() { act = Some(Act::Options); ui.close_menu(); }
                ui.separator();
                if ui.button("Levels / Adjust").clicked() { act = Some(Act::Levels); ui.close_menu(); }
                if ui.button("Contact Sheet").clicked() { act = Some(Act::Sheet); ui.close_menu(); }
                if ui.button("HTML Gallery").clicked() { act = Some(Act::Gallery); ui.close_menu(); }
                if ui.button("Lightbox").clicked() { act = Some(Act::Lightbox); ui.close_menu(); }
                ui.separator();
                if ui.button("Convert selection to...").clicked() { act = Some(Act::Convert); ui.close_menu(); }
                if install::app_installed() {
                    if ui.button("Uninstall...").clicked() { act = Some(Act::RemoveFromPc); ui.close_menu(); }
                } else {
                    if ui.button("Install on this PC...").clicked() { act = Some(Act::InstallOnPc); ui.close_menu(); }
                }
                ui.separator();
                if ui.button("Check for updates").clicked() { act = Some(Act::CheckUpdates); ui.close_menu(); }
                if ui.button("Associate image types with DET_VIEW...").clicked() { act = Some(Act::Associate); ui.close_menu(); }
            });
            // the decoder list is part of About now; cache lives under Tools
            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard shortcuts").clicked() { act = Some(Act::Shortcuts); ui.close_menu(); }
                ui.separator();
                if ui.button("About DET_VIEW").clicked() { act = Some(Act::About); ui.close_menu(); }
            });
        });
        act
    }
}


impl Drop for App {
    fn drop(&mut self) {
        if self.purge_on_exit {
            let n = self.cache.purge();
            elog!("purged {} cached thumbnails", n);
        }
    }
}

impl eframe::App for App {
    /// Always clear to a fully opaque colour. On some virtual adapters (WARP in a VM)
    /// the surface ends up composited with partial alpha, which lets the desktop show
    /// through the window and makes every label look washed out.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let c = visuals.panel_fill.to_normalized_gamma_f32();
        [c[0], c[1], c[2], 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.geo_on {
            self.geo.clear();
            self.geo_scale = ctx.pixels_per_point();
        }
        // true while a text field owns the keyboard: shortcuts must not fire then, or
        // typing a rename template also shuffled the images behind the dialog (Detlef)
        // Textures must never be dropped after the frame has drawn them: applying a
        // transform used to clear the thumbnail cache *after* the grid had painted,
        // and wgpu rejected the frame ("Texture ... has been destroyed"). Any work that
        // frees textures now happens here, before a single widget is drawn.
        if let Some(idx) = self.reselect_after_scan.take() {
            if self.thumbs.is_empty() {
                self.view_mode = false;   // nothing left: leave full screen
                self.selected = None;
            } else {
                self.selected = Some(idx.min(self.thumbs.len() - 1));
                self.scroll_to_sel = true;
            }
        }
        if !self.select_after_scan.is_empty() {
            let want = std::mem::take(&mut self.select_after_scan);
            for (i, t) in self.thumbs.iter().enumerate() {
                if want.iter().any(|w| w == &t.path) { self.sel_set.insert(i); }
            }
            self.selected = self.sel_set.iter().min().copied().or(self.selected);
        }
        // Clicking empty space clears the selection - handled at frame level so no scroll
        // area or panel can swallow it (Detlef: "it does nothing").
        if self.empty_click_clears && !self.view_mode && self.dlg.is_none() && self.inline_edit.is_none() {
            let released = ctx.input(|i| i.pointer.primary_released());
            if released && !self.press_dragged {
                if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                    let in_pane = self.pane_rect.map(|r| r.contains(p)).unwrap_or(false);
                    let hit = self.tile_rects.iter().any(|(_, r)| r.contains(p));
                    if in_pane && !hit {
                        self.sel_set.clear();
                        self.selected = None;
                    }
                }
            }
        }
        // Ask once per start: one background request costs nothing, and being told about a
        // release the day after installing it is not what a user expects. The guard against
        // repeating a popup is per version and per day, not a 24-hour mute.
        if !self.update_checked {
            self.update_checked = true;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || { let _ = tx.send(update::latest()); });
            self.update_rx = Some(rx);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let mut m = settings::load();
            m.insert("last_update_check".to_string(), now.to_string());
            settings::save(&m);
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                self.update_rx = None;
                if let Ok(latest) = result {
                    let skipped = settings::load().get("skipped_update")
                        .map(|v| v == latest.tag.as_str()).unwrap_or(false);
                    let day = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
                    let notified = settings::load().get("notified_update").cloned().unwrap_or_default();
                    let key = format!("{}:{}", latest.tag, day);
                    if update::is_newer(&latest.tag, env!("CARGO_PKG_VERSION")) && !skipped
                        && notified != key {
                        let mut m = settings::load();
                        m.insert("notified_update".to_string(), key);
                        settings::save(&m);
                        self.update_offer = Some(latest.url.clone());
                        // never steal the keyboard from an open dialog
                        if self.dlg.is_none() && self.inline_edit.is_none() {
                            self.dlg = Some(Dlg::UpdateOffer(latest.tag.clone(), latest.url.clone()));
                        } else {
                            self.update_pending = Some((latest.tag.clone(), latest.url.clone()));
                        }
                    }
                }
            }
        }
        if self.dlg.is_none() && self.inline_edit.is_none() {
            if let Some((tag, url)) = self.update_pending.take() {
                self.dlg = Some(Dlg::UpdateOffer(tag, url));
            }
        }
        // Screenshots: when the clipboard gains an image (and no files), offer to save it.
        let seq = clipimg::sequence();
        if seq != self.clip_seq {
            self.clip_seq = seq;
            self.clip_prompted = false;
            if clipimg::has_image() {
                if let Some(img) = clipimg::read_image() {
                    self.clip_image = Some(img);
                }
            }
        }
        if self.clip_image.is_some() && !self.clip_prompted
            && self.dlg.is_none() && self.inline_edit.is_none() {
            self.clip_prompted = true;
            self.dlg_buf = self.default_clip_name();
            self.dlg_buf_focus = false;
            self.dlg = Some(Dlg::ClipboardImage);
        }
        if let Some(target) = self.pending_scan.take() {
            self.pending_rescan = false;
            self.preview_tex = None;
            self.preview_for = None;
            self.preview_cache.clear();
            self.scan_now(target);
        }
        if !self.logged_start {
            self.logged_start = true;
            Self::input_log(&format!("startup {} focused={}", env!("CARGO_PKG_VERSION"),
                ctx.input(|i| i.focused)));
        }
        if self.pending_rescan {
            self.pending_rescan = false;
            self.preview_tex = None;
            self.preview_for = None;
            self.preview_cache.clear();
            let root = self.root.clone();
            self.scan(root);
        }
        // dark/light/auto - egui's own built-in themes; auto follows the system theme (toggle ours)
        // One guard for every shortcut in the frame. It must be OUR text fields, not
        // "some widget has focus": clicking a tile used to set focus and silence DEL,
        // the clipboard keys and the arrows.
        let typing = self.path_editing || self.dlg.is_some() || self.inline_edit.is_some();
        if std::env::var_os("DET_VIEW_INPUT_LOG").is_some() {
            let keys: Vec<String> = ctx.input(|i| {
                let mut v: Vec<String> = i.raw.events.iter().map(|e| format!("{:?}", e)).collect();
                if v.len() > 8 { v.truncate(8); }
                v
            });
            if !keys.is_empty() {
                Self::input_log(&format!("keys: {} | typing={} sel={:?}",
                    keys.join(" "), typing, self.selected));
            }
        }
        if self.was_list != self.view_list {
            // switching views keeps the selection in sight (Detlef)
            self.was_list = self.view_list;
            self.scroll_to_sel = true;
        }
        let sys_dark = matches!(ctx.system_theme(), Some(egui::Theme::Dark));
        // tiles must follow the theme actually in use, not the selected mode: with
        // "auto" on a bright system the window was light and the tiles dark (Detlef)
        self.dark_ui = match self.theme_mode {
            1 => true,
            2 => false,
            3 => true,
            _ => sys_dark,
        };
        let want_key = (self.theme_mode, sys_dark);
        if self.theme_key != Some(want_key) {
            ctx.set_visuals(match self.theme_mode {
                1 => egui::Visuals::dark(),
                2 => egui::Visuals::light(),
                3 => {
                    // Photoshop-ish mid grey: easier on the eye for judging photos
                    // than either near-black or white
                    let mut v = egui::Visuals::dark();
                    v.panel_fill = egui::Color32::from_rgb(62, 64, 66);
                    v.window_fill = egui::Color32::from_rgb(54, 56, 58);
                    v.extreme_bg_color = egui::Color32::from_rgb(44, 46, 48);
                    v.faint_bg_color = egui::Color32::from_rgb(72, 74, 76);
                    v.widgets.inactive.bg_fill = egui::Color32::from_rgb(78, 80, 82);
                    v
                }
                _ => {
                    if sys_dark {
                        egui::Visuals::dark()
                    } else {
                        egui::Visuals::light()
                    }
                }
            });
            self.theme_key = Some(want_key);
        }
        if self.full_screen != self.full_screen_applied {
            self.full_screen_applied = self.full_screen;
            // a full screen image should be only the image: no frame, no buttons
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_screen));
            // and back on when leaving: without this the frame never returns and the
            // window can no longer be moved or closed (Detlef)
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.full_screen));
            self.view_zoom = 1.0;
        }
        if self.full_screen {
            // re-assert every frame: Windows can put the frame back on the transition
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        }
        self.drain(ctx);

        // current folder in the title bar
        if self.title_for.as_ref() != Some(&self.root) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "DET_VIEW {} - {}", env!("CARGO_PKG_VERSION"), self.root.display())));
            self.title_for = Some(self.root.clone());
        }
        // make the toolbar read as controls: a visible face on every widget button
        let face = if self.dark_ui { egui::Color32::from_gray(68) } else { egui::Color32::from_gray(224) };
        let field_bg = if self.dark_ui { egui::Color32::from_gray(30) } else { egui::Color32::WHITE };
        let field_stroke = if self.dark_ui { egui::Color32::from_gray(110) } else { egui::Color32::from_gray(150) };
        let hover = if self.dark_ui { egui::Color32::from_gray(84) } else { egui::Color32::from_gray(238) };
        let visuals = ctx.style().visuals.clone();
        if visuals.widgets.inactive.weak_bg_fill != face {
            let mut v = visuals;
            v.widgets.inactive.weak_bg_fill = face;
            // a white box on a white dialog was invisible (Detlef)
            v.extreme_bg_color = field_bg;
            v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, field_stroke);
            v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, field_stroke);
            v.widgets.active.bg_stroke = egui::Stroke::new(1.0, field_stroke);
            v.widgets.hovered.weak_bg_fill = hover;
            v.widgets.active.weak_bg_fill = hover;
            ctx.set_visuals(v);
        }
        self.save_settings_if_changed();

        // collect finished background work (contact sheet / HTML gallery)
        if let Some(rx) = &self.bg_task {
            match rx.try_recv() {
                Ok((msg, out)) => {
                    self.status = msg;
                    if out.is_some() { self.last_out = out; }
                    self.bg_task = None;
                    self.bg_label.clear();
                    self.bg_counter = None;
                    self.bg_total = 0;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(120));
                }
                Err(_) => { self.bg_task = None; self.bg_label.clear(); }
            }
        }

        // auto-refresh: notice files dropped into the folder while it is open
        if self.auto_refresh && self.last_poll.elapsed() > Duration::from_millis(900) {
            self.last_poll = Instant::now();
            let sig = self.dir_sig();
            if sig != self.dir_sig_set() {
                let root = self.root.clone();
                self.scan(root);
                self.status = "folder changed - refreshed".into();
            }
        }

        // files dropped onto the window are copied into the folder being shown
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()
        });
        if !dropped.is_empty() {
            let mut n = 0usize;
            for src in dropped {
                if src.is_file() {
                    if let Some(name) = src.file_name() {
                        if std::fs::copy(&src, self.root.join(name)).is_ok() { n += 1; }
                    }
                }
            }
            if n > 0 {
                self.status = format!("copied {} file(s) into this folder", n);
                let root = self.root.clone();
                self.scan(root);
            }
        }

        // adjustments belong to one image: picking another starts from neutral again.
        // The first frame is not a change - a level preset from the command line must survive.
        if self.lv_for != self.selected {
            let had_selection = self.lv_for.is_some();
            self.lv_for = self.selected;
            self.lv_preview_tex = None;
            if had_selection && self.lv != levels::Params::default() {
                self.lv = levels::Params::default();
                self.status = "adjustments reset for the new image".into();
            }
            self.lv_pending = false;
        }
        // zoom resets only when the image actually changes, so a preset survives startup
        if self.pv_for != self.selected {
            if self.pv_for.is_some() {
                self.pv_zoom = 1.0;
            }
            self.pv_for = self.selected;
        }

        // pending slider work runs here, so a throttled change is never lost
        if self.lv_pending {
            if self.last_lv.elapsed() >= Duration::from_millis(60) {
                self.last_lv = Instant::now();
                self.lv_pending = false;
                self.lv_refresh(ctx);
            } else {
                // not due yet: keep waking up, otherwise an idle app never returns here
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }

        // LightBox drag window - surface verified from CX_LightBox.APL's own strings ("Drag and drop the
        // thumbnails below to reorder the images." / "Then press OK to rename ..." / Cancel closes).
        // Row splice uses lightbox::move_item (tested); previews use the tested engine port; GUI base 1 OURS.
        if self.lb_open && self.lb_order.is_empty() {
            // reorder the SELECTED images; only fall back to the whole folder when
            // there is nothing selected (Detlef: "needs to respect a selection")
            let sel = self.sel_paths();
            let files = if sel.len() > 1 { sel } else { self.action_files() };
            self.lb_order = files.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string()).collect();
        }
        if self.lb_open {
            let mut moves: Vec<(usize, usize)> = Vec::new();
            let rows: Vec<(String, Option<egui::TextureHandle>)> = self.lb_order.iter().map(|n| (n.clone(), self.thumbs.iter().find(|t| t.path.file_name().map(|f| f.to_string_lossy() == *n).unwrap_or(false)).and_then(|t| t.tex.clone()))).collect();
            let mut tmpl = self.lb_template.clone();
        let mut start = if self.rename_start > 1 { self.rename_start } else { self.lightbox_next_free(&tmpl) };
            let mut open = true;
            let mut ok_click = false;
            let mut close_now = false;
            let mut remove_sel = false;
            egui::Window::new("Lightbox Photo Arranger").open(&mut open)
                .default_pos([120.0, 60.0]).default_size([880.0, 660.0]).resizable(true).show(ctx, |ui| {
                ui.label("Drag and drop the thumbnails to reorder them, then press OK to rename the images to the new order.");
                ui.horizontal(|ui| { ui.label("template:"); ui.text_edit_singleline(&mut tmpl); });
                ui.horizontal(|ui| {
                    ui.label("start at:");
                    // defaults to the next free number so an existing series is continued
                    ui.add(egui::DragValue::new(&mut start).clamp_range(0..=999999));
                    if ui.small_button("next free").on_hover_text(
                        "first number whose generated name does not exist yet").clicked() {
                        start = self.lightbox_next_free(&tmpl);
                    }
                });
                ui.label(egui::RichText::new("# = position number (run width = zero padding), * = original name, \\ escapes").weak());
                ui.separator();
                let sel_bg = ui.visuals().selection.bg_fill;
                let text_col = ui.visuals().text_color();
                let weak_col = ui.visuals().weak_text_color();
                let cell_w = 118.0;
                let cell_h = 142.0;
                let cols = ((ui.available_width() / cell_w).floor() as usize).max(1);
                egui::ScrollArea::vertical().max_height(ui.available_height() - 56.0).show(ui, |ui| {
                    for (row_i, chunk) in rows.chunks(cols).enumerate() {
                        ui.horizontal(|ui| {
                            for (col_i, (name, tex)) in chunk.iter().enumerate() {
                                let i = row_i * cols + col_i;
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(cell_w, cell_h), egui::Sense::click_and_drag());
                                let selected = self.lb_sel.contains(&i);
                                let dropping = resp.dnd_hover_payload::<usize>().is_some();
                                let bg = if dropping {
                                    sel_bg
                                } else if selected {
                                    sel_bg.gamma_multiply(0.55)
                                } else {
                                    ui.visuals().faint_bg_color
                                };
                                ui.painter().rect_filled(rect, 4.0, bg);
                                if let Some(t) = tex {
                                    let inner = egui::Rect::from_min_size(
                                        rect.min + egui::vec2(9.0, 9.0),
                                        egui::vec2(cell_w - 18.0, cell_h - 46.0));
                                    ui.painter().image(t.id(), inner,
                                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                        egui::Color32::WHITE);
                                }
                                let mut label = format!("{}. {}", i + 1, name);
                                if label.chars().count() > 18 {
                                    label = label.chars().take(16).collect::<String>() + "..";
                                }
                                ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 28.0),
                                    egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.5),
                                    if dropping { egui::Color32::WHITE } else { text_col });
                                let mut pl = lightbox::apply_template(name, &tmpl, i, 1);
                                if pl.chars().count() > 18 {
                                    pl = pl.chars().take(16).collect::<String>() + "..";
                                }
                                ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 12.0),
                                    egui::Align2::CENTER_CENTER, format!("-> {}", pl),
                                    egui::FontId::proportional(10.0),
                                    if dropping { egui::Color32::WHITE } else { weak_col });
                                if resp.clicked() {
                                    if selected { self.lb_sel.remove(&i); } else { self.lb_sel.insert(i); }
                                }
                                resp.dnd_set_drag_payload(i);
                                if let Some(pl_i) = resp.dnd_hover_payload::<usize>() {
                                    if ui.input(|ii| ii.pointer.primary_released()) { moves.push((*pl_i, i)); }
                                }
                            }
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Remove selected").clicked() { remove_sel = true; }
                    if ui.button("OK - rename").clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok_click = true; }
                    if ui.button("Cancel").clicked() { close_now = true; }
                    if ui.button("Help").clicked() {
                        self.status = "Lightbox: drag a thumbnail onto another to reorder, click to mark it, Remove takes it out of the rename list. # is the running number (the run width sets zero padding), * is the original name.".into();
                    }
                });
            });
            self.lb_open = if close_now { false } else { open }; // cancel closes without renaming (plugin surface)
            for (f, t) in &moves { lightbox::move_item(&mut self.lb_order, *f, *t); }
            self.lb_template = tmpl;
            if remove_sel {
                let mut idx: Vec<usize> = self.lb_sel.iter().copied().collect();
                idx.sort_unstable();
                for i in idx.into_iter().rev() {
                    if i < self.lb_order.len() { self.lb_order.remove(i); }
                }
                self.lb_sel.clear();
                self.status = "lightbox: removed from the rename list".into();
            }
            self.rename_start = start;
        if ok_click {
                let plan_rows = lightbox::plan(&self.lb_order, &self.lb_template, 1);
                let empties: Vec<&String> = plan_rows.iter().filter(|r| r.1.is_empty()).map(|r| &r.0).collect();
                let mut sorted: Vec<(String, String)> = plan_rows.clone(); sorted.sort_by(|a, b| a.1.cmp(&b.1));
                let dups: Vec<&[(String, String)]> = sorted.windows(2).filter(|w| w[0].1 == w[1].1).collect();
                // renaming onto a file that exists (and is not part of the plan) deletes it
                let clobber: Vec<String> = plan_rows.iter().filter(|(from, to)| {
                    from != to
                        && self.root.join(to).exists()
                        && !plan_rows.iter().any(|(f, _)| f == to)
                }).map(|(_, to)| to.clone()).collect();
                if !clobber.is_empty() {
                    self.dlg = Some(Dlg::Notice(format!(
                        "Nothing was renamed: {} of the generated names already exist, for example \"{}\".",
                        clobber.len(), clobber[0])));
                } else if !empties.is_empty() || !dups.is_empty() {
                    // refusals mirror the plugin's own strings (empty names / duplicate filenames)
                    self.dlg = Some(Dlg::Notice(format!(
                        "Nothing was renamed: {} generated name(s) are empty and {} are duplicates.",
                        empties.len(), dups.len())));
                } else {
                    let mut done = 0usize;
                    for (from, to) in &plan_rows {
                        if from == to { continue; }
                        match std::fs::rename(self.root.join(from), self.root.join(to)) {
                            Ok(()) => done += 1,
                            Err(e) => { self.status = format!("lightbox: rename {} failed: {}", from, e); break; }
                        }
                    }
                    if !self.status.starts_with("lightbox: rename") { self.status = format!("lightbox renamed {} file(s)", done); }
                    self.lb_order.clear(); // rebuild next open from the new state
                    // the grid still shows the old names until we rescan (Detlef)
                    self.lb_open = false;
                    self.lb_sel.clear();
                    let root = self.root.clone();
                    self.scan(root);
                }
            }
        }

        if self.slideshow
            && self.selected.is_some()
            && self.last_advance.elapsed() > Duration::from_secs_f32(self.slide_secs)
        {
            // the show walks the selection (or the folder) and STOPS after the last image;
            // it used to jump back to the first one and loop forever (Detlef)
            let last = self.show_last_index();
            let at_end = self.selected.map(|s| s >= last).unwrap_or(true);
            if at_end {
                self.slideshow = false;
                self.status = "slide show finished".into();
            } else if self.random_slides {
                // wishlist: random order, never the image that is showing now
                let pool: Vec<usize> = if self.sel_set.len() > 1 {
                    self.sel_set.iter().copied().collect()
                } else {
                    (0..self.thumbs.len()).collect()
                };
                if let Some(pick) = pick_random(&pool, self.selected.unwrap_or(0)) {
                    self.selected = Some(pick);
                    self.scroll_to_sel = true;
                }
            } else {
                self.step(1);
            }
            self.last_advance = Instant::now();
        }

        let nav_raw = |k: egui::Key| Self::raw_key(ctx, k, false);
        // HOME / END: first / last image, as in Explorer
        // CTRL+Numpad0 fits, CTRL+ALT+Numpad0 is 1:1 (Photoshop's chords)
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num0)) {
            if ctx.input(|i| i.modifiers.alt) {
                let fit = self.last_fit.max(0.0001);
                self.pv_zoom = (1.0 / fit).clamp(0.1, 12.0);
                self.status = "100%".into();
            } else {
                self.pv_zoom = 1.0;
                self.status = "fit to window".into();
            }
        }
        if !typing && nav_raw(egui::Key::Home) {
            if !self.thumbs.is_empty() {
                self.sel_set.clear();
                self.selected = Some(0);
                self.scroll_to_sel = true;
                self.sel_anchor = Some(0);
            }
        }
        if !typing && nav_raw(egui::Key::End) {
            if !self.thumbs.is_empty() {
                let last = self.thumbs.len() - 1;
                self.sel_set.clear();
                self.selected = Some(last);
                self.scroll_to_sel = true;
                self.sel_anchor = Some(last);
            }
        }
        // BACKSPACE: one level up (Explorer)
        if !typing && nav_raw(egui::Key::Backspace) {
            match self.root.parent() {
                Some(parent) => {
                    let p = parent.to_path_buf();
                    // keep the folder we came from selected in the pane (Detlef)
                    self.mark_dir = Some(self.root.clone());
                    self.mark_dir_scroll = true;
                    self.drives_view = false;
                    self.scan(p);
                }
                // a drive root has no parent: show all drives, like Explorer's "This PC"
                None => { self.drives_view = true; self.status = "This PC".into(); }
            }
        }
        // zoomed in: the cursor keys move the picture, not the selection
        let panning = self.view_mode && self.pv_zoom > 1.05;
        if panning {
            let step = 60.0;
            if nav_raw(egui::Key::ArrowLeft) { self.pending_scroll.x += step; }
            if nav_raw(egui::Key::ArrowRight) { self.pending_scroll.x -= step; }
            if nav_raw(egui::Key::ArrowUp) { self.pending_scroll.y += step; }
            if nav_raw(egui::Key::ArrowDown) { self.pending_scroll.y -= step; }
        }
        if !panning && !typing && nav_raw(egui::Key::ArrowRight) { self.nav_move(ctx, None, 1); }
        if !panning && !typing && nav_raw(egui::Key::ArrowLeft) { self.nav_move(ctx, None, -1); }
        if !panning && !typing && ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) { self.nav_move(ctx, Some(1), 0); }
        if !panning && !typing && ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) { self.nav_move(ctx, Some(-1), 0); }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // every dialog must close on ESC - the lightbox did not (Detlef)
            if self.dlg.is_some() {
                self.dlg = None;
            } else if self.lb_open {
                self.lb_open = false;
            } else if self.show_about {
                self.show_about = false;
            } else if self.show_options {
                self.show_options = false;
            } else {
                self.view_mode = false;
                self.full_screen = false;
            }
        }
        // One guard for the whole frame. It must be OUR text fields, not "some widget has
        // focus": clicking a tile used to set focus and silence DEL and the clipboard keys.
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !typing {
            if self.full_screen {
                // RETURN leaves full screen and returns to the grid (Detlef)
                self.full_screen = false;
                self.view_mode = false;
            } else if self.selected.is_some() {
                self.view_mode = true;
                self.full_screen = true;
            }
        }
        let del_in_dialog = self.dlg.is_some() && ctx.input(|i| i.raw.events.iter().any(|e| matches!(e,
            egui::Event::Key { key: egui::Key::Delete, pressed: true, modifiers, .. } if modifiers.shift)));
        if del_in_dialog { self.dlg = None; }
        if Self::raw_key(ctx, egui::Key::Delete, false) {
            Self::input_log(&format!("DEL typed={} dialog={} inline={} selected={:?}",
                typing, self.dlg.is_some(), self.inline_edit.is_some(), self.selected));
        }
        if (del_in_dialog || !typing) && Self::raw_key(ctx, egui::Key::Delete, false) {
            // Explorer: DEL asks (our delete is already permanent), SHIFT+DEL just does it
            if ctx.input(|i| i.raw.events.iter().any(|e| matches!(e,
                egui::Event::Key { key: egui::Key::Delete, pressed: true, modifiers, .. } if modifiers.shift || modifiers.command))) {
                let paths = self.sel_paths();
                let mut done = 0usize;
                let mut err = String::new();
                for p in &paths {
                    match std::fs::remove_file(p) {
                        Ok(()) => done += 1,
                        Err(e) => err = format!("{}: {}", p.file_name().unwrap_or_default().to_string_lossy(), e),
                    }
                }
                self.status = if err.is_empty() {
                    format!("deleted {} file(s)", done)
                } else {
                    format!("deleted {}, failed - {}", done, err)
                };
                let root = self.root.clone();
                self.scan(root);
            } else if self.sel_path().is_some() {
                self.dlg = Some(Dlg::ConfirmDelete);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            let root = self.root.clone();
            self.scan(root);
            self.status = "refreshed".into();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::J)) {
            // ACDSee's transform chord
            self.tf_ops = [false; 5];
            if self.sel_path().is_some() { self.dlg = Some(Dlg::Transform); }
        }
        // egui-winit does NOT deliver Key::C / Key::X / Key::V on Windows: it translates
        // them into Event::Copy / Event::Cut / Event::Paste and returns early. And
        // SHIFT+DELETE is mapped to Event::Cut as well, so waiting for Key::Delete never
        // worked (Detlef: "shift+del does nothing"). These events are the real interface.
        let (ev_copy, ev_cut, ev_paste, mods) = ctx.input(|i| (
            i.raw.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.raw.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.raw.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
            i.modifiers,
        ));
        if ev_copy && !typing {
            let files = self.sel_paths();
            if files.is_empty() {
                self.status = "nothing selected to copy".into();
            } else if clipboard::set_files(&files) {
                Self::input_log(&format!("copy {} file(s) -> ok", files.len()));
                self.status = format!("copied {} file(s) to the clipboard", files.len());
            } else {
                self.dlg = Some(Dlg::Notice(
                    "Could not write the Windows clipboard - another program is holding it.".into()));
            }
        }
        if ev_cut && !typing {
            if mods.shift && !mods.command {
                // Windows maps SHIFT+DELETE to Cut; Explorer's meaning is delete for good.
                // Asking first keeps a mis-typed chord from destroying originals.
                Self::input_log("shift+delete: asking for confirmation");
                self.dlg = Some(Dlg::ConfirmPermanentDelete);
            } else {
                let files = self.sel_paths();
                if !files.is_empty() && clipboard::set_files(&files) {
                    self.status = format!("{} file(s) cut - paste to move", files.len());
                }
            }
        }
        // CTRL+V: egui never reports it for a file clipboard, so it comes from the watcher
        #[cfg(windows)]
        let paste_edge = {
            // a CTRL+V pressed in another app must not land here later
            if !ctx.input(|i| i.focused) {
                let _ = PASTE_WANTED.swap(false, std::sync::atomic::Ordering::SeqCst);
                false
            } else {
                PASTE_WANTED.swap(false, std::sync::atomic::Ordering::SeqCst)
            }
        };
        #[cfg(not(windows))]
        let paste_edge = false;
        if ev_paste && !typing {
            // text clipboard: egui already read it
        }
        if (paste_edge || (ev_paste && !typing)) && !typing {
            let files = clipboard::get_files();
            Self::input_log(&format!("paste event, clipboard has {} file(s)", files.len()));
            if files.is_empty() {
                self.status = "the clipboard holds no files".into();
            } else {
                self.paste_into_root(&files);
            }
        }
        // older path, kept for layouts where a real key event does arrive
        // ---- 4: PAGE UP / PAGE DOWN walk the folder, the ACDSee legacy keys ----
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::PageDown)) {
            self.step(1);
            self.last_advance = Instant::now();
        }
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::PageUp)) {
            self.step(-1);
            self.last_advance = Instant::now();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F)) {
            self.fit = !self.fit;
        }
        // M mirrors the selected file in place (Shift+M vertically) - shared tested module, thin glue
        if ctx.input(|i| i.modifiers.shift && i.key_pressed(egui::Key::M)) && self.selected.is_some() {
            self.do_flip_sel(true);
        } else if ctx.input(|i| !i.modifiers.shift && i.key_pressed(egui::Key::M)) && self.selected.is_some() {
            self.do_flip_sel(false);
        }
        // a click stops the show, but not the click that started it: the button press was
        // still in the input queue, so the show stopped on its first frame (Detlef)
        if self.slideshow
            && self.last_advance.elapsed() > Duration::from_millis(500)
            && ctx.input(|i| i.pointer.any_click())
        {
            self.slideshow = false;
            self.status = "slide show stopped".into();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
            self.apply_act(Act::Rename, ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.full_screen = !self.full_screen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full_screen));
        }
        if ctx.input(|i| i.modifiers.command) {
            if ctx.input(|i| i.key_pressed(egui::Key::A)) {
                self.sel_set = (0..self.thumbs.len()).collect();
                self.status = format!("{} selected", self.sel_set.len());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::C)) { self.apply_act(Act::Copy, ctx); }
            if ctx.input(|i| i.key_pressed(egui::Key::X)) { self.apply_act(Act::Cut, ctx); }
            if ctx.input(|i| i.key_pressed(egui::Key::V)) { self.apply_act(Act::Paste, ctx); }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.slideshow = !self.slideshow;
            self.last_advance = Instant::now();
        }
        // B: the full screen status bar, remembered (Detlef's wishlist)
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::B)) && self.full_screen {
            self.fs_status = !self.fs_status;
            self.status = if self.fs_status { "status bar on".into() } else { "status bar off".into() };
        }

        if let Some(i) = self.selected {
            if self.preview_for != Some(i) {
                self.start_preview(i);
            }
            self.prefetch_around(i);
        } else {
            self.preview_for = None;
            self.preview_tex = None;
        }
        self.drain_preview(ctx);
        self.drain_prefetch(ctx);

        if self.view_mode {
            if let Some(i) = self.selected {
                let name = self.thumbs.get(i)
                    .and_then(|t| t.path.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if !self.full_screen {
                egui::TopBottomPanel::top("viewbar").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("<- grid  (Esc)").clicked() {
                            self.view_mode = false;
                        }
                        ui.separator();
                        ui.label(egui::RichText::new(name.clone()).strong());
                        ui.label(egui::RichText::new(format!("{} / {}", i + 1, self.thumbs.len())).weak());
                        ui.separator();
                        if ui.selectable_label(self.fit, "fit").clicked() {
                            self.fit = true;
                        }
                        if ui.selectable_label(!self.fit, "1:1").clicked() {
                            self.fit = false;
                        }
                        if let Some(t) = self.thumbs.get(i) {
                            ui.separator();
                            ui.label(egui::RichText::new(format!("{} x {}", t.dims.0, t.dims.1)).weak());
                            if let Some(d) = t.path.file_name().and_then(|n| self.descripts.get(&n.to_string_lossy().to_ascii_lowercase())) {
                                if !d.is_empty() { ui.separator(); ui.label(egui::RichText::new(d).small()); }
                            }
                        }
                    });
                });
                } // end of the "not full screen" view bar
                // the status bar ACDSee had: B toggles it and the choice is remembered
                if self.full_screen && self.fs_status {
                    egui::TopBottomPanel::bottom("fs_status").show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            let t = self.thumbs.get(i);
                            ui.label(format!("{} / {}", i + 1, self.thumbs.len()));
                            ui.separator();
                            ui.label(name.clone());
                            if let Some(t) = t {
                                ui.separator();
                                ui.label(fmt_size(t.bytes));
                                ui.separator();
                                let ext = t.path.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
                                ui.label(format!("{}x{}x24b {}", t.dims.0, t.dims.1, ext));
                                ui.separator();
                                ui.label(fmt_time(t.modified));
                            }
                            if !self.status.is_empty() {
                                ui.separator();
                                ui.label(egui::RichText::new(&self.status).weak());
                            }
                        });
                    });
                }
                let frame = if self.full_screen { egui::Frame::none() } else { egui::Frame::central_panel(&ctx.style()) };
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                    // Mouse wheel steps through images in view/full-screen mode: the
                    // fastest way to cull, and it does not fight a zoomed image because
                    // view mode shows either fit or 1:1, not a pan.
                    {
                        let dy = ui.input(|i| i.raw_scroll_delta.y);
                        let ctrl = ui.input(|i| i.modifiers.command);
                        if dy.abs() > 0.0 {
                            ui.input_mut(|i| {
                                i.raw_scroll_delta = egui::Vec2::ZERO;
                                i.smooth_scroll_delta = egui::Vec2::ZERO;
                            });
                            if ctrl {
                                self.view_zoom = (self.view_zoom * (1.0 + dy * 0.002)).clamp(0.1, 12.0);
                            } else {
                                let dir = if dy < 0.0 { 1 } else { -1 };
                                self.step(dir);
                                self.last_advance = Instant::now();
                            }
                        }
                        // keypad + / - zoom, as in every other viewer
                        if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                            self.view_zoom = (self.view_zoom * 1.25).clamp(0.1, 12.0);
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Minus)) {
                            self.view_zoom = (self.view_zoom / 1.25).clamp(0.1, 12.0);
                        }
                    }
                    if self.full_screen {
                        // full screen: black canvas, image fitted to the screen
                        ui.painter().rect_filled(ui.max_rect(), 0.0, egui::Color32::BLACK);
                        // ACDSee's full screen had its own menu (Detlef's wishlist): delete
                        // both ways, the status bar switch and a way out.
                        let fs_bg = ui.interact(ui.max_rect(), egui::Id::new("fs_menu"),
                            egui::Sense::click_and_drag());
                        let mut fs_act: Option<Act> = None;
                        let mut fs_exit = false;
                        let mut fs_bar = false;
                        fs_bg.context_menu(|ui| {
                            if ui.button("Delete (Recycle Bin)").clicked() {
                                fs_act = Some(Act::Delete); ui.close_menu();
                            }
                            if ui.button("Delete permanently").clicked() {
                                fs_act = None; fs_exit = false; ui.close_menu();
                                self.dlg = Some(Dlg::ConfirmPermanentDelete);
                            }
                            ui.separator();
                            if ui.button(if self.fs_status { "Status bar: on" } else { "Status bar: off" }).clicked() {
                                fs_bar = true; ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Exit full screen").clicked() { fs_exit = true; ui.close_menu(); }
                        });
                        if fs_bar { self.fs_status = !self.fs_status; }
                        if fs_exit { self.full_screen = false; ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false)); }
                        if let Some(a) = fs_act { self.apply_act(a, ctx); }
                    }
                    let full = self.preview_for == Some(i);
                    let (tex, dims) = if full {
                        (self.preview_tex.as_ref(), self.preview_dims)
                    } else {
                        (self.thumbs.get(i).and_then(|t| t.tex.as_ref()), self.thumbs.get(i).map(|t| t.dims).unwrap_or((1, 1)))
                    };
                    match tex {
                        Some(tex) => {
                            if self.fit {
                                let avail = ui.available_size();
                                let mut s = (avail.x / dims.0.max(1) as f32)
                                    .min(avail.y / dims.1.max(1) as f32)
                                    .max(0.01);
                                if !self.enlarge_small { s = s.min(1.0); }
                                let s = s * self.view_zoom;
                                let size = egui::vec2(dims.0 as f32 * s, dims.1 as f32 * s);
                                let rect = egui::Rect::from_center_size(ui.max_rect().center(), size);
                                ui.painter().image(tex.id(), rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::WHITE);
                            } else {
                                egui::ScrollArea::both().show(ui, |ui| {
                                    let size = egui::vec2(dims.0 as f32, dims.1 as f32);
                                    ui.image((tex.id(), size));
                                });
                            }
                        }
                        None => {
                            ui.centered_and_justified(|ui| {
                                let msg = if self.preview_failed { "cannot decode this file" } else { "loading..." };
                                ui.label(egui::RichText::new(msg).weak());
                            });
                        }
                    }
                });
                ctx.request_repaint();
                self.drain_preview(ctx);
                return;
            }
        }

        // menu bar: File / Edit / View / Go / Tools / Plug-ins / Database / Help
        let mut menu_act: Option<Act> = None;
        egui::TopBottomPanel::top("menubar").show(ctx, |ui| {
            menu_act = self.menu_bar(ui);
        });
        if let Some(a) = menu_act {
            self.apply_act(a, ctx);
        }

        if std::env::var("DET_VIEW_INPUT_LOG").is_ok() {
            let keys: Vec<String> = ctx.input(|i| i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    Some(format!("{:?}{}", key, if modifiers.command { "+ctrl" } else { "" }))
                }
                _ => None,
            }).collect());
            let focused = ctx.memory(|m| m.focused()).map(|id| format!("{:?}", id));
            egui::Window::new("input log").anchor(egui::Align2::LEFT_TOP, egui::vec2(8.0, 60.0))
                .collapsible(false).show(ctx, |ui| {
                    ui.label(format!("focus: {}", focused.unwrap_or_else(|| "none".into())));
                    ui.label(format!("typing guard: {}", self.path_editing
                        || self.dlg.is_some() || self.inline_edit.is_some()));
                    ui.label(format!("keys: {}", keys.join(", ")));
                });
        }
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DET_VIEW");
                ui.separator();
                // Click-to-edit: while browsing this is a label, so no text widget can
                // hold the keyboard and swallow DEL, CTRL+C or CTRL+V. Clicking it turns
                // it into a field (Explorer's address bar does the same thing).
                if !self.path_editing {
                    let label = self.root.display().to_string();
                    let resp = ui.add(egui::Label::new(egui::RichText::new(label).monospace())
                        .sense(egui::Sense::click()));
                    if resp.clicked() {
                        self.path_editing = true;
                        self.focus_path = true;
                        self.path_edit = self.root.display().to_string();
                    }
                } else {
                    let resp = ui.add(egui::TextEdit::singleline(&mut self.path_edit)
                        .desired_width(420.0)
                        .hint_text("type a folder and press RETURN"));
                    if self.focus_path {
                        resp.request_focus();
                        if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), resp.id) {
                            let end = self.path_edit.chars().count();
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(end))));
                            st.store(ui.ctx(), resp.id);
                        }
                        self.focus_path = false;
                    }
                    if resp.lost_focus() {
                        self.path_editing = false; // click elsewhere ends editing
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.path_editing = false;
                        self.path_edit = self.root.display().to_string();
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let target = std::path::PathBuf::from(self.path_edit.trim());
                        if target.is_dir() {
                            self.path_editing = false;
                            self.scan(target);
                        } else {
                            self.status = format!("not a folder: {}", self.path_edit.trim());
                        }
                    }
                }
                ui.separator();
                // the toolbar and About disagreed: one counted cache hits, the other
                // files (Detlef's screenshot). Both count files now.
                let sel_n = self.sel_set.len().max(if self.selected.is_some() { 1 } else { 0 });
                ui.label(format!("{} img", self.thumbs.len()));
                if sel_n > 1 { ui.label(egui::RichText::new(format!("{} selected", sel_n)).weak()); }
                if self.loading > 0 {
                    ui.spinner();
                    ui.label(format!("{} decoding", self.loading));
                }
                ui.separator();
                ui.label("size");
                ui.add(egui::Slider::new(&mut self.thumb_px, 64.0..=384.0).show_value(false));
                ui.separator();
                ui.separator();
                if ui.selectable_label(!self.view_list, "thumbs").on_hover_text("thumbnail grid").clicked() {
                    self.view_list = false;
                }
                if ui.selectable_label(self.view_list, "details").on_hover_text("file list").clicked() {
                    self.view_list = true;
                }
                ui.separator();
                for (label, mode) in [("auto", 0u8), ("dark", 1), ("light", 2), ("grey", 3)] {
                    if ui.selectable_label(self.theme_mode == mode, label).clicked() {
                        self.theme_mode = mode;
                    }
                }
            });
            // second toolbar row - action buttons never clip at default window width (ours)
            ui.horizontal(|ui| {
                let show_label = if self.slideshow { "■ stop show" } else { "▶ slideshow" };
                let b_show = ui.selectable_label(self.slideshow, show_label);
                if self.geo_on { self.geo.push(("slideshow".into(), b_show.rect)); }
                if b_show.clicked() {
                    if self.slideshow {
                        self.slideshow = false;
                        self.full_screen = false;
                        self.view_mode = false;
                    } else {
                        self.apply_act(Act::SlideShow, ui.ctx());
                    }
                }
                let b_tf = ui.button("transform").on_hover_text("rotate and mirror (Ctrl+J)");
                if self.geo_on { self.geo.push(("transform".into(), b_tf.rect)); }
                if b_tf.clicked() { self.apply_act(Act::Transform, ui.ctx()); }
                let b_sheet = ui.button("contact sheet").on_hover_text("size, columns, file name and folder are configurable");
                if self.geo_on { self.geo.push(("contact sheet".into(), b_sheet.rect)); }
                if b_sheet.clicked() { self.apply_act(Act::Sheet, ui.ctx()); }
                let b_gal = ui.button("HTML gallery").on_hover_text("build ImageMap.htm plus a thumbs folder");
                if self.geo_on { self.geo.push(("HTML gallery".into(), b_gal.rect)); }
                if b_gal.clicked() { self.apply_act(Act::Gallery, ui.ctx()); }
                if ui.button("lightbox").clicked() {
                    self.lb_order.clear();
                    self.lb_sel.clear();
                    self.lb_open = true;
                }
                if self.bg_task.is_none() && !self.status.is_empty() {
                    ui.separator();
                    // refusals and failures are red: the info line was too easy to miss
                    let lower = self.status.to_ascii_lowercase();
                    let is_error = ["refused", "not a folder", "failed", "cannot", "error",
                                    "nothing selected", "could not", "needs a name"]
                        .iter().any(|k| lower.contains(k));
                    let text = if is_error {
                        egui::RichText::new(self.status.clone()).strong()
                            .color(egui::Color32::from_rgb(235, 105, 85))
                    } else {
                        egui::RichText::new(self.status.clone())
                    };
                    ui.label(text);
                    // jump straight to what was just produced
                    if let Some(out) = self.last_out.clone() {
                        if out.exists() && ui.small_button("open").on_hover_text("show it in Explorer").clicked() {
                            let _ = std::process::Command::new("explorer")
                                .arg(format!("/select,{}", out.display()))
                                .spawn();
                        }
                    }
                }
            });
        });

        // Status bar first, so it spans the whole window: a bottom panel added after the
        // side panels only gets the middle column, and its last field was cut off.
        if !self.view_mode {
            egui::TopBottomPanel::bottom("statusbar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let total_bytes: u64 = self.thumbs.iter().map(|t| t.bytes).sum();
                    ui.label(format!("Total {} file(s) ({})", self.thumbs.len(), fmt_size(total_bytes)));
                    let sel_idx = self.sel_indices();
                    if sel_idx.len() > 1 {
                        ui.separator();
                        let bytes: u64 = sel_idx.iter()
                            .filter_map(|i| self.thumbs.get(*i)).map(|t| t.bytes).sum();
                        ui.label(format!("Selected {} file(s) ({})", sel_idx.len(), fmt_size(bytes)));
                    } else if let Some(t) = self.selected.and_then(|i| self.thumbs.get(i)) {
                        ui.separator();
                        ui.label(format!("{}, {}", fmt_size(t.bytes), fmt_time(t.modified)));
                        ui.separator();
                        let ext = t.path.extension()
                            .map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
                        ui.label(t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        ui.separator();
                        ui.label(format!("{}x{}x24b {}", t.dims.0, t.dims.1, ext));
                    }
                    if !self.status.is_empty() {
                        ui.separator();
                        ui.label(egui::RichText::new(&self.status).weak());
                    }
                });
            });
        }

        if self.show_left {
        egui::SidePanel::left("folders").default_width(220.0).show(ctx, |ui| {
            // drive picker - at a drive root '..' has nowhere to go, so pick another drive here (ours)
            ui.label(egui::RichText::new("DRIVES").small().weak());
            let mut goto_drive: Option<PathBuf> = None;
            for c in b'A'..=b'Z' {
                let p = PathBuf::from(format!("{}:\\", c as char));
                if !p.exists() { continue; }
                ui.horizontal(|ui| {
                    Self::draw_icon(ui, 1);
                    if ui.selectable_label(false, format!("{}:\\", c as char)).clicked() {
                        goto_drive = Some(p);
                    }
                });
            }
            if let Some(p) = goto_drive {
                self.scan(p);
                return;
            }
            ui.label(egui::RichText::new("FOLDERS").small().weak());
            let mut goto: Option<PathBuf> = None;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                // only when it is needed, and at the pane edge (Detlef)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                // clone the list so the inline rename can mutate self while iterating
                for d in self.dirs.clone() {
                    let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    // an inline rename in progress replaces this row with a text field
                    if let Some((edit_path, buf)) = &mut self.dir_edit {
                        if edit_path == &d {
                            let resp = ui.add(egui::TextEdit::singleline(buf).desired_width(150.0));
                            if self.dir_edit_focus {
                                resp.request_focus();
                                self.dir_edit_focus = false;
                            }
                            let done = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                            if done || resp.lost_focus() && done {
                                let target = d.with_file_name(buf.clone());
                                match std::fs::rename(&d, &target) {
                                    Ok(()) => { self.status = format!("renamed folder -> {}", buf); }
                                    Err(e) => { self.status = format!("rename failed: {e}"); }
                                }
                                self.dir_edit = None;
                                let root = self.root.clone();
                                self.scan(root);
                            } else if cancel {
                                self.dir_edit = None;
                            }
                            continue;
                        }
                    }
                    let w = (ui.available_width() - 4.0).max(40.0);
                    let marked = self.mark_dir.as_deref() == Some(d.as_path());
                    let resp = Self::pane_row(ui, 0, &name, w, self.dark_ui, marked);
                    if marked && self.mark_dir_scroll {
                        // bring it into view when the pane is long
                        ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
                        self.mark_dir_scroll = false;
                    }
                    if resp.clicked() {
                        goto = Some(d.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() { goto = Some(d.clone()); ui.close_menu(); }
                        if ui.button("Rename").clicked() {
                            self.dir_edit = Some((d.clone(), name.clone()));
                            self.dir_edit_focus = true;
                            ui.close_menu();
                        }
                    });
                }
            });
            if let Some(p) = goto {
                self.scan(p);
            }
        });
        }

        if let Some(i) = self.selected {
            if self.show_right {
            egui::SidePanel::right("preview").default_width(460.0).show(ctx, |ui| {
                // gather everything from the thumb first so no borrow of self outlives the controls below
                let (name, dims_t, desc_opt, tex_thumb) = match self.thumbs.get(i) {
                    Some(t) => {
                        let name = t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let desc = t.path.file_name()
                            .and_then(|n| self.descripts.get(&n.to_string_lossy().to_ascii_lowercase()))
                            .cloned();
                        (name, t.dims, desc, t.tex.clone())
                    }
                    None => (String::new(), (0, 0), None, None),
                };
                ui.label(name);
                ui.label(egui::RichText::new(format!("{} x {}", dims_t.0, dims_t.1)).weak());
                if let Some(d) = &desc_opt {
                    if !d.is_empty() { ui.label(egui::RichText::new(d).small()); }
                }
                // levels controls - ranges are the original plugin's own, formulas documented in levels.rs
                let mut lv_change = false;
                ui.horizontal(|ui| {
                    ui.label("black"); if ui.add(egui::Slider::new(&mut self.lv.black, 0..=255).show_value(true)).changed() { lv_change = true; }
                    ui.label("white"); if ui.add(egui::Slider::new(&mut self.lv.white, 0..=255).show_value(true)).changed() { lv_change = true; }
                });
                ui.horizontal(|ui| {
                    ui.label("gamma"); if ui.add(egui::Slider::new(&mut self.lv.gamma, 0.1..=2.0)).changed() { lv_change = true; }
                    ui.label("brightness"); if ui.add(egui::Slider::new(&mut self.lv.brightness, -100..=100).show_value(true)).changed() { lv_change = true; }
                    ui.label("contrast"); if ui.add(egui::Slider::new(&mut self.lv.contrast, -100..=100).show_value(true)).changed() { lv_change = true; }
                });
                // slider changes mark a pending refresh; the work happens in update()
                // so a throttled change is never dropped (egui's .changed() is per-frame)
                if lv_change {
                    self.lv_pending = true;
                    ctx.request_repaint();
                }
                ui.horizontal(|ui| {
                    if ui.button("apply levels -> <name>.levels.png").clicked() {
                        self.do_levels_apply();
                    }
                    // one click back to neutral instead of dragging five sliders
                    if ui.button("reset all").on_hover_text("black 0, white 255, gamma 1.0, brightness 0, contrast 0").clicked() {
                        self.lv = levels::Params::default();
                        self.lv_preview_tex = None;
                        self.lv_pending = false;
                        self.status = "adjustments reset".into();
                    }
                });
                ui.separator();
                // full resolution when it has arrived, thumbnail until then
                let full = self.preview_for == Some(i);
                let lv_active = self.lv != levels::Params::default()
                    && self.lv_preview_tex.is_some()
                    && self.lv_for == Some(i);
                let (tex, dims) = if lv_active {
                    (self.lv_preview_tex.as_ref(), self.lv_preview_dims)
                } else if full {
                    (self.preview_tex.as_ref(), self.preview_dims)
                } else {
                    (tex_thumb.as_ref(), dims_t)
                };
                    if self.preview_failed && full && !lv_active {
                        ui.label(egui::RichText::new("cannot decode this file").color(egui::Color32::from_rgb(200, 90, 90)));
                        return;
                    }
                    if lv_active {
                        ui.label(egui::RichText::new("live preview - unsaved").small().weak());
                    }
                    match tex {
                        Some(tex) => {
                            // wheel over the preview zooms instead of scrolling; the scroll
                            // area only appears once the image is larger than the pane
                            let area = ui.available_rect_before_wrap();
                            if ui.rect_contains_pointer(area) {
                                let dy = ui.input(|i| i.raw_scroll_delta.y);
                                if dy != 0.0 {
                                    self.pv_zoom = (self.pv_zoom * (1.0 + dy * 0.0025)).clamp(0.1, 12.0);
                                    // consume it so the scroll area below does not also scroll
                                    ui.input_mut(|i| {
                                        i.raw_scroll_delta = egui::Vec2::ZERO;
                                        i.smooth_scroll_delta = egui::Vec2::ZERO;
                                    });
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(format!("zoom {:.0}%", self.pv_zoom * 100.0)).small().weak());
                                if ui.small_button("fit").clicked() { self.pv_zoom = 1.0; }
                                if ui.small_button("-").clicked() { self.pv_zoom = (self.pv_zoom / 1.25).clamp(0.1, 12.0); }
                                if ui.small_button("+").clicked() { self.pv_zoom = (self.pv_zoom * 1.25).clamp(0.1, 12.0); }
                            });
                            let avail = ui.available_size();
                            let fit = (avail.x / dims.0.max(1) as f32)
                                .min(avail.y / dims.1.max(1) as f32)
                                .min(1.0);
                            self.last_fit = fit.max(0.0001);
                            let size = egui::vec2(
                                (dims.0 as f32 * fit * self.pv_zoom).max(1.0),
                                (dims.1 as f32 * fit * self.pv_zoom).max(1.0),
                            );
                            if size.x > avail.x || size.y > avail.y {
                                // bigger than the pane: pan with scroll bars
                                egui::ScrollArea::both().auto_shrink([false, false])
                                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                                    .show(ui, |ui| {
                                        let r = ui.image((tex.id(), size));
                                        // zoomed in: drag moves the picture, like every viewer
                                        if r.dragged() { ui.scroll_with_delta(-r.drag_delta()); }
                                        let d = std::mem::take(&mut self.pending_scroll);
                                        if d != egui::Vec2::ZERO { ui.scroll_with_delta(d); }
                                    });
                            } else {
                                ui.image((tex.id(), size));
                            }
                            if full && self.preview_tex.is_none() {
                                ui.label(egui::RichText::new("loading full resolution...").weak());
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new("loading...").weak());
                        }
                    }
            });
            }
        }

        self.show_dialogs(ctx);
        self.show_about_window(ctx);
        self.show_keys_window(ctx);
        self.show_gallery_dialog(ctx);
        self.show_cache_window(ctx);
        self.show_progress_dialog(ctx);

        let mut ctx_act: Option<Act> = None;
        // actions from the empty-space menu: they are resolved after the grid, where the
        // rectangle of every tile is known, so the variable has to live out here
        let mut empty_act: Option<Act> = None;
        let mut inline_commit: Option<usize> = None;
        let mut inline_cancel = false;
        let mut open_fs: Option<usize> = None;
        // No right margin: the scroll bar then sits at the window edge like a normal
        // Windows app, instead of floating inside the panel (Detlef, wishlist).
        egui::CentralPanel::default()
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 6.0, right: 0.0, top: 6.0, bottom: 0.0 }))
            .show(ctx, |ui| {
            if self.view_list {
                self.render_list(ui);
                return;
            }
            let has_folders = !self.dirs.is_empty() || self.root.parent().is_some();
            if self.thumbs.is_empty() && !has_folders {
                ui.centered_and_justified(|ui| {
                    ui.label(egui::RichText::new(format!(
                        "no images in {}\n\nUse the folder list on the left, or '.. up'.",
                        self.root.display()
                    )).weak());
                });
                return;
            }
            // Ctrl+wheel over the grid resizes the thumbnails; a plain wheel scrolls.
            if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.modifiers.command) {
                let dy = ui.input(|i| i.raw_scroll_delta.y);
                if dy != 0.0 {
                    let before = self.thumb_px;
                    self.thumb_px = (self.thumb_px * (1.0 + dy * 0.002)).clamp(48.0, 384.0);
                    if (self.thumb_px - before).abs() > 0.5 { self.scroll_to_sel = true; }
                    ui.input_mut(|i| {
                        i.raw_scroll_delta = egui::Vec2::ZERO;
                        i.smooth_scroll_delta = egui::Vec2::ZERO;
                    });
                }
            }
            if self.drives_view {
                ui.add_space(6.0);
                ui.heading("This PC");
                ui.label(egui::RichText::new("pick a drive - BACKSPACE or ESC returns to the folder").weak());
                ui.add_space(10.0);
                let mut pick: Option<char> = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for d in Self::drives() {
                            let label = format!("{}:\\", d);
                            if ui.add_sized([170.0, 54.0],
                                egui::Button::new(egui::RichText::new(label).size(18.0))).clicked() {
                                pick = Some(d);
                            }
                        }
                    });
                });
                if let Some(d) = pick {
                    self.drives_view = false;
                    self.scan(std::path::PathBuf::from(format!("{}:\\", d)));
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.drives_view = false; }
                return;
            }
            let cell = self.thumb_px;
            let mut drag_out: Option<Vec<PathBuf>> = None;
            let cp = Self::caption_px(cell);
            let tile_h = if self.show_labels { cell + cp * 3.4 + 10.0 } else { cell };
            self.tile_rects.clear();
            let pane_rect = ui.available_rect_before_wrap();
            self.pane_rect = Some(pane_rect);
            let bg_resp = ui.interact(pane_rect, egui::Id::new("pane_bg"), egui::Sense::click_and_drag());
            if self.geo_on {
                self.geo.push(("pane".into(), pane_rect));
                // two empty spots in the pane, for tests that need to start a selection box
                // away from any tile
                self.geo.push(("pane_far".into(), egui::Rect::from_center_size(
                    egui::pos2(pane_rect.right() - 30.0, pane_rect.bottom() - 20.0), egui::vec2(6.0, 6.0))));
                self.geo.push(("pane_mid".into(), egui::Rect::from_center_size(
                    egui::pos2(pane_rect.right() - 30.0, pane_rect.top() + 400.0), egui::vec2(6.0, 6.0))));
            }
            // Marquee and empty-click are driven from the pointer directly: relying on the
            // scroll area to pass clicks through never worked (Detlef: "nothing happens").
            // a modal dialog owns the mouse: no marquee, no click-to-select behind it
            let modal = self.dlg.is_some() || self.lb_open;
            let (pressed, down, released, pos) = ui.input(|i| (
                !modal && i.pointer.primary_pressed(),
                !modal && i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos()));
            if pressed {
                // the vertical scrollbar lives in the last ~18 px: dragging it must never
                // start a selection box (Detlef)
                let on_scrollbar = pos.map(|p| p.x > pane_rect.max.x - 18.0).unwrap_or(false);
                self.press_pos = if on_scrollbar { None } else { pos };
                self.press_dragged = false;
                // did the press land on a picture? (rectangles from the last frame - this
                // frame has not drawn any yet)
                self.press_tile = if on_scrollbar { None } else {
                    pos.and_then(|p| self.prev_tile_rects.iter()
                        .find(|(_, r)| r.contains(p)).map(|(i, _)| *i))
                };
                if self.verbose {
                    elog!("[drag] press at {:?} tile={:?} known rects={}",
                        pos, self.press_tile, self.prev_tile_rects.len());
                }
                // a click in the folder view ends address-bar editing (Explorer does this)
                self.path_editing = false;
                self.path_focus = false;
            }
            if down {
                if let (Some(start), Some(cur)) = (self.press_pos, pos) {
                    if !self.press_dragged && (cur - start).length() > 6.0 {
                        self.press_dragged = true;
                        if self.verbose { elog!("[drag] threshold passed, tile={:?}", self.press_tile); }
                        match self.press_tile {
                            // dragging a picture hands the file(s) to the shell: Explorer,
                            // the desktop, Photoshop (Detlef: "D'n'D is the way to go")
                            Some(i) => {
                                if !self.sel_set.contains(&i) {
                                    self.sel_set.clear();
                                    self.sel_set.insert(i);
                                }
                                self.selected = Some(i);
                                drag_out = Some(self.sel_paths());
                            }
                            // empty space keeps the selection box
                            None => self.band_start = Some(start),
                        }
                    }
                }
            }
            if released {
                self.press_pos = None;
                self.press_dragged = false;
                self.press_tile = None;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false]) // fill the panel, so the bar is at the edge
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                // egui scrolls a scroll area when it is dragged, which moved the whole
                // view while a selection box was being pulled (Detlef)
                .drag_to_scroll(false)
                .show(ui, |ui| {
                let avail = ui.available_width();
                let cols = ((avail / (cell + 12.0)).floor() as usize).max(1);
                self.grid_cols = cols;
                egui::Grid::new("grid").spacing([8.0, 8.0]).show(ui, |ui| {
                    // subfolders first, as tiles, so the grid shows the whole folder
                    let mut slot = 0usize;
                    let mut goto_dir: Option<PathBuf> = None;
                    if let Some(parent) = self.root.parent().map(|p| p.to_path_buf()) {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell, tile_h), egui::Sense::click());
                        let bg = if self.dark_ui { egui::Color32::from_gray(30) } else { egui::Color32::from_gray(224) };
                        ui.painter().rect_filled(rect, 3.0, bg);
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "..",
                            egui::FontId::proportional((cell * 0.3).clamp(14.0, 40.0)),
                            if self.dark_ui { egui::Color32::from_gray(200) } else { egui::Color32::from_gray(70) });
                        if resp.clicked() || resp.double_clicked() { goto_dir = Some(parent); }
                        slot += 1;
                    }
                    for d in self.dirs.clone() {
                        if slot % cols == 0 && slot > 0 { ui.end_row(); }
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell, tile_h), egui::Sense::click());
                        let bg = if self.dark_ui { egui::Color32::from_gray(30) } else { egui::Color32::from_gray(224) };
                        ui.painter().rect_filled(rect, 3.0, bg);
                        let icon = egui::Rect::from_center_size(rect.center() - egui::vec2(0.0, 10.0), egui::vec2(cell * 0.34, cell * 0.26));
                        ui.painter().rect_filled(icon, 3.0, egui::Color32::from_rgb(214, 178, 92));
                        let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let mut label = name.clone();
                        let max_chars = ((cell / 6.2) as usize).max(8);
                        if label.chars().count() > max_chars { label = label.chars().take(max_chars.saturating_sub(2)).collect::<String>() + ".."; }
                        // clip: a long folder name used to spill outside its tile
                        let clip = ui.painter().with_clip_rect(rect);
                        // one line up: descenders of g/j/p were cut by the tile edge (Detlef)
                        clip.text(egui::pos2(rect.center().x, rect.bottom() - Self::caption_px(cell) * 0.7 - 4.0), egui::Align2::CENTER_CENTER,
                            label, egui::FontId::proportional(Self::caption_px(cell)),
                            if self.dark_ui { egui::Color32::from_gray(225) } else { egui::Color32::from_gray(35) });
                        if resp.clicked() { goto_dir = Some(d.clone()); }
                        if resp.double_clicked() { self.scan(d.clone()); }
                        slot += 1;
                    }
                    if let Some(d) = goto_dir.take() { self.scan(d); }
                    let dir_slots = self.dirs.len() + if self.root.parent().is_some() { 1 } else { 0 };
                    for (i, t) in self.thumbs.iter().enumerate() {
                        let slot_i = i + dir_slots;
                        if slot_i % cols == 0 && slot_i > 0 {
                            ui.end_row();
                        }
                        // uniform cells keep the rows aligned regardless of aspect ratio
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell, tile_h), egui::Sense::click());
                        self.tile_rects.push((i, rect));
                        if self.geo_on && i < 3 { self.geo.push((format!("tile{}", i), rect)); }
                        if let Some(pr) = self.pane_rect {
                            if pr.intersects(rect) {
                                let (lo, hi) = self.visible_range.unwrap_or((i, i));
                                self.visible_range = Some((lo.min(i), hi.max(i)));
                            }
                        }
                        // tiles follow the theme: black blocks look heavy in the light
                        // theme, so light theme gets light grey tiles (see README wishlist)
                        let dark_tiles = self.dark_ui;
                        let bg = if is_sel_now(i, &self.sel_set, self.selected) {
                            if dark_tiles { egui::Color32::from_rgb(38, 52, 74) }
                            else { egui::Color32::from_rgb(205, 220, 240) }
                        } else if dark_tiles {
                            egui::Color32::from_gray(36)
                        } else {
                            egui::Color32::from_gray(228)
                        };
                        ui.painter().rect_filled(rect, 3.0, bg);
                        match &t.tex {
                            Some(tex) => {
                                // labels need their own strip, otherwise text lands on the image
                                let cp = Self::caption_px(cell);
                                let label_h = if self.show_labels { cp * 3.2 + 8.0 } else { 0.0 };
                                let area = egui::Rect::from_min_size(
                                    rect.min, egui::vec2(rect.width(), (rect.height() - label_h).max(1.0)));
                                let s = (area.width() / t.dims.0.max(1) as f32)
                                    .min(area.height() / t.dims.1.max(1) as f32);
                                let sz = egui::vec2(
                                    (t.dims.0 as f32 * s).max(1.0),
                                    (t.dims.1 as f32 * s).max(1.0),
                                );
                                let img_rect = egui::Rect::from_center_size(area.center(), sz);
                                ui.painter().image(
                                    tex.id(),
                                    img_rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::WHITE,
                                );
                            }
                            None => {
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if t.failed { "ERR" } else { "..." },
                                    egui::FontId::proportional(12.0),
                                    egui::Color32::GRAY,
                                );
                            }
                        }
                        if self.show_labels && t.tex.is_some() {
                            // Three lines under the image: size, dimensions, filename.
                            // Colours contrast with the TILE, not the window theme - dark
                            // text on a dark tile was unreadable (Detlef, wishlist).
                            let clipped = ui.painter().with_clip_rect(rect);
                            let (c_size, c_dims, c_name) = if dark_tiles {
                                (egui::Color32::from_gray(225), egui::Color32::from_gray(170), egui::Color32::from_gray(198))
                            } else {
                                (egui::Color32::from_gray(35), egui::Color32::from_gray(95), egui::Color32::from_gray(65))
                            };
                            let kb = if t.bytes >= 1024 { t.bytes / 1024 } else { 1 };
                            let cp = Self::caption_px(cell);
                            let step = (cp * 1.25).max(11.0);
                            let base = rect.bottom() - cp * 0.75;
                            clipped.text(
                                egui::pos2(rect.center().x, base - step * 2.0),
                                egui::Align2::CENTER_CENTER,
                                format!("{} KB", kb),
                                egui::FontId::proportional(Self::caption_px(cell)),
                                c_size,
                            );
                            clipped.text(
                                egui::pos2(rect.center().x, base - step),
                                egui::Align2::CENTER_CENTER,
                                format!("{}x{}", t.dims.0, t.dims.1),
                                egui::FontId::proportional((Self::caption_px(cell) - 1.0).max(8.5)),
                                c_dims,
                            );
                            let mut nm = t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let max_chars = ((rect.width() / 6.2) as usize).max(8);
                            if nm.chars().count() > max_chars {
                                nm = nm.chars().take(max_chars.saturating_sub(2)).collect::<String>() + "..";
                            }
                            clipped.text(
                                egui::pos2(rect.center().x, base),
                                egui::Align2::CENTER_CENTER,
                                nm,
                                egui::FontId::proportional((Self::caption_px(cell) - 1.5).max(8.0)),
                                c_name,
                            );
                        }
                        if let Some((ei, _)) = self.inline_edit {
                            if ei == i {
                                let cp = Self::caption_px(cell);
                                let band = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + 3.0, rect.bottom() - cp * 1.6),
                                    egui::vec2(rect.width() - 6.0, cp * 1.4));
                                let mut buf = self.inline_edit.as_ref().map(|(_, b)| b.clone()).unwrap_or_default();
                                let buf_len = buf.chars().count();
                                // an Area floats above the grid instead of allocating space,
                                // so the tiles must not shift while the box is open (Detlef)
                                let te = egui::Area::new(egui::Id::new("inline_rename"))
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(band.min)
                                    .show(ui.ctx(), |ui| {
                                        ui.set_width(band.width());
                                        ui.add(egui::TextEdit::singleline(&mut buf)
                                            .font(egui::FontId::proportional(cp))
                                            .desired_width(band.width()))
                                    }).inner;
                                if let Some((_, b)) = self.inline_edit.as_mut() { *b = buf; }
                                if self.inline_focus {
                                    te.request_focus();
                                    if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), te.id) {
                                        let end = self.inline_sel_len.min(buf_len);
                                        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                            egui::text::CCursor::new(0),
                                            egui::text::CCursor::new(end))));
                                        st.store(ui.ctx(), te.id);
                                    }
                                    self.inline_focus = false;
                                }
                                if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    inline_commit = Some(i);
                                }
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) { inline_cancel = true; }
                            }
                        }
                        let is_sel = self.sel_set.contains(&i)
                            || (self.sel_set.is_empty() && self.selected == Some(i));
                        if is_sel && self.scroll_to_sel {
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                            self.scroll_to_sel = false;
                        }
                        if is_sel {
                            ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(90, 150, 240)));
                        }
                        if resp.clicked() {
                            let mods = ctx.input(|ii| ii.modifiers);
                            if mods.shift {
                                // extend from the anchor to here
                                let a = self.selected.unwrap_or(i);
                                let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
                                self.sel_set.clear();
                                for k in lo..=hi { self.sel_set.insert(k); }
                            } else if mods.command {
                                if self.sel_set.contains(&i) { self.sel_set.remove(&i); } else { self.sel_set.insert(i); }
                            } else {
                                self.sel_set.clear();
                                self.sel_set.insert(i);
                            }
                            self.selected = Some(i);
                        }
                        if resp.secondary_clicked() {
                            if !self.sel_set.contains(&i) {
                                self.sel_set.clear();
                                self.sel_set.insert(i);
                            }
                            self.selected = Some(i);
                        }
                        if resp.double_clicked() {
                            // opening one image is not a selection: full screen must still
                            // walk the whole folder (Detlef)
                            self.sel_set.clear();
                            self.selected = Some(i);
                            self.view_mode = true;
                            self.full_screen = true;
                        }
                        // right-click selects the tile it is over; without this the menu
                        // acted on the previous selection ("Properties did nothing")
                        if resp.secondary_clicked() && !is_sel_now(i, &self.sel_set, self.selected) {
                            self.selected = Some(i);
                            self.sel_set.clear();
                            self.sel_set.insert(i);
                        }
                        // right-click menu, mirroring the original's file context menu
                        resp.context_menu(|ui| {
                            let b_open = ui.button("Open");
                            if self.geo_on { self.geo.push(("menu_open".into(), b_open.rect)); }
                            if b_open.clicked() {
                                open_fs = Some(i);
                                ui.close_menu();
                            }
                            let b_show = ui.button("Slide Show");
                            if self.geo_on { self.geo.push(("menu_slideshow".into(), b_show.rect)); }
                            if b_show.clicked() { ctx_act = Some(Act::SlideShow); ui.close_menu(); }
                            if ui.button("Slide Show Recursive").clicked() { ctx_act = Some(Act::SlideShowRecursive); ui.close_menu(); }
                            if ui.button("Slide Show Random").clicked() { ctx_act = Some(Act::SlideShowRandom); ui.close_menu(); }
                            ui.separator();
                            let b_edit = ui.button("Edit...");
                            if self.geo_on { self.geo.push(("menu_edit".into(), b_edit.rect)); }
                            if b_edit.clicked() { ctx_act = Some(Act::Edit); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Cut").clicked() { ctx_act = Some(Act::Cut); ui.close_menu(); }
                            if ui.button("Copy").clicked() { ctx_act = Some(Act::Copy); ui.close_menu(); }
                            if ui.button("Paste").clicked() { ctx_act = Some(Act::Paste); ui.close_menu(); }
                            ui.separator();
                            if ui.button("Copy To...").clicked() { ctx_act = Some(Act::CopyTo); ui.close_menu(); }
                            if ui.button("Move To...").clicked() { ctx_act = Some(Act::MoveTo); ui.close_menu(); }
                            ui.separator();
                            let b_del = ui.button("Delete");
                            if self.geo_on { self.geo.push(("menu_delete".into(), b_del.rect)); }
                            if b_del.clicked() { ctx_act = Some(Act::Delete); ui.close_menu(); }
                            if ui.button("Rename").clicked() { ctx_act = Some(Act::Rename); ui.close_menu(); }
                            // descript.ion is legacy; Description stays for folders that already have one
                            let b_tf = ui.button("Transform...");
                            if self.geo_on { self.geo.push(("menu_transform".into(), b_tf.rect)); }
                            if b_tf.clicked() { ctx_act = Some(Act::Transform); ui.close_menu(); }
                            let b_lb = ui.button("Lightbox...");
                            if self.geo_on { self.geo.push(("menu_lightbox".into(), b_lb.rect)); }
                            if b_lb.clicked() { ctx_act = Some(Act::Lightbox); ui.close_menu(); }
                            if ui.button("Convert to...").clicked() { ctx_act = Some(Act::Convert); ui.close_menu(); }
                            ui.separator();
                            let b_props = ui.button("Properties...");
                            if self.geo_on { self.geo.push(("menu_props".into(), b_props.rect)); }
                            if b_props.clicked() { ctx_act = Some(Act::Props); ui.close_menu(); }
                        });
                        resp.on_hover_text(t.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                    }
                });
                // the pane background handles clicks and drags that did not land on a tile
                let rest = ui.available_size_before_wrap();
                let _ = rest;
                if bg_resp.clicked() && self.empty_click_clears {
                    // Explorer: clicking empty space leaves nothing selected
                    self.sel_set.clear();
                    self.selected = None;
                }
                if bg_resp.drag_started() {
                    self.band_start = ui.input(|i| i.pointer.interact_pos());
                }
                bg_resp.context_menu(|ui| {
                    for (name, label, act) in [
                        ("menu_paste", "Paste", Act::Paste),
                        ("menu_newfolder", "New Folder", Act::NewFolder),
                        ("menu_selectall", "Select all files", Act::SelectAll),
                        ("menu_refresh", "Refresh", Act::Refresh),
                    ] {
                        let b = ui.button(label);
                        if self.geo_on { self.geo.push((name.to_string(), b.rect)); }
                        if b.clicked() { empty_act = Some(act); ui.close_menu(); }
                    }
                });
                // resolved here, where every tile rectangle is known
                if self.press_dragged {
                    if let Some(start) = self.band_start {
                        if let Some(cur) = ui.input(|i| i.pointer.interact_pos()) {
                            let band = egui::Rect::from_two_pos(start, cur);
                            if !ui.input(|i| i.pointer.primary_down()) {
                                let subtract = ui.input(|i| i.modifiers.command);
                                if !subtract { self.sel_set.clear(); }
                                let mut first = None;
                                for (i, r) in &self.tile_rects {
                                    if r.intersects(band) {
                                        if subtract { self.sel_set.remove(i); } else { self.sel_set.insert(*i); }
                                        if first.is_none() { first = Some(*i); }
                                    }
                                }
                                if !subtract { self.selected = first; }
                                self.band_start = None;
                                self.press_dragged = false;
                            }
                        }
                    }
                }
                // the view only follows the pointer once it reaches the top or bottom
                // edge of the pane - not on every vertical move (Detlef)
                if self.band_start.is_some() && ui.input(|i| i.pointer.primary_down()) {
                    if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                        let edge = 36.0;
                        let speed = 16.0;
                        let d = if p.y < pane_rect.top() + edge {
                            -speed * ((pane_rect.top() + edge - p.y) / edge).clamp(0.2, 1.0)
                        } else if p.y > pane_rect.bottom() - edge {
                            speed * ((p.y - (pane_rect.bottom() - edge)) / edge).clamp(0.2, 1.0)
                        } else { 0.0 };
                        if d != 0.0 { ui.scroll_with_delta(egui::vec2(0.0, d)); }
                    }
                }
                if let Some(start) = self.band_start {
                    if let Some(cur) = ui.input(|i| i.pointer.interact_pos()) {
                        let band = egui::Rect::from_two_pos(start, cur);
                        ui.painter().rect_filled(band, 0.0, egui::Color32::from_rgba_unmultiplied(90, 150, 255, 70));
                        ui.painter().rect_stroke(band, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(120, 180, 255)));
                        if !ui.input(|i| i.pointer.primary_down()) {
                            let subtract = ui.input(|i| i.modifiers.command);
                            if !subtract { self.sel_set.clear(); }
                            let mut first = None;
                            for (i, r) in &self.tile_rects {
                                if r.intersects(band) {
                                    if subtract { self.sel_set.remove(i); } else { self.sel_set.insert(*i); }
                                    if first.is_none() { first = Some(*i); }
                                }
                            }
                            if !subtract { self.selected = first; }
                            self.band_start = None;
                        }
                    }
                }
                // the tiles this frame drew are what the next press tests against
                self.prev_tile_rects = self.tile_rects.clone();
                // a drag that started on a picture belongs to the shell now
                if let Some(paths) = drag_out.take() {
                    if self.verbose { elog!("[drag] starting an OLE drag with {} file(s)", paths.len()); }
                    dragout::drag_files(paths);
                }
            });
        });
        if let Some((ei, _)) = self.inline_edit {
            if self.selected != Some(ei) { self.inline_edit = None; } // clicked elsewhere
        }
        if inline_cancel { self.inline_edit = None; }
        if let Some(i) = inline_commit {
            if let Some((_, new_stem)) = self.inline_edit.clone() {
                if let Some(t) = self.thumbs.get(i) {
                    let src = t.path.clone();
                    let ext = src.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
                    let typed = new_stem.trim().to_string();
                    let name = if typed.contains('.') || ext.is_empty() {
                        typed
                    } else {
                        format!("{}.{}", typed, ext)
                    };
                    let dst = src.with_file_name(&name);
                    if new_stem.trim().is_empty() {
                        self.dlg = Some(Dlg::Notice("Rename cancelled: the name was empty.".into()));
                    } else if dst != src && dst.exists() {
                        self.dlg = Some(Dlg::Notice(format!(
                            "Not renamed: \"{}\" already exists in this folder.", name)));
                    } else {
                        match std::fs::rename(&src, &dst) {
                            Ok(()) => {
                                self.status = format!("renamed -> {}", name);
                                let root = self.root.clone();
                                self.scan(root);
                            }
                            Err(e) => self.status = format!("rename failed: {e}"),
                        }
                    }
                }
            }
            self.inline_edit = None;
        }
        if let Some(i) = open_fs {
            // "Open" from the context menu means full screen, not the windowed viewer
            self.selected = Some(i);
            self.view_mode = true;
            self.full_screen = true;
        }
        if let Some(a) = ctx_act {
            self.apply_act(a, ctx);
        }
        // the background menu's actions were collected but never run (Detlef: choosing
        // anything from the empty-space menu did nothing)
        if let Some(a) = empty_act {
            self.apply_act(a, ctx);
        }
        // the geometry dump: name, x, y, width, height in egui points, plus the scale.
        // A test turns its name into screen pixels with the window's client origin.
        if self.geo_on {
            self.geo_frame = self.geo_frame.wrapping_add(1);
            let mut out = format!("scale {:.4}\n", self.geo_scale);
            for (name, r) in &self.geo {
                out.push_str(&format!("{} {:.1} {:.1} {:.1} {:.1}\n",
                    name, r.left(), r.top(), r.width(), r.height()));
            }
            // write whenever the layout changed, so the file always matches what was
            // painted last (an idle window does not repaint)
            if out != self.geo_last {
                self.geo_last = out.clone();
                let _ = std::fs::write(std::env::temp_dir().join("det_view_geo.txt"), out);
            }
        }
    }
}

/// Window icon from our own logo (assets/det_view_logo.png - ours, drawn for DET_VIEW).
fn app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/det_view_logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = (img.width(), img.height());
    Some(egui::IconData { rgba: img.into_raw(), width: w, height: h })
}

/// A message box for people who started the app by double-clicking: a console
/// message would be invisible when the process exits immediately.
#[cfg(windows)]
fn show_error_dialog(title: &str, body: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let t = wide(title);
    let b = wide(body);
    unsafe {
        MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error_dialog(title: &str, body: &str) {
    elog!("{title}: {body}");
}

fn run_with(renderer: eframe::Renderer, vb: egui::ViewportBuilder) -> eframe::Result<()> {
    let mut opts = eframe::NativeOptions { viewport: vb, ..Default::default() };
    opts.renderer = renderer;
    if matches!(renderer, eframe::Renderer::Wgpu) {
        // egui-wgpu defaults to PRIMARY | GL. On a machine with no GPU that makes it pick
        // some virtual OpenGL adapter (VMware/VirtualBox SVGA), which produces a black
        // window instead of failing. Restrict it to real graphics APIs so the WARP retry
        // in vendor/egui-wgpu takes over and Microsoft's software rasteriser is used.
        let mut cfg = eframe::egui_wgpu::WgpuConfiguration::default();
        cfg.supported_backends = eframe::wgpu::Backends::DX12
            | eframe::wgpu::Backends::VULKAN
            | eframe::wgpu::Backends::METAL;
        opts.wgpu_options = cfg;
    }
    eframe::run_native(&format!("DET_VIEW {} - {}", env!("CARGO_PKG_VERSION"), std::env::args().nth(1).unwrap_or_default()), opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// A Mesa-style software OpenGL placed next to the exe should win over DirectX:
/// machines without a GPU (Windows Sandbox, plain VMs, RDP) have no adapter at all.
fn software_gl_beside_exe() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("opengl32.dll")))
        .map(|p| p.is_file())
        .unwrap_or(false)
}

/// "1,3 MB" - the way Explorer writes sizes.
fn fmt_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    // a decimal comma, as ACDSee and Explorer write it here (Detlef's screenshots)
    let de = |v: f64, unit: &str| format!("{:.1} {}", v, unit).replace('.', ",");
    if b >= KB * KB * KB { de(b / (KB * KB * KB), "GB") }
    else if b >= KB * KB { de(b / (KB * KB), "MB") }
    else if b >= KB { de(b / KB, "KB") }
    else { format!("{} bytes", bytes) }
}

/// yyyy-mm-dd hh:mm from a unix timestamp, without pulling in a date crate.
fn camera_label(e: &legacy::exif::Summary) -> String {
    if e.model.is_empty() { return e.make.clone(); }
    if !e.make.is_empty() && !e.model.to_ascii_uppercase().starts_with(&e.make.to_ascii_uppercase()) {
        format!("{} {}", e.make, e.model)
    } else {
        e.model.clone()
    }
}

fn fmt_aperture(e: &legacy::exif::Summary) -> String {
    if e.f_number > 0.0 { format!("f/{:.1}", e.f_number) } else { String::new() }
}

fn fmt_shutter(e: &legacy::exif::Summary) -> String {
    if e.exposure <= 0.0 { return String::new(); }
    if e.exposure >= 1.0 {
        format!("{:.1}s", e.exposure)
    } else if e.exposure >= 0.0005 {
        format!("1/{}", (1.0_f64 / e.exposure).round() as u32)
    } else {
        // 1/8000 and faster read better as milliseconds
        format!("{:.1} ms", e.exposure * 1000.0)
    }
}

fn fmt_focal(e: &legacy::exif::Summary) -> String {
    if e.focal > 0.0 { format!("{:.0} mm", e.focal) } else { String::new() }
}

fn fmt_time(secs: u64) -> String {
    // dd.mm.yyyy hh:mm - the format Detlef reads in ACDSee and in Explorer (de-DE)
    if secs == 0 { return String::new(); }
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hh, mm) = (rem / 3600, (rem % 3600) / 60);
    // civil-from-days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:02}.{:02}.{:04} {:02}:{:02}", d, m, y, hh, mm)
}

fn install_crash_log() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // write to both profile folders: settings live in APPDATA, the thumbnail cache
        // in LOCALAPPDATA, and people look in whichever they remember (Detlef checked
        // the wrong one, so the log existed but was never found)
        for var in ["APPDATA", "LOCALAPPDATA"] {
            let Some(base) = std::env::var_os(var).map(std::path::PathBuf::from) else { continue };
            let dir = base.join("det_view");
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join("crash.log");
            let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { continue };
            use std::io::Write;
            let _ = writeln!(f, "--- {} ---", chrono_like_now());
            let _ = writeln!(f, "{}", info);
            if let Some(loc) = info.location() {
                let _ = writeln!(f, "  at {}:{}", loc.file(), loc.line());
            }
            let _ = writeln!(f, "{}", std::backtrace::Backtrace::force_capture());
        }
        previous(info);
    }));
}

fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    fmt_time(secs)
}

fn main() -> eframe::Result<()> {
    attach_parent_console();
    install_crash_log();
    #[cfg(windows)]
    paste_watcher();
    // support switch: DET_VIEW_SELFTEST_PANIC=1 proves the crash log works
    if std::env::var("DET_VIEW_SELFTEST_PANIC").map(|v| v == "1").unwrap_or(false) {
        panic!("selftest: crash log check");
    }
    // one icon for the window, the taskbar and (via det_view.ico) the shortcuts
    let icon = image::load_from_memory(include_bytes!("../assets/det_view_icon.png"))
        .ok()
        .map(|i| {
            let rgba = i.to_rgba8();
            let (w, h) = rgba.dimensions();
            egui::IconData { rgba: rgba.into_raw(), width: w, height: h }
        });
    let mut vb = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 860.0])
        .with_icon(icon.unwrap_or_default())
        .with_transparent(false); // never ask for a translucent surface
    if let Some(ic) = app_icon() {
        vb = vb.with_icon(Arc::new(ic)); // our logo on the window (egui 0.29: with_icon takes Arc<IconData>)
    }
    let want_wgpu = std::env::args().any(|a| a == "--wgpu");
    let force_glow = std::env::args().any(|a| a == "--glow");
    let prefer_glow = !want_wgpu && (force_glow || software_gl_beside_exe());
    if std::env::args().any(|a| a == "--verbose") {
        elog!(
            "det_view {} - preferring {}, software OpenGL beside exe: {}",
            env!("CARGO_PKG_VERSION"),
            if prefer_glow { "OpenGL" } else { "DirectX (wgpu)" },
            software_gl_beside_exe()
        );
    }

    let first = if prefer_glow { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu };
    let second = if prefer_glow { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow };
    match run_with(first, vb.clone()) {
        Ok(()) => Ok(()),
        Err(e) => {
            elog!("{:?} backend unavailable ({e}), retrying with {:?}", first, second);
            match run_with(second, vb) {
                Ok(()) => Ok(()),
                Err(e2) => {
                    // No GPU and no usable OpenGL: Windows Sandbox, a plain VM or an RDP
                    // session. Say so instead of vanishing silently.
                    let msg = format!(
                        "DET_VIEW could not start on this machine.\n\n\
                         No usable graphics device was found:\n  - first choice: {e}\n  - fallback: {e2}\n\n\
                         This happens in Windows Sandbox, virtual machines without a GPU, and\
                         RDP sessions.\n\n\
                         The command line tool still works here:\n  det_view.exe --help\n\n\
                         To run the window on such a machine, use the keyboard-friendly\
                         software-renderer download, which ships a software OpenGL beside\
                         the exe, or place a Mesa opengl32.dll in this folder."
                    );
                    elog!("{msg}");
                    show_error_dialog("DET_VIEW - no graphics device", &msg);
                    Ok(())
                }
            }
        }
    }
}
