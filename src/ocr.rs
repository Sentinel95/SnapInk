use image::{RgbaImage, imageops};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
};

#[link(name = "runtimeobject")]
unsafe extern "system" {
    fn RoInitialize(kind: u32) -> i32;
    fn RoUninitialize();
}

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

// Run on a separate MTA thread so waiting for the OS never blocks the editor.
#[cfg(test)]
pub fn recognize(image: RgbaImage) -> Result<String, String> {
    recognize_in(image, Tag::default())
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Tag([u8; 32]);
impl From<String> for Tag {
    fn from(value: String) -> Self {
        let mut tag = Tag::default();
        // Migrate old optional recognizers without losing other preferences.
        if value.len() <= 32 && value.is_ascii() && !value.starts_with("pack:") {
            tag.0[..value.len()].copy_from_slice(value.as_bytes())
        }
        tag
    }
}
impl From<Tag> for String {
    fn from(tag: Tag) -> String {
        tag.as_str().into()
    }
}
impl Tag {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0)
            .unwrap_or_default()
            .trim_end_matches('\0')
    }
    pub fn label(&self) -> String {
        languages()
            .iter()
            .find(|(id, _)| id == self)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| format!("{} (unavailable)", self.as_str()))
    }
}

#[test]
fn old_pack_choices_revert_to_auto() {
    for value in ["pack:ja", "pack:latin"] {
        let saved = serde_json::to_string(value).unwrap();
        let tag: Tag = serde_json::from_str(&saved).unwrap();
        assert_eq!(tag, Tag::default());
        assert_eq!(serde_json::to_string(&tag).unwrap(), r#""""#);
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

pub fn language_id(tag: Tag) -> usize {
    base_languages()
        .iter()
        .position(|v| v.0 == tag)
        .unwrap_or(usize::MAX)
}
pub fn language_by_id(id: usize) -> Option<Tag> {
    base_languages().get(id).map(|v| v.0)
}
pub fn languages() -> Vec<(Tag, String)> {
    base_languages().to_vec()
}
fn base_languages() -> &'static [(Tag, String)] {
    static LIST: std::sync::OnceLock<Vec<(Tag, String)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let mut all = vec![
            (Tag::default(), "Auto".to_owned()),
            (
                Tag::from("zh-Hans-local".to_owned()),
                "Chinese (built in)".to_owned(),
            ),
            (
                Tag::from("windows".to_owned()),
                "Windows default".to_owned(),
            ),
        ];
        let installed = on_mta(|| {
            let languages = OcrEngine::AvailableRecognizerLanguages().map_err(|e| e.to_string())?;
            let mut result = Vec::new();
            for i in 0..languages.Size().map_err(|e| e.to_string())? {
                let Ok(lang) = languages.GetAt(i) else {
                    continue;
                };
                let Ok(code) = lang.LanguageTag() else {
                    continue;
                };
                let tag = Tag::from(code.to_string());
                if tag != Tag::default() {
                    let label = lang
                        .DisplayName()
                        .map(|n| format!("{n} ({code})"))
                        .unwrap_or_else(|_| code.to_string());
                    result.push((tag, label));
                }
            }
            result.sort_by(|a, b| a.1.cmp(&b.1));
            Ok(result)
        });
        all.extend(installed.unwrap_or_default());
        all
    })
}
pub fn recognize_in(image: RgbaImage, language: Tag) -> Result<String, String> {
    on_mta(move || recognize_inner(image, language))
}

