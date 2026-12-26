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

// Run on a separate MTA thread so waiting for the OS never blocks the editor.
pub fn recognize(mut image: RgbaImage) -> Result<String, String> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    if unsafe { RoInitialize(1) } < 0 {
        return Err("Could not initialize Windows OCR.".into());
    }
    let _apartment = Apartment;
    let err = |e: windows::core::Error| format!("Windows OCR failed. {e}");
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            let langs = OcrEngine::AvailableRecognizerLanguages()?;
            OcrEngine::TryCreateFromLanguage(&langs.GetAt(0)?)
        })
        .map_err(|_| {
            "No OCR language is available. Install a Windows OCR language pack in Settings."
                .to_owned()
        })?;
    let limit = OcrEngine::MaxImageDimension().map_err(err)?;
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return Err("Empty image.".into());
    }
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
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)
            .map_err(err)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(err)?
        .join()
        .map_err(err)?;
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
