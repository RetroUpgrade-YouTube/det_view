// Settings that survive a restart: theme, thumbnail size, which panes are visible,
// contact sheet options, rename template. Plain key=value text in
// %APPDATA%\det_view\settings.txt so it can be inspected or deleted by hand.
// Written as-you-go (at most once a second) rather than only on exit, so a crash
// cannot lose the layout the user just arranged.

use std::collections::HashMap;
use std::path::PathBuf;

pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("det_view").join("settings.txt"))
}

pub fn load() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(p) = path() else { return map };
    let Ok(text) = std::fs::read_to_string(p) else { return map };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn save(map: &HashMap<String, String>) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    let mut body = String::from("# det_view settings\n");
    for k in keys {
        body.push_str(k);
        body.push('=');
        body.push_str(&map[k]);
        body.push('\n');
    }
    let _ = std::fs::write(p, body);
}
