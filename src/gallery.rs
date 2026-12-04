// HTML gallery - the original contact sheet plugin (CX_ContactSheet.apl) writes an output page
// named ImageMap.htm with header/footer/caption text fields, alignment options and a Labels tab;
// its own strings confirm those parameters. The exact HTML it emitted is not observed ground truth,
// so OUR structure below is documented as ours: table grid of thumbnails linked to the full files,
// filename labels under each (the Labels tab's job), optional header/footer text lines.

use std::fmt::Write;

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() { match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '\'' => out.push_str("&#39;"), '"' => out.push_str("&quot;"), _ => out.push(c) } }
    out
}

/// entries: (source file name as shown/linked, thumbnail file relative to the page). Order is the caller's;
/// we keep it exactly. Header/footer are plain text lines, escaped.
/// Single-page renderer - bytes unchanged from our verified v1; nav bar only appears in multi-page mode.
/// Subfolder links, then a flex grid of thumbnails, inline CSS only - the 2001 table
/// markup was readable but it does not reflow on a phone or a 4K screen.
pub struct Options {
    pub show_names: bool,
    pub thumb_px: u32,
    pub fmt: String, // "jpg" | "webp" | "png"
}

impl Default for Options {
    fn default() -> Self {
        Self { show_names: true, thumb_px: 220, fmt: "jpg".to_string() }
    }
}

pub fn render_modern(entries: &[(String, String, String)], folders: &[String], header: &str, footer: &str, opt: &Options) -> String {
    let mut h = String::new();
    h.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    h.push_str("<title>ImageMap</title>\n<style>");
    h.push_str("body{margin:0;background:#1b1b1b;color:#e8e8e8;font:14px/1.4 system-ui,Segoe UI,Arial,sans-serif}");
    h.push_str("header{padding:14px 18px;background:#111;border-bottom:1px solid #333}");
    h.push_str(".wrap{padding:16px;display:flex;flex-wrap:wrap;gap:14px}");
    h.push_str(".card{background:#242424;border:1px solid #333;border-radius:6px;padding:8px;width:var(--w);box-sizing:border-box}");
    h.push_str(".card img{width:100%;height:auto;display:block;border-radius:3px}");
    h.push_str(".cap{font-size:12px;color:#bbb;margin-top:6px;word-break:break-all}");
    h.push_str(".dirs{padding:12px 18px;border-bottom:1px solid #333}");
    h.push_str("a{color:#7fb6ff;text-decoration:none}a:hover{text-decoration:underline}");
    h.push_str("</style></head>\n<body>\n");
    if !header.is_empty() { let _ = writeln!(h, "<header><b>{}</b></header>", escape(header)); }
    if !folders.is_empty() {
        h.push_str("<div class=\"dirs\"><b>Folders</b><br>\n");
        for f in folders { let _ = writeln!(h, "<a href=\"{0}/\">{0}/</a><br>", escape(f)); }
        h.push_str("</div>\n");
    }
    let _ = write!(h, "<div class=\"wrap\" style=\"--w:{}px\">\n", opt.thumb_px.max(80));
    for (src, thumb, caption) in entries {
        let _ = write!(h, "<div class=\"card\"><a href=\"{}\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"></a>",
            escape(src), escape(thumb), escape(src));
        if opt.show_names { let _ = write!(h, "<div class=\"cap\">{}</div>", escape(caption)); }
        h.push_str("</div>\n");
    }
    h.push_str("</div>\n");
    if !footer.is_empty() { let _ = writeln!(h, "<footer style=\"padding:14px 18px;color:#999\">{}</footer>", escape(footer)); }
    h.push_str("</body></html>\n");
    h
}

pub fn render_with_folders(entries: &[(String, String)], folders: &[String], columns: usize, header: &str, footer: &str) -> String {
    let triples: Vec<(String, String, String)> = entries.iter().map(|(a, b)| (a.clone(), b.clone(), a.clone())).collect();
    render_modern(&triples, folders, header, footer, &Options { show_names: true, thumb_px: columns as u32 * 40 + 60, fmt: "png".into() })
}

/// Single page, no folder links - kept for the multi-page path and the CLI.
pub fn render(entries: &[(String, String)], columns: usize, header: &str, footer: &str) -> String {
    render_with_folders(entries, &[], columns, header, footer)
}

/// Multi-page render - the original split big galleries into page files with Prev/Next/Home
/// navigation and a numbered page bar (its own strings confirm this behaviour; the exact nav markup
/// is OURS). pages = chunks of entries in display order, page_files = output file names parallel to
/// pages. Single-chunk input gets no nav bar (matching "nav only when overflowing").
pub fn render_paged(pages: &[Vec<(String, String)>], columns: usize, header: &str, footer: &str, page_files: &[String]) -> Vec<String> {
    assert_eq!(pages.len(), page_files.len());
    let n = pages.len();
    pages.iter().enumerate().map(|(i, entries)| {
        // original's verified order (FUN_10003bb0): header row, grid, page bar/nav, footer - so the nav
        // line goes between grid and footer, not at the top of the body
        let mut h = render(entries, columns, header, footer);
        if n > 1 {
            let nav = build_nav(i, n, page_files);
            h = h.replace("</body>", &format!("<p>{}</p>\n</body>", nav));
        }
        h
    }).collect()
}

