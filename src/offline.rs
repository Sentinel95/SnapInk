//! One CPU worker per translation, never started by capture, clipboard or tray events.
//! Only local anonymous pipes are used. The only argument is the local model path.
use crate::{english_paint, ocr, translation_ocr};
use image::RgbaImage;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub const TARGETS: &[&str] = &[
    "English",
    "Simplified Chinese",
    "Traditional Chinese",
    "Filipino",
    "Japanese",
    "Korean",
    "Arabic",
    "Bengali",
    "Burmese",
    "Cantonese",
    "Czech",
    "Dutch",
    "French",
    "German",
    "Gujarati",
    "Hebrew",
    "Hindi",
    "Indonesian",
    "Italian",
    "Kazakh",
    "Khmer",
    "Malay",
    "Marathi",
    "Mongolian",
    "Persian",
    "Polish",
    "Portuguese",
    "Russian",
    "Spanish",
    "Tamil",
    "Telugu",
    "Thai",
    "Tibetan",
    "Turkish",
    "Ukrainian",
    "Urdu",
    "Uyghur",
    "Vietnamese",
];

const MODEL: &str = "Hy-MT2-1.8B-Q4_K_M.gguf";
#[cfg(windows)]
const WORKER: &str = "SnapInkTranslate.exe";
#[cfg(target_os = "macos")]
const WORKER: &str = "SnapInkTranslate";
const MISSING: &str = "Choose the optional Hy-MT2 pack in Dashboard > Languages first.";
const FAILED: &str = "Offline translator stopped. Check the installation and available memory.";
const INCOMPLETE: &str = "Translation incomplete. Try a shorter selection.";
static ACTIVE: Mutex<()> = Mutex::new(());

fn folder() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?;
    worker_dir(&path)
}

fn worker_dir(path: &std::path::Path) -> Option<PathBuf> {
    let root = path.parent()?;
    #[cfg(target_os = "macos")]
    if root.ends_with("Contents/MacOS") {
        return Some(root.parent()?.join("Helpers"));
    }
    #[cfg(test)]
    let root = root
        .ancestors()
        .find(|p| p.ends_with("release") || p.ends_with("debug"))
        .unwrap_or(root);
    Some(root.join("Translator"))
}

fn valid_pack(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    if !matches!(
        path.components().next(),
        Some(std::path::Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_))
    ) {
        return false;
    }
    path.is_absolute()
        && path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(MODEL))
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() == 1_133_080_448)
}

#[cfg(not(test))]
fn selection() -> Option<PathBuf> {
    crate::settings::Prefs::data_dir()
        .ok()
        .map(|p| p.join("translation-pack.txt"))
}

#[cfg(test)]
fn selection() -> Option<PathBuf> {
    None
}

fn pack_path() -> Option<PathBuf> {
    if let Some(path) = selection()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(PathBuf::from)
        .filter(|p| valid_pack(p))
    {
        return Some(path);
    }
    Some(folder()?.join("Language Packs").join(MODEL)).filter(|p| valid_pack(p))
}

pub fn installed() -> bool {
    folder().is_some_and(|dir| dir.join(WORKER).is_file()) && pack_path().is_some()
}

fn select_pack(owner: isize) -> Result<(), String> {
    let Some(path) = crate::native::choose_pack(owner)? else {
        return Ok(());
    };
    if !valid_pack(&path) {
        return Err(format!("Choose the complete {MODEL} file."));
    }
    let file = selection().ok_or(MISSING)?;
    std::fs::create_dir_all(file.parent().ok_or(MISSING)?)
        .and_then(|_| std::fs::write(file, path.to_string_lossy().as_bytes()))
        .map_err(|_| "Cannot save the translation pack location.".into())
}

