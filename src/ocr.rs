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

include!("ocr_tag.rs");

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

#[path = "chinese.rs"]
mod chinese;

#[cfg(test)]
include!("ocr_tests.rs");