fn on_mta<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    // Keep WinRT and the cached inference sessions in one apartment. Running
    // jobs serially also prevents simultaneous editor and hotkey model loads.
    type Job = Box<dyn FnOnce() + Send>;
    use std::sync::{OnceLock, mpsc};
    static WORKER: OnceLock<Result<mpsc::Sender<Job>, String>> = OnceLock::new();
    let worker = WORKER
        .get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            let (init, ready) = mpsc::channel();
            std::thread::Builder::new()
                .name("SnapInk OCR".into())
                .spawn(move || {
                    if unsafe { RoInitialize(1) } < 0 {
                        return;
                    }
                    let _ = init.send(());
                    while let Ok(job) = rx.recv() {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                        while let Ok(next) = rx.recv_timeout(std::time::Duration::from_secs(5)) {
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(next));
                        }
                        chinese::release_models();
                    }
                    unsafe {
                        RoUninitialize();
                    }
                })
                .map_err(|e| e.to_string())?;
            ready
                .recv()
                .map_err(|_| "Could not initialize Windows OCR.".to_string())?;
            Ok(tx)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let (send, recv) = mpsc::channel();
    worker
        .send(Box::new(move || {
            let _ = send.send(task());
        }))
        .map_err(|_| "OCR worker unavailable.".to_string())?;
    recv.recv().map_err(|_| "OCR task stopped.".to_string())?
}
fn recognize_inner(image: RgbaImage, language: Tag) -> Result<String, String> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return Err("Empty image.".into());
    }
    if language.as_str() == "zh-Hans-local" {
        return chinese::Page::detect(&image)?.chinese().map(|r| r.text);
    }
    if language == Tag::default()
        && let Ok(page) = chinese::Page::detect(&image)
        && let Ok(ch) = page.chinese()
        && ch.han
    {
        return Ok(ch.text);
    }
    windows_read(image, language)
}
fn windows_result(
    mut image: RgbaImage,
    language: Tag,
) -> Result<(windows::Media::Ocr::OcrResult, u32, u32), String> {
    let err = |e: windows::core::Error| format!("Windows OCR failed. {e}");
    let (w, h) = image.dimensions();
    let engine = if language == Tag::default() || language.as_str() == "windows" {
        OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| {
                let langs = OcrEngine::AvailableRecognizerLanguages()?;
                OcrEngine::TryCreateFromLanguage(&langs.GetAt(0)?)
            })
            .map_err(|_| {
                "Windows OCR is unavailable. Try the built-in Chinese recognizer.".to_owned()
            })?
    } else {
        let lang = windows::Globalization::Language::CreateLanguage(&windows::core::HSTRING::from(
            language.as_str(),
        ))
        .map_err(err)?;
        OcrEngine::TryCreateFromLanguage(&lang).map_err(|_| {
            format!(
                "Windows OCR is unavailable for {}. Choose another language in Settings.",
                language.as_str()
            )
        })?
    };
    let limit = OcrEngine::MaxImageDimension().map_err(err)?;

    let factor = (limit as f64 / w.max(h) as f64).min(if w.max(h) <= 1800 { 2.0 } else { 1.0 });
    if factor != 1.0 {
        image = imageops::resize(
            &image,
            ((w as f64 * factor) as u32).max(1),
            ((h as f64 * factor) as u32).max(1),
            imageops::FilterType::Triangle,
        );
    }
    let (w, h) = image.dimensions();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(image.as_raw()).map_err(err)?;
    drop(image);
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)
            .map_err(err)?;
    drop(buffer);
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(err)?
        .join()
        .map_err(err)?;
    Ok((result, w, h))
}

fn windows_read(image: RgbaImage, language: Tag) -> Result<String, String> {
    let err = |e: windows::core::Error| format!("Windows OCR failed. {e}");
    let (result, _, _) = windows_result(image, language)?;
    let lines = result.Lines().map_err(err)?;
    let mut text = Vec::new();
    for i in 0..lines.Size().map_err(err)? {
        text.push(
            lines
                .GetAt(i)
                .map_err(err)?
                .Text()
                .map_err(err)?
                .to_string(),
        );
    }
    let output = text.join("\r\n");
    if output.trim().is_empty() {
        Err("No text found. Try cropping closer to the text.".into())
    } else {
        Ok(output)
    }
}

/// Dashboard coordinates are in original pixels: x, y, width, height, text.
pub type TextRegion = (u32, u32, u32, u32, String);

