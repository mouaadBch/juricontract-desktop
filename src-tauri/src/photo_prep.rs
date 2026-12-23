//! Prepares a photo of a page for OCR: takes out the shadows a fold or a hand leaves on the paper.
//! (Flattening curved paper needs a model, so it is in ocr, with the other ones.)

use image::imageops::{self, FilterType};
use image::{GrayImage, Luma};

/// The paper's own shade is measured on a copy this many times smaller: the letters fade out.
const SHRINK: u32 = 8;
/// How far around a point its shade is averaged, as a share of the page's width.
const SPREAD: f32 = 0.02;

/// The page is cut in this many columns and rows to compare the light from place to place.
const PLACES: (u32, u32) = (24, 32);
/// Pixels looked at along each side of a place.
const PLACE_SIDE: u32 = 20;
/// The darkest places of a scan or a screenshot are at least this bright, compared with the
/// brightest ones. Scans measured 0.99 to 1.00, photos of paper 0.26 to 0.78.
const EVEN: f32 = 0.9;

/// Whether the page is a scan or a screenshot, with no shadow to take out and no curve to flatten.
pub fn is_evenly_lit(photo: &GrayImage) -> bool {
    let (columns, rows) = PLACES;
    let small = imageops::resize(
        photo,
        columns * PLACE_SIDE,
        rows * PLACE_SIDE,
        FilterType::Triangle,
    );
    // The shade of the paper in each place: its light pixels, so the text doesn't count.
    let shades: Vec<u8> = (0..columns * rows)
        .map(|i| {
            let (left, top) = (i % columns * PLACE_SIDE, i / columns * PLACE_SIDE);
            let place = imageops::crop_imm(&small, left, top, PLACE_SIDE, PLACE_SIDE);
            at_rank(place.to_image().into_raw(), 0.9)
        })
        .collect();
    let dark = f32::from(at_rank(shades.clone(), 0.1));
    let light = f32::from(at_rank(shades, 0.9));
    dark >= EVEN * light
}

/// The value with this share of the others below it.
fn at_rank(mut values: Vec<u8>, share: f32) -> u8 {
    values.sort_unstable();
    let rank = (values.len() as f32 * share) as usize;
    values.get(rank).copied().unwrap_or(0)
}

/// Makes the paper evenly white: each pixel is compared with the shade of the paper around it.
pub fn even_light(photo: &GrayImage) -> GrayImage {
    let (width, height) = photo.dimensions();
    let (small_width, small_height) = ((width / SHRINK).max(1), (height / SHRINK).max(1));
    let small = imageops::resize(photo, small_width, small_height, FilterType::Triangle);
    let shade = imageops::blur(&small, (small_width as f32 * SPREAD).max(1.0));
    let shade = imageops::resize(&shade, width, height, FilterType::Triangle);

    GrayImage::from_fn(width, height, |x, y| {
        let pixel = f32::from(photo.get_pixel(x, y).0[0]);
        let paper = f32::from(shade.get_pixel(x, y).0[0]).max(1.0);
        Luma([(pixel / paper * 255.0).min(255.0) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_is_told_from_a_scan() {
        let scan = GrayImage::from_fn(800, 1100, |_, y| Luma([if y % 40 < 6 { 20 } else { 252 }]));
        assert!(is_evenly_lit(&scan));
        let photo = GrayImage::from_fn(800, 1100, |x, _| Luma([if x < 400 { 130 } else { 230 }]));
        assert!(!is_evenly_lit(&photo));
    }

    #[test]
    fn a_shadow_disappears_and_the_ink_stays() {
        // A page half in the shade, with a thin line of ink across it.
        let photo = GrayImage::from_fn(800, 400, |x, y| {
            let paper = if x < 400 { 110.0 } else { 230.0 };
            let ink = if (200..204).contains(&y) { 0.3 } else { 1.0 };
            Luma([(paper * ink) as u8])
        });
        let even = even_light(&photo);
        let at = |x, y| even.get_pixel(x, y).0[0];
        assert!(at(100, 50) > 240 && at(700, 50) > 240);
        assert!(at(100, 202) < 120 && at(700, 202) < 120);
    }
}
