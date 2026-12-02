// Thumbnail cache. Lives in %LOCALAPPDATA%\det_view\thumbs - never %TEMP%.
// Payload is PNG-compressed RGBA (small on disk), keyed on path + mtime + size.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"ACV2";
const DEFAULT_CAP_MB: u64 = 256;

#[derive(Clone)]
#[allow(dead_code)]
pub struct Cache {
    root: PathBuf,
    pub enabled: bool,
    cap_bytes: u64,
}

#[allow(dead_code)]
impl Cache {
    pub fn new(enabled: bool) -> Self {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        let root = base.join("det_view").join("thumbs");
        if enabled {
            let _ = std::fs::create_dir_all(&root);
        }
        let cap_mb = std::env::var("DET_VIEW_CACHE_MB").or_else(|_| std::env::var("ACDVIEW_CACHE_MB"))
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_CAP_MB);
        Cache { root, enabled, cap_bytes: cap_mb * 1024 * 1024 }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn key(&self, p: &Path) -> Option<u64> {
        let md = std::fs::metadata(p).ok()?;
        let mtime = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        let mut h = DefaultHasher::new();
        p.to_string_lossy().hash(&mut h);
        mtime.hash(&mut h);
        md.len().hash(&mut h);
        Some(h.finish())
    }

    /// Returns (orig_w, orig_h, png_bytes). Decoding is left to the caller's worker.
    pub fn get(&self, p: &Path) -> Option<(u32, u32, Vec<u8>)> {
        if !self.enabled {
            return None;
        }
        let k = self.key(p)?;
        let d = std::fs::read(self.root.join(format!("{:016x}.bin", k))).ok()?;
        if d.len() < 20 || &d[0..4] != MAGIC {
            return None;
        }
        let rd = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        Some((rd(4), rd(8), d[20..].to_vec()))
    }

    pub fn put(&self, p: &Path, ow: u32, oh: u32, w: u32, h: u32, rgba: &[u8]) {
        if !self.enabled {
            return;
        }
        let Some(k) = self.key(p) else { return };
        let mut png: Vec<u8> = Vec::new();
        {
            use image::ImageEncoder;
            let enc = image::codecs::png::PngEncoder::new(&mut png);
            if enc
                .write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
                .is_err()
            {
                return;
            }
        }
        let mut out = Vec::with_capacity(20 + png.len());
        out.extend_from_slice(MAGIC);
        for v in [ow, oh, w, h] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&png);
        let _ = std::fs::write(self.root.join(format!("{:016x}.bin", k)), out);
        self.enforce_cap();
    }

    /// Drop oldest entries until the cache fits its budget.
    pub fn enforce_cap(&self) -> usize {
        let (_, total) = self.stats();
        if total <= self.cap_bytes {
            return 0;
        }
        let mut entries: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                if let Ok(m) = e.metadata() {
                    let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
                    entries.push((t, m.len(), e.path()));
                }
            }
        }
        entries.sort();
        let mut freed = 0usize;
        let mut total = total;
        for (_, len, path) in entries {
            if total <= self.cap_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                freed += 1;
            }
        }
        freed
    }

    pub fn purge(&self) -> usize {
        let mut n = 0;
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                if std::fs::remove_file(e.path()).is_ok() {
                    n += 1;
                }
            }
        }
        n
    }

    /// Where the cache lives, for the Cache dialog.
    pub fn dir_hint() -> String {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("det_view").join("thumbs").display().to_string()
    }

    pub fn stats(&self) -> (usize, u64) {
        let mut n = 0;
        let mut bytes = 0;
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                if let Ok(m) = e.metadata() {
                    n += 1;
                    bytes += m.len();
                }
            }
        }
        (n, bytes)
    }

    /// Decode every entry: proves the cache is readable, not just present.
    pub fn verify(&self) -> (usize, usize) {
        let mut ok = 0;
        let mut bad = 0;
        if let Ok(rd) = std::fs::read_dir(&self.root) {
            for e in rd.flatten() {
                match std::fs::read(e.path()) {
                    Ok(d) if d.len() > 20 && &d[0..4] == MAGIC => {
                        if image::load_from_memory(&d[20..]).is_ok() {
                            ok += 1;
                        } else {
                            bad += 1;
                        }
                    }
                    _ => bad += 1,
                }
            }
        }
        (ok, bad)
    }
}
