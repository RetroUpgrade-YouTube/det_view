// Flip - the original lists them as separate commands (flip horizontal / flip vertical);
// ours is one command with a flag. Both directions, in place, same encode whitelist as rotate.
use image::DynamicImage;

pub fn apply(img: &DynamicImage, vertical: bool) -> DynamicImage { if vertical { img.flipv() } else { img.fliph() } }

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    fn two(a: [u8; 3], b: [u8; 3], horiz_layout: bool) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
        // 2x1 when horizontal layout, 1x2 otherwise - so the test shows the swap happening
        let px = if horiz_layout { vec![a, b] } else { vec![a, b] };
        let dims = if horiz_layout { (2u32, 1u32) } else { (1u32, 2u32) };
        ImageBuffer::from_raw(dims.0, dims.1, px.concat()).unwrap()
    }

    #[test]
    fn horizontal_flip_swaps_columns() {
        let img = two([10, 20, 30], [200, 40, 60], true);
        let out = apply(&DynamicImage::ImageRgb8(img), false);
        let out = out.to_rgb8();
        assert_eq!(out.get_pixel(0, 0).0, [200, 40, 60]);
        assert_eq!(out.get_pixel(1, 0).0, [10, 20, 30]);
    }

    #[test]
    fn vertical_flip_swaps_rows() {
        let img = two([10, 20, 30], [200, 40, 60], false);
        let out = apply(&DynamicImage::ImageRgb8(img), true);
        let out = out.to_rgb8();
        assert_eq!(out.get_pixel(0, 0).0, [200, 40, 60]);
        assert_eq!(out.get_pixel(0, 1).0, [10, 20, 30]);
    }
}
