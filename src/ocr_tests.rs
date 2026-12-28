#[test]
#[ignore = "Run separately with the offline model for working-set measurements"]
fn ocr_memory_cycle() {
    let card = crate::native::text_card("早上好", 48).unwrap();
    for i in 0..3 {
        let mut img = RgbaImage::from_pixel(2560, 1440, image::Rgba([255; 4]));
        imageops::replace(&mut img, &card, 160, 160);
        let start = std::time::Instant::now();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let output = crate::offline::translate(&img, Tag::default(), 0, &cancel).unwrap();
        assert_ne!(&img, output.as_ref());
        println!("pass {i}: {:?}", start.elapsed());
        if i == 1 {
            std::thread::sleep(std::time::Duration::from_secs(7));
        }
    }
}

#[test]
fn chinese_screenshot_cases() {
    let mut failures = Vec::new();
    for (label, text, size, fg, bg, tight, large) in [
        ("tight", "中文测试", 16, 0, 255, true, false),
        ("light gray", "你好世界", 16, 148, 210, false, false),
        ("dark gray", "中文测试", 14, 122, 61, false, false),
        ("small UI", "简体中文", 12, 240, 35, true, false),
        ("large capture", "中文测试", 16, 238, 35, false, true),
        ("single", "中", 28, 32, 220, false, false),
        ("two lines", "你好世界\n中文测试", 17, 225, 35, true, false),
        ("low contrast", "中文测试", 18, 160, 190, false, false),
    ] {
        let mut card = crate::native::text_card(text, size).unwrap();
        if tight {
            let (mut x0, mut y0, mut x1, mut y1) = (card.width(), card.height(), 0, 0);
            for (x, y, p) in card.enumerate_pixels() {
                if p[0] < 235 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
            card = imageops::crop_imm(&card, x0, y0, x1 - x0, y1 - y0).to_image();
        }
        for p in card.pixels_mut() {
            let v = (fg + (bg - fg) * i32::from(p[0]) / 255) as u8;
            p.0 = [v, v, v, 255];
        }
        if large {
            let mut desktop =
                RgbaImage::from_pixel(2560, 1440, image::Rgba([bg as u8, bg as u8, bg as u8, 255]));
            imageops::replace(&mut desktop, &card, 501, 667);
            card = desktop;
        }
        let dims = card.dimensions();
        for tag in [Tag::from("zh-Hans-local".to_owned()), Tag::default()] {
            let r = recognize_in(card.clone(), tag);
            println!(
                "{label} {dims:?} {} -> {:?}",
                tag.as_str(),
                r.as_ref().map(|s| s.escape_default().to_string())
            );
            if r.unwrap_or_default().replace('\r', "") != text {
                failures.push((label, tag.as_str().to_owned()))
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn regions_keep_mixed_lines_separate() {
    let chinese = "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}";
    let mut image = RgbaImage::from_pixel(640, 220, image::Rgba([255; 4]));
    for (y, text) in [(20, chinese), (130, "Test capture 4827")] {
        crate::native::label(&mut image, (92, y), text, 35, [0, 0, 0, 255]).unwrap();
    }
    let hits = regions(image).unwrap();
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert_eq!(hits[0].4, chinese);
    assert_eq!(hits[1].4, "Test capture 4827");
    assert!(hits[0].1 + hits[0].3 < hits[1].1);
}

#[test]
fn regions_restore_source_coordinates() {
    let chinese = "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}";
    for (text, size) in [(chinese, 24), ("Test capture 4827", 34)] {
        let mut image = RgbaImage::from_pixel(520, 94, image::Rgba([255; 4]));
        crate::native::label(&mut image, (109, 21), text, size, [0, 0, 0, 255]).unwrap();
        let mut ink = (520, 94, 0, 0);
        for (x, y, p) in image.enumerate_pixels() {
            if p[0] < 128 {
                ink = (ink.0.min(x), ink.1.min(y), ink.2.max(x), ink.3.max(y));
            }
        }
        let hits = regions(image).unwrap();
        let &(x, y, width, height, _) = hits
            .iter()
            .find(|hit| hit.4 == text)
            .unwrap_or_else(|| panic!("Missing {text}: {hits:?}"));
        assert!(x + width <= 520 && y + height <= 94);
        assert!(
            x.abs_diff(ink.0) < 10 && y.abs_diff(ink.1) < 10,
            "{hits:?} vs {ink:?}"
        );
        assert!(
            (x + width).abs_diff(ink.2) < 10 && (y + height).abs_diff(ink.3) < 10,
            "{hits:?} vs {ink:?}"
        );
    }
    assert!(regions(RgbaImage::new(400, 90)).is_err());
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_rendered_text_offline() {
        let mut img = image::RgbaImage::from_pixel(820, 150, image::Rgba([255; 4]));
        crate::native::label(
            &mut img,
            (20, 12),
            "Offline capture 4827",
            54,
            [15, 15, 15, 255],
        )
        .unwrap();
        let text = super::recognize(img).unwrap();
        println!("Local OCR returned {text:?}");
        assert!(text.contains("4827") && text.to_lowercase().contains("capture"));
    }
}

#[test]
fn installed_ocr_languages() {
    let installed = languages();
    println!("{installed:?}");
    let english = installed
        .iter()
        .find(|(tag, _)| tag.as_str().starts_with("en"))
        .unwrap()
        .0;
    let img = crate::native::text_card("SnapInk 4827", 48).unwrap();
    assert!(recognize_in(img, english).unwrap().contains("4827"));
    assert_eq!(
        serde_json::from_str::<Tag>(&serde_json::to_string(&english).unwrap()).unwrap(),
        english
    );
}

#[test]
fn chinese_without_windows_pack() {
    for (size, text) in [
        (48, "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}"),
        (
            26,
            "\u{4f60}\u{597d}\u{4e16}\u{754c}\n\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}",
        ),
        (20, "Hello \u{4e2d}\u{6587} 4827"),
    ] {
        let card = crate::native::text_card(text, size).unwrap();
        for tag in [Tag::default(), Tag::from("zh-Hans-local".to_owned())] {
            let result = recognize_in(card.clone(), tag).unwrap();
            println!("{text:?} -> {result:?}");
            assert_eq!(
                result.split_whitespace().collect::<String>(),
                text.split_whitespace().collect::<String>()
            );
        }
    }
}

#[test]
fn repeated_small_dark_chinese_ocr() {
    let expected = "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}";
    for size in [18, 26, 36, 18] {
        let mut img = crate::native::text_card(expected, size).unwrap();
        imageops::invert(&mut img);
        for p in img.pixels_mut() {
            p[3] = 255;
        }
        let text = recognize(img).unwrap();
        assert_eq!(text, expected);
    }
}
