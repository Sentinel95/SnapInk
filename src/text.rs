pub fn text_card(text: &str, size: i32) -> Result<RgbaImage, String> {
    let mask = make_mask(text, size, 1400, (8000, 8000))?;
    let mut img = RgbaImage::from_pixel(
        mask.width().max(10) + 64,
        mask.height().max(size as u32) + 64,
        image::Rgba([255; 4]),
    );
    paint_mask(&mut img, &mask, (32, 32), [0, 0, 0, 255]);
    Ok(img)
}

pub fn paint_mask(
    img: &mut RgbaImage,
    mask: &image::GrayImage,
    (left, top): (i32, i32),
    color: [u8; 4],
) {
    let x0 = (-left).max(0) as u32;
    let y0 = (-top).max(0) as u32;
    let x1 = mask.width().min((img.width() as i32 - left).max(0) as u32);
    let y1 = mask.height().min((img.height() as i32 - top).max(0) as u32);
    for y in y0..y1 {
        for x in x0..x1 {
            let alpha = mask[(x, y)][0] as u32;
            if alpha == 0 {
                continue;
            }
            let pixel = img.get_pixel_mut((left + x as i32) as u32, (top + y as i32) as u32);
            for (v, c) in pixel.0.iter_mut().zip(color) {
                *v = ((*v as u32 * (255 - alpha) + c as u32 * alpha + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
pub fn label(
    img: &mut RgbaImage,
    at: (u32, u32),
    text: &str,
    size: i32,
    color: [u8; 4],
) -> Result<(), String> {
    let mask = text_mask(
        text,
        size,
        img.width().saturating_sub(at.0),
        img.height().saturating_sub(at.1),
    )?;
    paint_mask(img, &mask, (at.0 as i32, at.1 as i32), color);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_card_renders_the_end_of_a_long_unbroken_word() {
        // Windows can wrap the word. Verify the last glyph still contributes ink.
        let ink = |n| {
            text_card(&"W".repeat(n), 32)
                .unwrap()
                .pixels()
                .filter(|p| p[0] < 32)
                .count()
        };
        assert!(ink(70) > ink(69));
    }

    #[test]
    fn text_card_png_roundtrip() {
        let card = text_card("SnapInk & Rust\nWindows OCR", 38).unwrap();
        assert!(card.pixels().any(|p| p[0] < 32));
        let mut png = std::io::Cursor::new(Vec::new());
        card.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let decoded = image::load_from_memory(&png.into_inner())
            .unwrap()
            .into_rgba8();
        assert_eq!(card, decoded);
    }

    #[test]
    fn rejects_clipped_text() {
        let mut img = RgbaImage::from_pixel(120, 100, image::Rgba([255; 4]));
        assert!(label(&mut img, (50, 98), "Sample", 25, [0, 0, 0, 255]).is_err());
        assert!(img.pixels().all(|p| p[0] == 255));
    }
}
