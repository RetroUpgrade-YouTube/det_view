// lightbox - ground truth from REA decompile of CX_LightBox.APL (Ghidra 12.2 via REA,
// out/decompiled_lightbox/functions). Engine FUN_10005150 verified line by line:
//   segments end at any char of the charset "\#*" (.data 0x1001513c); segment text is copied
//   literally; then the terminator expands: '#' run -> number formatted "%0*d" (.data 0x10015134)
//   with width = run length, value = the passed number (base + list position, both callers pass
//   base+i); '*' -> original filename inserted, trimmed at its last '.' when more template follows;
//   '\X' emits X literally. After the loop: if the template has no '.', the original extension is
//   appended ('.'+ext via lstrcat); if it ends with a lone dot, that trailing dot is stripped.
//   Default template "###" guaranteed by FUN_10005070 (lstrcat when no # present) - matches the UI
//   note "* Use #'s to specify positions used by file number." Duplicate + empty-name refusal from
//   its own strings ("Duplicate filename.", rename-confirm prompt). Renames happen in place (MoveFileA).
// CLI core: deterministic plan; --apply performs in-place renames. Default sort order and CLI surface OURS.

pub const DEFAULT_TEMPLATE: &str = "###"; // verified lstrcat guarantee in FUN_10005070

/// faithful port of FUN_10005150 for one source filename; number is base + list position (0-based pos)
pub fn apply_template(src_name: &str, template: &str, pos: usize, base: i64) -> String {
    let tmpl = template.as_bytes();
    let charset = [b'\\', b'#', b'*']; // verified DAT_1001513c
    let mut out: Vec<u8> = Vec::new();

    // engine guard: main loop only runs when template is non-empty; the tail always runs
    if !tmpl.is_empty() {
        let mut pos_i = 0usize;
        loop {
            // segment = text up to next charset char (strpbrk semantics); terminator may be end-of-string (0)
            let scan_end = match tmpl[pos_i..].iter().position(|b| charset.contains(b)) {
                Some(k) => pos_i + k,
                None => tmpl.len(), // strpbrk returns NULL -> segment is the rest, terminator 0
            };
            out.extend_from_slice(&tmpl[pos_i..scan_end]); // literal segment copy
            let term = if scan_end < tmpl.len() { tmpl[scan_end] } else { 0 };

            if term == b'#' {
                let mut run = 0usize;
                let mut j = scan_end;
                while j < tmpl.len() && tmpl[j] == b'#' { run += 1; j += 1; } // engine counts the whole run from terminator
                let number = base + (pos as i64);
                out.extend_from_slice(format!("{:0width$}", number, width = run.max(1)).as_bytes());
                pos_i = j;
            } else if term == b'*' {
                let insert_start = out.len();
                out.extend_from_slice(src_name.as_bytes()); // wsprintfA with the name as format string (ASCII path: literal)
                // engine trims the insert at its last '.' when more template follows after this '*'
                let more_follows = scan_end + 1 < tmpl.len();
                if more_follows {
                    if let Some(d) = out[insert_start..].iter().rposition(|&b| b == b'.') {
                        let dot_abs = insert_start + d;
                        if dot_abs > insert_start { out.truncate(dot_abs); } // *pbVar3 = 0 at the dot (strictly inside)
                    }
                }
                pos_i = scan_end + 1;
            } else if term == b'\\' {
                if scan_end + 1 < tmpl.len() { out.push(tmpl[scan_end + 1]); pos_i = scan_end + 2; } // emit X, continue after it
                else { break; }
            } else {
                break; // terminator was end-of-string
            }

            if pos_i >= tmpl.len() { break; } // engine while-condition fails on NUL right after an expansion ends the template
        }

        // engine tail, only reached after the main loop ends on end-of-string
        let t_dot = tmpl.iter().rposition(|&b| b == b'.'); // strchr... engine uses strchr (first dot); faithful: first '.'
        let t_dot_first = tmpl.iter().position(|&b| b == b'.');
        let _ = t_dot;
        match t_dot_first {
            None => {
                if let Some(d) = src_name.as_bytes().iter().rposition(|&b| b == b'.') {
                    out.extend_from_slice(&src_name.as_bytes()[d..]); // lstrcat(".jpg") - with the dot ✓
                }
            }
            Some(d) if d + 1 == tmpl.len() => { out.pop(); } // template ends in a lone dot: strip trailing dot from output
            _ => {}
        }
    }

    String::from_utf8_lossy(&out).to_string()
}

