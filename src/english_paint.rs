//! Paint a separate English preview, leaving the source and editor untouched.
use crate::native;
use image::{GrayImage, Rgba, RgbaImage, imageops};

// Median edge samples resist isolated strokes touching the OCR rectangle.
fn backdrop(img: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Rgba<u8> {
    let mut samples = Vec::new();
    for i in (0..w).step_by((w / 64).max(1) as usize) {
        samples.push(img[(x + i, y)]);
        samples.push(img[(x + i, y + h - 1)]);
    }
    for j in (0..h).step_by((h / 64).max(1) as usize) {
        samples.push(img[(x, y + j)]);
        samples.push(img[(x + w - 1, y + j)]);
    }
    let mid = samples.len() / 2;
    let mut bg = Rgba([255; 4]);
    for c in 0..3 {
        samples.select_nth_unstable_by_key(mid, |p| p[c]);
        bg[c] = samples[mid][c];
    }
    bg
}

// The detector sometimes cuts through strokes. Grow each side only while its
// edge still intersects ink. Stop at the first clear row/column, a neighboring
// word, or the image boundary. This also gives us clean background samples.
pub fn cover_ink(
    img: &RgbaImage,
    region: &mut crate::ocr::TextRegion,
    others: &[crate::ocr::TextRegion],
) {
    let (x, y, w, h, _) = *region;
    let pad = (h / 5 + 1).clamp(2, 10);
    let (mut x0, mut y0, mut x1, mut y1) = (x, y, x + w, y + h);
    let (mut left, mut top, mut right, mut bottom) = (
        x.saturating_sub(pad),
        y.saturating_sub(pad),
        (x1 + pad).min(img.width()),
        (y1 + pad).min(img.height()),
    );
    for &(a, b, u, v, _) in others {
        if a < right && a + u > left {
            if b + v <= y {
                top = top.max(b + v);
            }
            if b >= y + h {
                bottom = bottom.min(b);
            }
        }
        if b < bottom && b + v > top {
            if a + u <= x {
                left = left.max(a + u);
            }
            if a >= x + w {
                right = right.min(a);
            }
        }
    }
    let paper = backdrop(img, left, top, right - left, bottom - top);
    let mark = |a, b| (0..3).any(|c| img[(a, b)][c].abs_diff(paper[c]) > 14);
    let row = |b| (x..x + w).any(|a| mark(a, b));
    while y0 > top && row(y0) {
        y0 -= 1;
    }
    while y1 < bottom && row(y1 - 1) {
        y1 += 1;
    }
    let col = |a| (y0..y1).any(|b| mark(a, b));
    while x0 > left && col(x0) {
        x0 -= 1;
    }
    while x1 < right && col(x1 - 1) {
        x1 += 1;
    }
    (region.0, region.1, region.2, region.3) = (x0, y0, x1 - x0, y1 - y0);
}

fn ink(bg: Rgba<u8>) -> [u8; 4] {
    let linear = |c: u8| {
        let v = f32::from(c) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(bg[0]) + 0.7152 * linear(bg[1]) + 0.0722 * linear(bg[2]);
    if luminance > 0.179 {
        [0, 0, 0, 255]
    } else {
        [255; 4]
    }
}

// GDI measures the full line height including empty space above and below
// the letters. OCR boxes often hug the ink, especially on small UI labels.
fn trim_ink(mask: &GrayImage, max_height: u32) -> Option<GrayImage> {
    let (mut x0, mut y0, mut x1, mut y1) = (mask.width(), mask.height(), 0, 0);
    for (x, y, pixel) in mask.enumerate_pixels() {
        if pixel[0] != 0 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x + 1);
            y1 = y1.max(y + 1);
        }
    }
    if y1 <= y0 || y1 - y0 > max_height {
        return None;
    }
    Some(imageops::crop_imm(mask, x0, y0, x1 - x0, y1 - y0).to_image())
}

// Prefer a normal fit. Allow more horizontal compression only when even
// the minimum font size would otherwise leave the Chinese text in place.
fn fit(text: &str, w: u32, h: u32) -> Result<Option<GrayImage>, String> {
    for wrap in [w + w / 4, w + w / 2] {
        let (mut lo, mut hi) = (7, h.min(160) as i32);
        let mut best = None;
        while lo <= hi {
            let size = (lo + hi) / 2;
            let mask = match native::text_mask(text, size, wrap, h + size as u32) {
                Ok(mask) => trim_ink(&mask, h),
                Err(e) if e.starts_with("Text does not fit") => None,
                Err(e) => return Err(e),
            };
            if let Some(mask) = mask {
                best = Some(mask);
                lo = size + 1;
            } else {
                hi = size - 1;
            }
        }
        if let Some(mask) = best {
            return Ok(Some(if mask.width() <= w {
                mask
            } else {
                imageops::resize(&mask, w, mask.height(), imageops::FilterType::Triangle)
            }));
        }
    }
    Ok(None)
}