pub fn regions(image: RgbaImage) -> Result<Vec<TextRegion>, String> {
    on_mta(move || {
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 {
            return Err("Empty image.".into());
        }
        let mut found = chinese::Page::detect(&image)
            .ok()
            .and_then(|p| p.han_regions((w, h)).ok())
            .unwrap_or_default();
        // Release WinML before the Windows pass and offline language model.
        chinese::release_models();
        match windows_regions(image, &found, Tag::default()) {
            Ok(other) => found.extend(other),
            Err(error) if found.is_empty() => return Err(error),
            Err(_) => {}
        }
        if found.is_empty() {
            return Err("No readable text found in this image.".into());
        }
        found.sort_by_key(|r| (r.1 + r.3 / 2, r.0));
        Ok(found)
    })
}

pub(crate) fn tagged_regions(image: RgbaImage, tag: Tag) -> Result<Vec<TextRegion>, String> {
    if tag == Tag::default() {
        return regions(image);
    }
    on_mta(move || {
        if tag.as_str() == "zh-Hans-local" {
            let result = chinese::Page::detect(&image).and_then(|page| {
                page.han_regions(image.dimensions())
                    .map_err(|e| format!("Chinese OCR failed. {e}"))
            });
            chinese::release_models();
            return result;
        }
        // An explicitly requested recognizer owns the whole image. Otherwise
        // Chinese OCR can claim Japanese kanji before Windows reads the line.
        chinese::release_models();
        windows_regions(image, &[], tag)
    })
}
fn windows_regions(
    image: RgbaImage,
    han: &[TextRegion],
    tag: Tag,
) -> Result<Vec<TextRegion>, String> {
    let (w, h) = image.dimensions();
    let (result, scaled_w, scaled_h) = windows_result(image, tag)?;
    let sx = w as f32 / scaled_w as f32;
    let sy = h as f32 / scaled_h as f32;
    let err = |e: windows::core::Error| format!("Windows OCR failed. {e}");
    let lines = result.Lines().map_err(err)?;
    let mut output = Vec::new();
    for i in 0..lines.Size().map_err(err)? {
        let words = lines.GetAt(i).map_err(err)?.Words().map_err(err)?;
        let mut run: Option<TextRegion> = None;
        for j in 0..words.Size().map_err(err)? {
            let word = words.GetAt(j).map_err(err)?;
            let r = word.BoundingRect().map_err(err)?;
            let x = (r.X * sx).floor() as u32;
            let y = (r.Y * sy).floor() as u32;
            let right = (((r.X + r.Width) * sx).ceil() as u32).min(w);
            let bottom = (((r.Y + r.Height) * sy).ceil() as u32).min(h);
            if right <= x || bottom <= y {
                continue;
            }
            // The Windows default recognizer can misread Chinese glyphs as
            // Latin text. Keep the local model's result for that area only.
            if han.iter().any(|&(a, b, width, height, _)| {
                x < a + width && y < b + height && right > a && bottom > b
            }) {
                output.extend(run.take());
                continue;
            }
            let text = word.Text().map_err(err)?.to_string();
            if text.trim().is_empty() {
                continue;
            }
            // Do not cover a large blank gap between separate UI controls.
            if let Some((a, b, width, height, label)) = &mut run {
                let gap = x.saturating_sub(*a + *width).max(a.saturating_sub(right));
                if gap <= (*height).max(bottom - y) * 2 {
                    let left = x.min(*a);
                    let top = y.min(*b);
                    *width = right.max(*a + *width) - left;
                    *height = bottom.max(*b + *height) - top;
                    *a = left;
                    *b = top;
                    label.push(' ');
                    label.push_str(&text);
                    continue;
                }
            }
            output.extend(run.replace((x, y, right - x, bottom - y, text)));
        }
        output.extend(run);
    }
    Ok(output)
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
fn ocr_from_sta_caller() {
    std::thread::spawn(|| {
        assert!(unsafe { RoInitialize(0) } >= 0);
        let mut img = image::RgbaImage::from_pixel(700, 100, image::Rgba([255; 4]));
        crate::native::label(&mut img, (12, 10), "SnapInk 4827", 42, [0, 0, 0, 255]).unwrap();
        let result = recognize(img);
        unsafe { RoUninitialize() };
        assert!(result.unwrap().contains("4827"));
    })
    .join()
    .unwrap();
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

#[path = "chinese.rs"]
mod chinese;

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