pub fn pack_controls(ui: &mut eframe::egui::Ui, owner: isize) {
    let id = ui.scope_id().with("pack status");
    if installed() {
        ui.label("Hy-MT2 ready · stored in place");
    } else {
        ui.label("Optional AI translation pack (1.13 GB)");
        ui.weak("Download it manually to any drive. Select the file here to use it without making a copy.");
    }
    ui.horizontal_wrapped(|ui|{
        if ui.button("Select pack...").clicked(){
            let msg=select_pack(owner).err().unwrap_or_default();
            ui.data_mut(|d|d.insert_temp(id,msg));
        }
        if ui.button("Copy download link").clicked(){
            ui.ctx().copy_text("https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF/resolve/main/Hy-MT2-1.8B-Q4_K_M.gguf?download=true".into());
            ui.data_mut(|d|d.insert_temp(id,"Link copied".to_string()));
        }
    });
    if let Some(msg) = ui
        .data(|d| d.get_temp::<String>(id))
        .filter(|s| !s.is_empty())
    {
        ui.label(msg);
    }
}

fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Translation cancelled".into())
    } else {
        Ok(())
    }
}

struct Worker {
    child: Child,
    responses: mpsc::Receiver<String>,
    _lock: std::sync::MutexGuard<'static, ()>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.child.stdin.take();
        // Also interrupts inference on cancellation, closed preview, or timeout.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_reply(mut reader: impl Read) -> Option<String> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix).ok()?;
    let n = u32::from_le_bytes(prefix) as usize;
    if n > 16384 {
        return None;
    }
    let mut bytes = vec![0; n];
    reader.read_exact(&mut bytes).ok()?;
    let reply = String::from_utf8(bytes).ok()?;
    (!reply.contains('\0')).then(|| reply.trim().to_owned())
}

impl Worker {
    fn start(cancel: &AtomicBool) -> Result<Self, String> {
        check(cancel)?;
        let dir = folder().ok_or(MISSING)?;
        if !installed() {
            return Err(MISSING.into());
        }
        // Limit memory and CPU even if both UI panels request translation.
        let lock = loop {
            check(cancel)?;
            match ACTIVE.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(Duration::from_millis(30))
                }
                Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
            }
        };
        let mut cmd = Command::new(dir.join(WORKER));
        #[cfg(windows)]
        cmd.creation_flags(0x08000000 | 0x00004000); // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
        let mut child = cmd
            .arg(pack_path().ok_or(MISSING)?)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("OMP_NUM_THREADS", "4")
            .env_remove("GGML_BACKEND_PATH")
            .spawn()
            .map_err(|_| FAILED)?;
        let (tx, responses) = mpsc::sync_channel(1);
        let mut output = child.stdout.take().unwrap();
        let worker = Self {
            child,
            responses,
            _lock: lock,
        };
        std::thread::Builder::new()
            .name("Translation pipe".into())
            .spawn(move || {
                while let Some(reply) = read_reply(&mut output) {
                    if tx.send(reply).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| FAILED)?;
        Ok(worker)
    }

    fn ask(&mut self, prompt: &str, cancel: &AtomicBool) -> Result<String, String> {
        check(cancel)?;
        if prompt.len() > 16384 {
            return Err(INCOMPLETE.into());
        }
        let input = self.child.stdin.as_mut().ok_or(FAILED)?;
        input
            .write_all(&(prompt.len() as u32).to_le_bytes())
            .and_then(|_| input.write_all(prompt.as_bytes()))
            .map_err(|_| FAILED)?;
        let start = Instant::now();
        loop {
            check(cancel)?;
            match self.responses.recv_timeout(Duration::from_millis(40)) {
                Ok(s) => return Ok(s),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(FAILED.into()),
                Err(_) if start.elapsed().as_secs() >= 120 => return Err(INCOMPLETE.into()),
                Err(_) => {}
            }
        }
    }

    fn one(&mut self, text: &str, language: &str, cancel: &AtomicBool) -> Result<String, String> {
        let prompt = format!(
            "Translate the following text into {language}. Note that you should only output the translated result without any additional explanation:\n{text}"
        );
        let reply = self.ask(&prompt, cancel)?;
        if reply.is_empty() {
            Err(INCOMPLETE.into())
        } else {
            Ok(reply)
        }
    }
}

