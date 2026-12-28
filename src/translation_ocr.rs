//! Recognize the source text for a translated image without changing the
//! capture hotkey's OCR settings or copying anything to the clipboard.
use crate::ocr::{self, Tag, TextRegion};
use image::RgbaImage;

pub fn regions(image: &RgbaImage, source: Tag) -> Result<Vec<TextRegion>, String> {
    if image.width() == 0 || image.height() == 0 {
        return Err("Empty image.".into());
    }
    if !ocr::languages().iter().any(|(tag, _)| *tag == source) {
        return Err("Selected OCR language unavailable. Choose another source language.".into());
    }
    let mut boxes = ocr::tagged_regions(image.clone(), source)?;
    if boxes.is_empty() {
        return Err(
            "No readable text found. Try a different source language or a closer crop.".into(),
        );
    }
    for (_, _, _, _, text) in &mut boxes {
        // Windows sometimes returns one word per character. Keep real spaces
        // between Latin words and numbers in mixed labels such as "版本 2.0".
        if text.contains(' ') && text.chars().any(unspaced) {
            *text = join_characters(text);
        }
    }
    boxes.sort_by_key(|r| (r.1 + r.3 / 2, r.0));
    Ok(boxes)
}

fn unspaced(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' |
        '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '\u{ff61}'..='\u{ff9f}')
}

fn join_characters(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' ' && result.ends_with(unspaced) && chars.peek().copied().is_some_and(unspaced) {
            continue;
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native;

    #[test]
    fn keeps_spaces_in_mixed_language_labels() {
        assert_eq!(
            join_characters("版 本 2.0 Windows Update の 設 定"),
            "版本 2.0 Windows Update の設定"
        );
        assert_eq!(join_characters("안녕 하세요 123"), "안녕 하세요 123");
    }

    #[test]
    fn auto_and_explicit_sources_use_local_regions() {
        let mut image = RgbaImage::from_pixel(640, 220, image::Rgba([255; 4]));
        let zh = "中文测试";
        let en = "Test capture 4827";
        for (y, text) in [(20, zh), (130, en)] {
            native::label(&mut image, (92, y), text, 35, [0, 0, 0, 255]).unwrap();
        }
        let before = image.clone();
        let mixed = regions(&image, Tag::default()).unwrap();
        assert_eq!(mixed.len(), 2, "{mixed:?}");
        assert_eq!(mixed[0].4, zh);
        assert_eq!(mixed[1].4, en);
        assert_eq!(
            regions(&image, Tag::from("zh-Hans-local".to_owned())).unwrap(),
            mixed[..1]
        );
        if let Some((english, _)) = ocr::languages()
            .into_iter()
            .find(|(tag, _)| tag.as_str().split('-').next() == Some("en"))
        {
            let english_boxes = regions(&image, english).unwrap();
            assert!(english_boxes.iter().any(|r| r.4 == en && r.1 >= 125));
        }
        assert_eq!(image, before);
    }

    #[test]
    fn rejects_missing_recognizer_and_empty_captures() {
        let card = native::text_card("Test capture 4827", 36).unwrap();
        assert!(regions(&card, Tag::from("xx-XX".to_owned())).is_err());
        assert!(regions(&RgbaImage::new(0, 20), Tag::default()).is_err());
        assert!(
            regions(
                &RgbaImage::new(300, 60),
                Tag::from("zh-Hans-local".to_owned())
            )
            .is_err()
        );
    }
}
