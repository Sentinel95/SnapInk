use crate::{english_paint, ocr};
use image::RgbaImage;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

type ResultImage = Result<Arc<RgbaImage>, String>;
struct Job {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<ResultImage>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
#[derive(Default)]
pub struct Preview {
    pub target: usize,
    pub id: Option<u64>,
    job: Option<Job>,
    pub image: Option<Arc<RgbaImage>>,
    pub showing: bool,
}
impl Preview {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn begin(
        &mut self,
        id: u64,
        image: Arc<RgbaImage>,
        options: Option<(ocr::Tag, usize)>,
    ) -> Result<(), String> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("Offline preview".into())
            .spawn(move || {
                let result = if options.is_none() && !crate::offline::installed() {
                    // Keep the lightweight Chinese dictionary for source-only builds.
                    process(&image, &cancelled)
                } else {
                    let (source, target) = options.unwrap_or_default();
                    crate::offline::translate(&image, source, target, &cancelled)
                };
                let _ = tx.send(result);
            })
            .map_err(|_| "Unable to start translation.".to_owned())?;
        *self = Self {
            target: options.unwrap_or_default().1,
            id: Some(id),
            job: Some(Job { stop, rx }),
            ..Default::default()
        };
        Ok(())
    }
    pub fn poll(&mut self, id: u64) -> Option<String> {
        if self.id != Some(id) {
            *self = Self::default();
            return None;
        }
        let result = match self.job.as_ref()?.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("Translation stopped. Try again.".into()),
        };
        self.job = None;
        Some(match result {
            Ok(image) => {
                self.image = Some(image);
                self.showing = true;
                "Translation ready. Original unchanged.".into()
            }
            Err(e) => e,
        })
    }
}

fn process(image: &RgbaImage, cancelled: &AtomicBool) -> ResultImage {
    let check = || {
        if cancelled.load(Ordering::Acquire) {
            Err("Cancelled")
        } else {
            Ok(())
        }
    };
    check()?;
    let mut changes = Vec::new();
    let boxes = ocr::regions(image.clone())?;
    for source in &boxes {
        check()?;
        let english = crate::zh_local::translate(&source.4);
        if !source.4.trim().eq_ignore_ascii_case(english.trim()) {
            let mut region = (source.0, source.1, source.2, source.3, english);
            english_paint::cover_ink(image, &mut region, &boxes);
            changes.push(region);
        }
    }
    if changes.is_empty() {
        return Err("No Chinese text could be translated in this capture.".into());
    }
    check()?;
    english_paint::render(image, &changes).map(Arc::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese_dashboard_lines_render_locally_without_changing_neighbors() {
        for (background, ink) in [
            ([248, 249, 251, 255], [20, 24, 30, 255]),
            ([31, 34, 42, 255], [245, 245, 245, 255]),
        ] {
            let mut input = RgbaImage::from_pixel(540, 300, image::Rgba(background));
            for (y, label) in [
                (18, "网络连接失败"),
                (94, "请检查网络设置"),
                (170, "重新尝试"),
                (240, "SnapInk 4827"),
            ] {
                crate::native::label(&mut input, (32, y), label, 34, ink).unwrap();
            }
            for x in 0..540 {
                for y in 0..6 {
                    input[(x, y)] = image::Rgba([48, 100, 210, 255]);
                }
            }
            let before = input.clone();
            let boxes = ocr::regions(input.clone()).unwrap();
            let words: Vec<_> = boxes
                .iter()
                .map(|r| crate::zh_local::translate(&r.4))
                .collect();
            // Text detection may cut a few pixels off the original glyphs.
            // Verify that every stroke is covered before the overlay is drawn.
            let mut covers = boxes.clone();
            for r in &mut covers {
                english_paint::cover_ink(&input, r, &boxes);
            }
            for (x, y, p) in input.enumerate_pixels() {
                if (7..230).contains(&y) && p[0].abs_diff(background[0]) > 14 {
                    assert!(
                        covers
                            .iter()
                            .any(|r| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3),
                        "Uncovered stroke at {x},{y}"
                    );
                }
            }
            for expected in [
                "Network connection failed",
                "Check your network settings",
                "Try again",
            ] {
                assert!(
                    words.iter().any(|s| s == expected),
                    "{expected} missing from {words:?} (OCR {boxes:?})"
                );
            }
            let output = process(&input, &AtomicBool::new(false)).unwrap();
            assert_eq!(input, before);
            assert_eq!(input.dimensions(), output.dimensions());
            for (x, y, p) in input.enumerate_pixels() {
                if y >= 230 || x > 400 || y < 7 {
                    assert_eq!(output[(x, y)], *p, "{x},{y}");
                }
            }
            for y in [18, 94, 170] {
                assert!(
                    (y..y + 45).any(|row| (30..300).any(|x| input[(x, row)] != output[(x, row)]))
                );
            }
            if std::env::var_os("SNAPINK_QA_IMAGE").is_some() {
                let mut pair = RgbaImage::new(1080, 300);
                image::imageops::replace(&mut pair, &input, 0, 0);
                image::imageops::replace(&mut pair, output.as_ref(), 540, 0);
                pair.save(format!("target/zh-preview-{}.png", background[0]))
                    .unwrap();
            }
        }
    }
    #[test]
    fn common_chat_sentence_reaches_the_rendered_image() {
        let mut card = RgbaImage::from_pixel(660, 120, image::Rgba([255; 4]));
        crate::native::label(&mut card, (36, 24), "我喜欢喝咖啡", 46, [0, 0, 0, 255]).unwrap();
        let actual = process(&card, &AtomicBool::new(false)).unwrap();
        // Read the rendered Latin pixels back using the Windows English recognizer.
        if let Some((tag, _)) = ocr::languages()
            .iter()
            .find(|(id, _)| id.as_str().starts_with("en-"))
        {
            let text = ocr::recognize_in((*actual).clone(), *tag).unwrap();
            assert_eq!(
                text.trim().to_lowercase(),
                "i like to drink coffee",
                "{text}"
            );
        } else {
            assert_ne!(&*actual, &card);
        }
    }
    #[test]
    fn failed_translation_and_unchanged_text_preserve_source() {
        let image = crate::native::text_card("Test capture 4827", 38).unwrap();
        let before = image.clone();
        assert!(process(&image, &AtomicBool::new(true)).is_err());
        assert!(process(&image, &AtomicBool::new(false)).is_err());
        assert_eq!(image, before);
    }
    #[test]
    fn switching_captures_discards_late_results() {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let mut preview = Preview {
            id: Some(3),
            job: Some(Job {
                stop: stop.clone(),
                rx,
            }),
            ..Default::default()
        };
        tx.send(Ok(Arc::new(RgbaImage::new(12, 12)))).unwrap();
        preview.poll(4);
        assert!(stop.load(Ordering::Acquire));
        assert!(preview.image.is_none() && !preview.showing && !preview.busy());
    }
}