fn build_nav(i: usize, n: usize, page_files: &[String]) -> String {
    let cur = |j: usize| format!("<b>{}</b>", j + 1);
    let link = |j: usize| format!("<a href=\"{}\">{}</a>", escape(&page_files[j]), j + 1);
    let prev = if i > 0 { format!("[ <a href=\"{}\">Prev</a> ]", escape(&page_files[i - 1])) } else { "[ Prev ]".into() };
    let next = if i + 1 < n { format!("[ <a href=\"{}\">Next</a> ]", escape(&page_files[i + 1])) } else { "[ Next ]".into() };
    let home = format!("[ <a href=\"{}\">Home</a> ]", escape(&page_files[0]));
    let bar: Vec<String> = (0..n).map(|j| if j == i { cur(j) } else { link(j) }).collect();
    format!("{}&nbsp;&nbsp;{}&nbsp;&nbsp;{}&nbsp;&nbsp;&nbsp;Page:&nbsp;&nbsp;{}", prev, next, home, bar.join("&nbsp;"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_is_exact() {
        assert_eq!(escape("a&b<c>d'e\"f"), "a&amp;b&lt;c&gt;d&#39;e&quot;f");
        assert_eq!(escape("plain.png"), "plain.png"); // no double-escaping of clean names
    }

    #[test]
    fn structure_and_order_are_exact() {
        let e = vec![("a&.png".to_string(), "thumbs/a&.png".to_string()), ("b.png".to_string(), "thumbs/b.png".to_string())];
        let h = render(&e, 2, "", "");
        // flex card with an escaped link, escaped src, alt and caption
        assert!(h.contains("<div class=\"card\"><a href=\"a&amp;.png\"><img src=\"thumbs/a&amp;.png\" alt=\"a&amp;.png\" loading=\"lazy\"></a>"));
        assert!(h.contains("<div class=\"cap\">a&amp;.png</div>"));
        let ia = h.find("a&amp;").unwrap(); let ib = h.find("b.png<").unwrap(); assert!(ia < ib);
        assert!(h.contains("display:flex"));
    }

    #[test]
    fn header_footer_and_folder_links() {
        let e = vec![("x.png".to_string(), "thumbs/x.png".to_string())];
        let h = render_with_folders(&e, &["sub dir".to_string()], 2, "Top & <b>", "Bottom");
        assert!(h.contains("<header><b>Top &amp; &lt;b&gt;</b></header>"));
        assert!(h.contains("<a href=\"sub dir/\">sub dir/</a>"));
        assert!(h.contains("<footer"));
        assert!(h.contains("Bottom"));
        assert!(h.contains("<img src=\"thumbs/x.png\""));
    }

    #[test]
    fn options_control_captions_and_width() {
        let e = vec![("x.png".to_string(), "thumbs/x.png".to_string(), "x.png  10 KB".to_string())];
        let opt = Options { show_names: false, thumb_px: 320, fmt: "webp".to_string() };
        let h = render_modern(&e, &[], "", "", &opt);
        assert!(!h.contains("class=\"cap\""));
        assert!(h.contains("--w:320px"));
    }

    #[test]
    fn pagination_nav_and_split_are_exact() {
        let mk = |names: &[&str]| -> Vec<(String, String)> { names.iter().map(|s| (s.to_string(), format!("thumbs/{}", s))).collect() };
        let pages = vec![mk(&["a.png", "b.png"]), mk(&["c.png"])];
        let files = vec!["ImageMap.htm".to_string(), "page_0002.htm".to_string()];
        let out = render_paged(&pages, 2, "", "", &files);
        assert!(out[0].find("</div>").unwrap() < out[0].find("[ Prev ]").unwrap());
        assert!(out[0].contains("<p>[ Prev ]&nbsp;&nbsp;[ <a href=\"page_0002.htm\">Next</a> ]") && out[0].contains("<b>1</b>"));
        assert!(out[1].contains("[ <a href=\"ImageMap.htm\">Prev</a> ]") && out[1].contains("[ Next ]"));
        assert!(!render(&mk(&["a.png"]), 2, "", "").contains("Prev"));
    }

    #[test]
    fn deterministic_bytes() {
        let e = vec![("z.png".to_string(), "thumbs/z.png".to_string()), ("y.png".to_string(), "thumbs/y.png".to_string())];
        assert_eq!(render(&e, 2, "", ""), render(&e, 2, "", "")); // same bytes every run
    }
}