pub fn render(
    image: &RgbaImage,
    lines: &[(u32, u32, u32, u32, String)],
) -> Result<RgbaImage, String> {
    let mut result = image.clone();
    let mut labels = Vec::new();
    for &(x, y, width, height, ref text) in lines {
        let w = width.min(image.width().saturating_sub(x));
        let h = height.min(image.height().saturating_sub(y));
        let text = text.trim();
        if w < 5 || h < 8 || text.is_empty() {
            continue;
        }
        let Some(mask) = fit(text, w, h)? else {
            continue;
        };
        let bg = backdrop(image, x, y, w, h);
        for j in y..y + h {
            for i in x..x + w {
                result[(i, j)] = bg;
            }
        }
        let left = x + (w - mask.width()) / 2;
        let top = y + (h - mask.height()) / 2;
        labels.push((mask, (left as i32, top as i32), ink(bg)));
    }
    if labels.is_empty() {
        return Err("No translation fits this image. Try capturing at a larger zoom.".into());
    }
    // Adjacent boxes can overlap by a few pixels. Finish erasing before
    // adding any letters so a later background never cuts off a glyph.
    for (mask, origin, color) in labels {
        native::paint_mask(&mut result, &mask, origin, color);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_chinese_labels_fit_without_painting_neighbors() {
        let ok = fit("OK", 16, 8).unwrap().unwrap();
        assert!(ok.width() <= 16 && ok.height() <= 8);
        for size in [12, 16, 20] {
            let mut image = native::text_card("\u{8bbe}\u{7f6e}", size).unwrap();
            let (mut l, mut t, mut r, mut b) = (image.width(), image.height(), 0, 0);
            for (x, y, p) in image.enumerate_pixels() {
                if p[0] != 255 {
                    l = l.min(x);
                    t = t.min(y);
                    r = r.max(x + 1);
                    b = b.max(y + 1);
                }
            }
            for y in t..b {
                image[(r, y)] = Rgba([20, 50, 160, 255]);
            }
            let before = image.clone();
            let out = render(&image, &[(l, t, r - l, b - t, "Settings".into())]).unwrap();
            assert_eq!(before, image);
            assert_ne!(before, out);
            assert!(
                out.enumerate_pixels()
                    .any(|(x, y, p)| { (l..r).contains(&x) && (t..b).contains(&y) && p[0] < 128 })
            );
            for (x, y, p) in out.enumerate_pixels() {
                if !(l..r).contains(&x) || !(t..b).contains(&y) {
                    assert_eq!(*p, before[(x, y)]);
                }
            }
        }
    }

    #[test]
    fn preserves_original_and_exterior_on_light_and_dark_screens() {
        for level in [20, 240] {
            let bg = Rgba([level, level, level, 255]);
            let mut source = RgbaImage::from_pixel(180, 80, bg);
            for y in 20..54 {
                source[(15, y)] = Rgba([255, 0, 0, 255]);
            }
            let before = source.clone();
            let out = render(&source, &[(10, 20, 152, 34, "Welcome".into())]).unwrap();
            assert_eq!(source, before);
            assert_eq!(source.dimensions(), out.dimensions());
            assert!(out.pixels().any(|p| p[0].abs_diff(level) > 140));
            for (x, y, p) in out.enumerate_pixels() {
                if !(10..162).contains(&x) || !(20..54).contains(&y) {
                    assert_eq!(*p, source[(x, y)]);
                }
                assert_eq!(p[0], p[1]);
            }
        }
    }

    #[test]
    fn wraps_long_english_and_ignores_unusable_regions() {
        let source = RgbaImage::from_pixel(170, 90, Rgba([255; 4]));
        let tiny = (0, 0, 2, 2, "No".into());
        let outside = (u32::MAX, 0, 90, 48, "No".into());
        let long = (0, 0, 25, 10, "W".repeat(500));
        assert!(render(&source, &[tiny.clone(), outside.clone(), long.clone()]).is_err());
        let label = (
            10,
            10,
            u32::MAX,
            72,
            "Please enter your account information".into(),
        );
        let out = render(&source, &[tiny, outside, long, label]).unwrap();
        for row in [10..46, 46..82] {
            assert!(
                out.enumerate_pixels()
                    .any(|(_, y, p)| row.contains(&y) && p[0] < 120)
            );
        }
        assert_eq!(out[(0, 0)], source[(0, 0)]);
    }
}
