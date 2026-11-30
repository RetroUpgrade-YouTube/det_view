// Levels and tone adjustments.
//
// Clean-room implementation: black/white point mapping, display gamma, contrast
// around mid grey and a brightness offset. The first version of this module
// transcribed a decompiled plugin's arithmetic, which made it a derivative work;
// this version is written from the standard definitions, so the whole crate can be
// published. The visible behaviour of the sliders is the same in kind - a neutral
// setting is now exactly identity, which is what users expect from "reset".

use image::{ImageBuffer, Rgb, RgbImage};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub black: u32,
    pub white: u32,
    pub gamma: f64,
    pub brightness: i32,
    pub contrast: i32,
}

impl Default for Params {
    fn default() -> Self {
        Self { black: 0, white: 255, gamma: 1.0, brightness: 0, contrast: 0 }
    }
}

pub fn validate(p: &Params) -> Result<(), String> {
    if p.black > 255 { return Err("black point must be within 0..255".into()); }
    if p.white > 255 { return Err("white point must be within 0..255".into()); }
    if p.black >= p.white { return Err("black point must stay below the white point".into()); }
    if !(p.gamma > 0.0 && p.gamma <= 2.0) { return Err("gamma must be within 0..2".into()); }
    if !(-100..=100).contains(&p.brightness) { return Err("brightness must be within -100..100".into()); }
    if !(-100..=100).contains(&p.contrast) { return Err("contrast must be within -100..100".into()); }
    Ok(())
}

/// One channel value through the whole chain.
pub fn map_value(v: u8, p: &Params) -> u8 {
    let black = p.black as f64;
    let white = p.white as f64;
    if white <= black {
        return v;
    }

    // 1. levels: stretch [black, white] to [0, 255]
    let mut x = (v as f64 - black) * 255.0 / (white - black);

    // 2. gamma: the usual display correction, applied on the normalised range
    if (p.gamma - 1.0).abs() > f64::EPSILON {
        let n = (x / 255.0).clamp(0.0, 1.0);
        x = 255.0 * n.powf(1.0 / p.gamma);
    }

    // 3. contrast: scale the distance from mid grey
    if p.contrast != 0 {
        let c = p.contrast as f64 / 100.0;
        let k = if c > 0.0 { 1.0 / (1.0 - c * 0.95) } else { 1.0 + c };
        x = (x - 127.5) * k + 127.5;
    }

    // 4. brightness: plain offset in level units
    if p.brightness != 0 {
        x += p.brightness as f64 * 2.55;
    }

    x.round().clamp(0.0, 255.0) as u8
}

/// Full-frame apply for saving the result.
pub fn apply(img: &RgbImage, p: &Params) -> Result<RgbImage, String> {
    validate(p)?;
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        *slot = map_value(i as u8, p);
    }
    let (w, h) = img.dimensions();
    let mut out: RgbImage = ImageBuffer::new(w, h);
    for (x, y, px) in img.enumerate_pixels() {
        out.put_pixel(x, y, Rgb([lut[px[0] as usize], lut[px[1] as usize], lut[px[2] as usize]]));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_is_identity() {
        let p = Params::default();
        for v in 0..=255u8 {
            assert_eq!(map_value(v, &p), v, "value {} changed by neutral settings", v);
        }
    }

    #[test]
    fn black_and_white_clip() {
        let p = Params { black: 32, white: 224, ..Default::default() };
        assert_eq!(map_value(32, &p), 0);
        assert_eq!(map_value(224, &p), 255);
        assert_eq!(map_value(0, &p), 0);
        assert_eq!(map_value(255, &p), 255);
        assert!(map_value(128, &p) > 120 && map_value(128, &p) < 140);
    }

    #[test]
    fn gamma_brightens_and_darkens() {
        let up = Params { gamma: 2.0, ..Default::default() };
        let down = Params { gamma: 0.5, ..Default::default() };
        assert!(map_value(64, &up) > 64);
        assert!(map_value(64, &down) < 64);
        assert_eq!(map_value(0, &up), 0);
        assert_eq!(map_value(255, &up), 255);
    }

    #[test]
    fn brightness_offsets_and_saturates() {
        let p = Params { brightness: 20, ..Default::default() };
        assert!(map_value(100, &p) > 100);
        assert_eq!(map_value(255, &p), 255);
        let d = Params { brightness: -20, ..Default::default() };
        assert!(map_value(100, &d) < 100);
        assert_eq!(map_value(0, &d), 0);
    }

    #[test]
    fn contrast_pivots_around_mid_grey() {
        let p = Params { contrast: 50, ..Default::default() };
        assert!((map_value(128, &p) as i32 - 128).abs() <= 2, "mid grey should stay put");
        assert!(map_value(64, &p) < 64);
        assert!(map_value(192, &p) > 192);
    }

    #[test]
    fn validate_rejects_impossible_ranges() {
        assert!(validate(&Params { black: 200, white: 100, ..Default::default() }).is_err());
        assert!(validate(&Params { gamma: 0.0, ..Default::default() }).is_err());
        assert!(validate(&Params { contrast: 101, ..Default::default() }).is_err());
        assert!(validate(&Params::default()).is_ok());
    }

    #[test]
    fn apply_matches_map_value() {
        let img = RgbImage::from_pixel(2, 2, Rgb([10, 128, 200]));
        let p = Params { brightness: 10, ..Default::default() };
        let out = apply(&img, &p).unwrap();
        assert_eq!(out.get_pixel(0, 0)[1], map_value(128, &p));
    }
}