fn target(index: usize) -> Result<&'static str, String> {
    TARGETS
        .get(index)
        .copied()
        .ok_or_else(|| "Choose a translation language.".to_owned())
}

// Break large editor selections on punctuation or whitespace, always on UTF-8 boundaries.
fn chunks(mut text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    while text.len() > 1800 {
        let limit = text.floor_char_boundary(1800);
        let split = text[..limit]
            .char_indices()
            .rev()
            .find(|(i, c)| *i >= limit / 2 && (c.is_whitespace() || "。！？.!?".contains(*c)))
            .map_or(limit, |(i, c)| i + c.len_utf8());
        out.push(&text[..split]);
        text = &text[split..];
    }
    if !text.is_empty() {
        out.push(text);
    }
    out
}

pub fn translate_text(text: &str, index: usize, cancel: &AtomicBool) -> Result<String, String> {
    let language = target(index)?;
    check(cancel)?;
    if text.trim().is_empty() {
        return Err("No text to translate.".into());
    }
    let mut worker = Worker::start(cancel)?;
    let mut output = Vec::new();
    for part in chunks(text.trim()) {
        if !part.trim().is_empty() {
            output.push(worker.one(part.trim(), language, cancel)?);
        }
    }
    Ok(output.join("\n"))
}

pub fn translate(
    image: &RgbaImage,
    source: ocr::Tag,
    index: usize,
    cancel: &AtomicBool,
) -> Result<Arc<RgbaImage>, String> {
    let language = target(index)?;
    check(cancel)?;
    // The child maps its weights before waiting on stdin. Overlap that startup
    // with OCR, but only allocate the inference context after OCR completes.
    // Worker::drop also stops the child on blank images and early returns.
    let mut worker = Worker::start(cancel)?;
    let boxes = translation_ocr::regions(image, source)?;
    check(cancel)?;
    let mut lines = Vec::new();
    let mut positions = HashMap::new();
    for r in &boxes {
        let text = r.4.trim();
        if !text.chars().any(char::is_alphabetic) {
            continue;
        }
        positions.entry(text).or_insert_with(|| {
            lines.push(text);
            lines.len() - 1
        });
    }
    if lines.is_empty() {
        return Err("No text to translate.".into());
    }
    let mut translated = Vec::new();
    // Translate nearby lines together for context. Require one output per
    // region, retrying individually if the model merges or splits any lines.
    while translated.len() < lines.len() {
        let start = translated.len();
        let mut end = start + 1;
        let mut bytes = lines[start].len();
        while end < lines.len() && end < start + 6 && bytes + lines[end].len() < 1200 {
            bytes += lines[end].len();
            end += 1;
        }
        let group = &lines[start..end];
        if group.len() > 1 {
            let prompt = format!(
                "Translate the following text into {language}. Keep one line per input line in the same order and preserve all line breaks. Output only the translation:\n{}",
                group.join("\n")
            );
            let answer = worker.ask(&prompt, cancel)?;
            let parts: Vec<_> = answer.lines().map(str::trim).collect();
            if parts.len() == group.len() && parts.iter().all(|s| !s.is_empty()) {
                translated.extend(parts.into_iter().map(str::to_owned));
                continue;
            }
        }
        for &line in group {
            let mut out = Vec::new();
            for piece in chunks(line) {
                out.push(worker.one(piece, language, cancel)?);
            }
            translated.push(out.join(" "));
        }
    }
    drop(worker);
    check(cancel)?;
    let mut changes = Vec::new();
    for r in &boxes {
        let text = r.4.trim();
        let Some(&i) = positions.get(text) else {
            continue;
        };
        if !text.eq_ignore_ascii_case(&translated[i]) {
            let mut region = (r.0, r.1, r.2, r.3, translated[i].clone());
            english_paint::cover_ink(image, &mut region, &boxes);
            changes.push(region);
        }
    }
    if changes.is_empty() {
        return Err("No changes. The text may already be in the target language.".into());
    }
    english_paint::render(image, &changes).map(Arc::new)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn find_mac_worker_in_bundle_and_development_layouts() {
        use std::path::Path;
        for (exe, expected) in [
            (
                "/Applications/SnapInk.app/Contents/MacOS/SnapInk",
                "/Applications/SnapInk.app/Contents/Helpers/SnapInkTranslate",
            ),
            (
                "/build/release/deps/SnapInk-123",
                "/build/release/Translator/SnapInkTranslate",
            ),
        ] {
            assert_eq!(
                worker_dir(Path::new(exe)).unwrap().join(WORKER),
                Path::new(expected)
            );
        }
    }

    #[test]
    fn reject_relative_and_incomplete_packs() {
        assert!(!valid_pack(std::path::Path::new(MODEL)));
        assert!(!valid_pack(&std::env::current_exe().unwrap()));
        let dir = std::env::temp_dir().join(format!("snapink-partial-pack-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join(MODEL);
        std::fs::write(&file, b"GGUF").unwrap();
        assert!(!valid_pack(&file));
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn pipes_reject_incomplete_or_invalid_results() {
        assert_eq!(read_reply(&b"\x02\0\0\0ok"[..]).as_deref(), Some("ok"));
        for data in [
            &b"\xff\xff\xff\xff"[..],
            b"\x03\0\0\0ab",
            b"\x01\0\0\0\xff",
            b"\x01\0\0\0\0",
        ] {
            assert_eq!(read_reply(data), None);
        }
    }

    #[test]
    fn chunking_and_cancellation() {
        let input = "使用中文。 Welcome! 🐈\n".repeat(400);
        assert_eq!(chunks(&input).concat(), input);
        assert!(chunks(&input).iter().all(|s| s.len() <= 1800));
        assert!(translate_text("abc", usize::MAX, &AtomicBool::new(false)).is_err());
        assert!(translate_text("abc", 0, &AtomicBool::new(true)).is_err());
        assert!(translate_text("  ", 0, &AtomicBool::new(false)).is_err());
    }

    #[test]
    #[ignore = "Requires staged translation pack. Run serially with model tests."]
    fn blank_image_releases_worker() {
        assert!(installed(), "This test requires the worker and model.");
        let cancel = AtomicBool::new(false);
        let blank = RgbaImage::from_pixel(320, 120, image::Rgba([255; 4]));
        let result = translate(&blank, ocr::Tag::default(), 0, &cancel);
        assert!(result.is_err());
        assert!(ACTIVE.try_lock().is_ok());
        cancel.store(true, Ordering::Release);
        assert_eq!(
            translate(&blank, ocr::Tag::default(), 0, &cancel).unwrap_err(),
            "Translation cancelled"
        );
    }

    #[test]
    #[ignore = "Local pack and English OCR required. Time the complete image path."]
    fn image_speed() {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let cancel = AtomicBool::new(false);
        for round in 0..4 {
            for (name, w, h, target, lines) in [
                ("label", 2560, 1440, 0, &["早上好"][..]),
                ("menu", 840, 360, 1, &["Good morning", "Thank you", "Please check your network settings."][..]),
                ("message", 1120, 400, 0, &["请检查您的网络设置。", "最近的火车站在哪里？"][..]),
            ] {
                let mut image = RgbaImage::from_pixel(w, h, image::Rgba([255; 4]));
                for (i, text) in lines.iter().enumerate() {
                    crate::native::label(&mut image, (60, 60 + i as u32 * 85), text, 36, [0, 0, 0, 255]).unwrap();
                }
                let start = Instant::now();
                let out = translate(&image, ocr::Tag::default(), target, &cancel).unwrap();
                let elapsed = start.elapsed().as_millis();
                assert_ne!(out.as_ref(), &image);
                let mut hash = DefaultHasher::new();
                out.as_raw().hash(&mut hash);
                println!("timing {round} {name} {elapsed}ms {:x}", hash.finish());
            }
        }
    }

    #[test]
    #[ignore = "Requires the staged offline model and CPU worker"]
    fn model_text_and_cancel() {
        let cancel = AtomicBool::new(false);
        let mut w = Worker::start(&cancel).unwrap();
        for (source, t, expected) in [
            ("明天早上八点我们在车站见。", 0, "station"),
            ("Please check your network settings.", 1, "网络"),
            ("Magandang umaga, kumusta ka?", 0, "morning"),
            ("こんにちは、元気ですか？", 0, "hello"),
        ] {
            let result = w.one(source, TARGETS[t], &cancel).unwrap();
            println!("{source} -> {result}");
            assert!(result.to_lowercase().contains(expected), "{result}");
        }
        // Grow the context beyond a single label, then reuse it for a short one.
        let long = "Please check your network settings. ".repeat(16);
        let result = w.one(&long, TARGETS[1], &cancel).unwrap();
        assert!(result.contains("网络"), "{result}");
        assert!(w.one("早上好", "English", &cancel).unwrap().to_lowercase().contains("morning"));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(60));
                cancel.store(true, Ordering::Release);
            });
            assert_eq!(
                w.one(&"您好".repeat(280), "English", &cancel).unwrap_err(),
                "Translation cancelled"
            );
        });
        drop(w);
        let result = translate_text("我喜欢喝咖啡。", 0, &AtomicBool::new(false)).unwrap();
        assert!(result.contains("coffee"), "{result}");
    }

    #[test]
    #[ignore = "Requires staged Hy-MT2 and English and Simplified Chinese OCR"]
    fn pixel_roundtrip() {
        let cancel = AtomicBool::new(false);
        let en = ocr::languages()
            .into_iter()
            .find(|(tag, _)| tag.as_str().starts_with("en"))
            .unwrap()
            .0;
        #[cfg(windows)]
        let zh = ocr::Tag::from("zh-Hans-local".to_owned());
        #[cfg(target_os = "macos")]
        let zh = ocr::languages()
            .into_iter()
            .find(|(tag, _)| tag.as_str().starts_with("zh-Hans"))
            .expect("Vision must support Simplified Chinese")
            .0;
        for (i, source, read, target, labels, expected) in [
            (1, en, zh, 1, ["Good morning", "Thank you"], ["早", "谢"]),
            (
                2,
                zh,
                en,
                0,
                ["我喜欢喝咖啡。", "明天早上八点我们在车站见。"],
                ["coffee", "station"],
            ),
        ] {
            let mut img = RgbaImage::from_pixel(850, 210, image::Rgba([255; 4]));
            for (y, label) in [22, 120].into_iter().zip(labels) {
                crate::native::label(&mut img, (36, y), label, 42, [0, 0, 0, 255]).unwrap();
            }
            let before = img.clone();
            let output = translate(&img, source, target, &cancel).unwrap();
            assert_eq!(img, before);
            assert_ne!(*output, img);
            assert_eq!(output.dimensions(), img.dimensions());
            let mut preview = RgbaImage::new(850, 420);
            image::imageops::replace(&mut preview, &img, 0, 0);
            image::imageops::replace(&mut preview, output.as_ref(), 0, 210);
            preview.save(format!("target/qa090-{i}.png")).unwrap();
            let result = ocr::recognize_in((*output).clone(), read)
                .unwrap()
                .to_lowercase();
            println!("{labels:?} -> {result}");
            for word in expected {
                assert!(result.contains(word), "{word} not in {result}");
            }
        }
    }
}