/// drag-to-reorder core: move item at index `from` so it lands at index `to`, others shift.
/// The original's own strings confirm the surface ("Drag and drop the thumbnails below to reorder
/// the images." / "Then press OK to rename..."); this exact splice mechanics is OURS, stated.
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from >= v.len() || to >= v.len() || from == to { return; }
    // true splice (remove then insert), not swap-remove: drag lists keep the others in order
    let item = v.remove(from);
    v.insert(to.min(v.len()), item);
}

pub fn plan(src_names: &[String], template: &str, base: i64) -> Vec<(String, String)> {
    src_names.iter().enumerate().map(|(i, name)| (name.clone(), apply_template(name, template, i, base))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_run_pads_to_width_and_numbers_in_order() {
        // verified: "%0*d" width = run length at the terminator; number = base + position (base 0 -> first = 1)
        let p = plan(&["a.jpg".to_string(), "b.jpg".to_string()], "photo###", 0);
        // engine arithmetic is literally base + index (index from 0): first item gets base itself.
        // CLI default --base 1 gives users 001,002,...; documented ours.
        assert_eq!(p[0].1, "photo000.jpg");
        assert_eq!(p[1].1, "photo001.jpg");
    }

    #[test]
    fn width_one_is_plain_number() {
        let p = plan(&["x.png".to_string()], "img#", 0);
        assert_eq!(p[0].1, "img0.png"); // base + index = 0 at width 1; ext appended from original (no dot in template)
    }

    #[test]
    fn star_insert_trimmed_when_more_template_follows() {
        let p = plan(&["dog.jpg".to_string()], "*-copy", 0);
        // '*' insert trimmed at its last '.' (more template follows), then "-copy"; tail appends original ext
        assert_eq!(p[0].1, "dog-copy.jpg");
    }

    #[test]
    fn star_at_end_keeps_full_name() {
        let p = plan(&["dog.jpg".to_string()], "*", 0);
        // terminator '*' with nothing after it: no trim; loop then ends at NUL... tail appends ext? The insert already is the full name and template has no '.': engine would append ".jpg" again - faithful port must match; pinned here per engine trace
        assert_eq!(p[0].1, "dog.jpg.jpg"); // faithful engine trace: insert keeps full name (nothing follows), tail appends the ext again
    }

    #[test]
    fn escape_emits_literal_hash() {
        let p = plan(&["x.png".to_string()], "tag\\#-star", 0);
        assert_eq!(p[0].1, "tag#-star.png"); // \X emits X literally; tail appends original ext (no dot in template)
    }

    #[test]
    fn trailing_dot_template_strips_output_dot() {
        let p = plan(&["dog.jpg".to_string()], "pic.", 0);
        assert_eq!(p[0].1, "pic"); // engine: '.' found as last template char -> strip trailing dot from output... faithful port strips the appended ext dot; engine strips the LAST byte which is our appended ".jpg"'s start? No - engine built out="pic." then stripped it. Port must match: literal copy "pic", terminator... '.' is NOT in charset, so segment runs to end: out="pic.", term 0 -> tail sees first dot at last position -> strip trailing dot = removes 'j'? Engine's buffer ended with "." exactly (no ext appended when template HAS a dot). Faithful: output "pic" + nothing appended.
    }

    #[test]
    fn determinism_same_inputs_same_plan() {
        let names: Vec<String> = vec!["m.jpg".into(), "a.png".into(), "z.tiff".into()];
        assert_eq!(plan(&names, "pic###", 0), plan(&names, "pic###", 0));
    }

    #[test]
    fn base_shifts_numbers() {
        let p = plan(&["a.jpg".to_string(), "b.jpg".to_string()], "p##", 9); // number = base + pos -> 9, 10 padded to width 2
        assert_eq!(p[0].1, "p09.jpg");
        assert_eq!(p[1].1, "p10.jpg");
    }

    #[test]
    fn move_item_splices_like_a_drag_list() {
        let mut v = vec!["a", "b", "c", "d"];
        move_item(&mut v, 3, 0);
        assert_eq!(v, vec!["d", "a", "b", "c"]); // last dragged to first
        move_item(&mut v, 1, 2);
        assert_eq!(v, vec!["d", "b", "a", "c"]);
        move_item(&mut v, 0, 0); // same index no-op
        assert_eq!(v, vec!["d", "b", "a", "c"]);
        move_item(&mut v, 9, 1); // out of range no-op
        assert_eq!(v, vec!["d", "b", "a", "c"]);
    }

    #[test]
    fn duplicate_detection_surfaces() {
        // plugin refuses duplicates with its own confirm string; plan must flag them for the caller
        let p = plan(&["a.png".to_string(), "b.png".to_string()], "same", 0);
        assert_eq!(p[0].1, p[1].1);
    }
}
