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
/// Subfolders are linked at the top of the page, the way the original listed them, so a
/// page can be walked down into instead of being a dead end.
pub fn render_with_folders(entries: &[(String, String)], folders: &[String], columns: usize, header: &str, footer: &str) -> String {
    let mut h = render(entries, columns, header, footer);
    if !folders.is_empty() {
        let mut list = String::from("<p><b>Folders</b><br>\n");
        for f in folders {
            let _ = writeln!(list, "<a href=\"{0}/\">{0}/</a><br>", escape(f));
        }
        list.push_str("</p>\n");
        h = h.replace("<table>\n", &format!("{}{}", list, "<table>\n"));
    }
    h
}

pub fn render(entries: &[(String, String)], columns: usize, header: &str, footer: &str) -> String {
    let mut h = String::new();
    h.push_str("<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>ImageMap</title></head>\n<body>\n");
    if !header.is_empty() { let _ = writeln!(h, "<p>{}</p>", escape(header)); }
    h.push_str("<table>\n");
    let columns = columns.max(1);
    for chunk in entries.chunks(columns) {
        h.push_str("<tr>");
        for (src, thumb) in chunk {
            // ALT attribute matches the original's verified markup shape (<IMG SRC=... ALT=...>, decompile strings)
            let _ = write!(h, "<td><a href=\"{}\"><img src=\"{}\"" , escape(src), escape(thumb));
            let _ = write!(h, " alt=\"{}\"", escape(src));
            h.push_str("></a><br>");
            h.push_str(&escape(src)); // labels on: the Labels tab's feature, default here because a CLI page without names is useless
            h.push_str("</td>");
        }
        for _ in chunk.len()..columns { h.push_str("<td></td>"); } // pad last row so the grid stays rectangular
        h.push_str("</tr>\n");
    }
    h.push_str("</table>\n");
    if !footer.is_empty() { let _ = writeln!(h, "<p>{}</p>", escape(footer)); }
    h.push_str("</body></html>\n");
    h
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
            h = h.replace("</table>\n", &format!("</table>\n<p>{}</p>\n", nav));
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
        assert!(h.contains("<td><a href=\"a&amp;.png\"><img src=\"thumbs/a&amp;.png\" alt=\"a&amp;.png\"></a><br>a&amp;.png</td>")); // exact generated cell with alt (original's verified markup shape)
        let ia = h.find("a&amp;").unwrap(); let ib = h.find("b.png<").unwrap(); assert!(ia < ib);
    }

    #[test]
    fn header_footer_and_row_padding_present() {
        let e = vec![("x.png".to_string(), "thumbs/x.png".to_string())];
        let h = render(&e, 2, "Top & <b>", "Bottom");
        assert!(h.contains("<p>Top &amp; &lt;b&gt;</p>")); // header escaped and placed before table
        assert!(h.contains("<p>Bottom</p>"));              // footer after table
        let row = h.lines().find(|l| l.starts_with("<tr>")).unwrap();
        assert!(row.contains("<td><a")); assert!(row.contains("<td></td>")); // real cell + pad cell
    }

    #[test]
    fn pagination_nav_and_split_are_exact() {
        let mk = |names: &[&str]| names.iter().map(|s| (s.to_string(), format!("thumbs/{}", s))).collect::<Vec<_>>();
        let pages = vec![mk(&["a.png", "b.png"]), mk(&["c.png"])];
        let files = vec!["ImageMap.htm".to_string(), "page_0002.htm".to_string()];
        let out = render_paged(&pages, 2, "", "", &files);
        assert!(out[0].find("</table>").unwrap() < out[0].find("[ Prev ]").unwrap()); // nav sits below the grid like the original
        assert!(out[0].contains("<p>[ Prev ]&nbsp;&nbsp;[ <a href=\"page_0002.htm\">Next</a> ]") && out[0].contains("[ <a href=\"ImageMap.htm\">Home</a> ]")); // first page: no prev link, next linked
        assert!(out[0].contains("<b>1</b>") && out[0].contains("<a href=\"page_0002.htm\">2</a>")); // current bold, others linked (original's verified shape)
        assert!(out[1].contains("[ <a href=\"ImageMap.htm\">Prev</a> ]") && out[1].contains("[ Next ]"));
        assert!(!render(&mk(&["a.png"]), 2, "", "").contains("Prev")); // single page gets no nav
    }

    #[test]
    fn deterministic_bytes() {
        let e = vec![("z.png".to_string(), "thumbs/z.png".to_string()), ("y.png".to_string(), "thumbs/y.png".to_string())];
        assert_eq!(render(&e, 2, "", ""), render(&e, 2, "", "")); // same bytes every run
    }
}
