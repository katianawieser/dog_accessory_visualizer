//! The colors of a material sample photo (M3b). This project's own code,
//! built on the copied `photo_colors` (the color math) and `photos::process`
//! (decoding).
//!
//! **Only the middle of the photo counts.** A photo of a biothane strip
//! usually has a table, a hand or a wall around it; those colors would
//! otherwise crowd out the material. The middle [`MIDDLE`] of the width and
//! height (about a third of the picture) is what's measured, and the page
//! asks the maker to fill the frame with the material.
//!
//! Lighting still matters: a photo in warm indoor light looks warmer than
//! the material. The page suggests daylight; the maker has the final say,
//! since the result only fills in the color picker.

use image::DynamicImage;

use crate::photo_colors::{self, MainColor};

/// Share of the width and of the height measured, centred.
pub const MIDDLE: f32 = 0.6;

/// At most this many colors are offered.
pub const MAX_COLORS: usize = 4;

/// The main colors in the middle of `image`, largest first.
pub fn colors(image: &DynamicImage) -> Vec<MainColor> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return Vec::new();
    }
    // At least 1 pixel, so a tiny image still has a middle.
    let crop_w = ((width as f32 * MIDDLE).round() as u32).clamp(1, width);
    let crop_h = ((height as f32 * MIDDLE).round() as u32).clamp(1, height);
    let middle = image
        .crop_imm((width - crop_w) / 2, (height - crop_h) / 2, crop_w, crop_h)
        .to_rgb8();
    photo_colors::main_colors(middle.pixels().map(|p| p.0), MAX_COLORS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    const PURPLE: Rgb<u8> = Rgb([90, 40, 150]);
    const TABLE: Rgb<u8> = Rgb([200, 170, 120]);

    /// A purple strip down the middle of a tan table: the strip is the
    /// middle 40% of the width, so the table is 60% of the whole photo.
    fn strip_on_table() -> DynamicImage {
        let image = RgbImage::from_fn(
            100,
            100,
            |x, _| {
                if (30..70).contains(&x) { PURPLE } else { TABLE }
            },
        );
        DynamicImage::ImageRgb8(image)
    }

    #[test]
    fn the_material_in_the_middle_comes_first() {
        let found = colors(&strip_on_table());
        // Over the whole photo the table would win (60%); in the middle 60×60
        // the strip covers 40 of 60 columns.
        assert_eq!(found[0].rgb, PURPLE.0);
        assert!((found[0].share - 40.0 / 60.0).abs() < 0.01);
        assert_eq!(found[0].hex(), "#5a2896");
        assert_eq!(found[1].rgb, TABLE.0);
    }

    #[test]
    fn a_whole_photo_of_material_is_one_color() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(50, 80, PURPLE));
        let found = colors(&image);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].share, 1.0);
    }

    #[test]
    fn tiny_and_empty_images_dont_panic() {
        let one = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, PURPLE));
        assert_eq!(colors(&one).len(), 1);
        let none = DynamicImage::ImageRgb8(RgbImage::new(0, 0));
        assert!(colors(&none).is_empty());
    }
}
