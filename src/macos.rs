//! Main-thread AppKit bridge. Capture and OCR never require the editor to be visible.
use crate::{
    output,
    recent::Recent,
    settings::{Area, Mode, Output, Prefs, Shortcut},
};
use eframe::egui::Context;
use image::RgbaImage;
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    io,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
};

unsafe extern "C" {
    fn si_install(view: isize, quiet: bool);
    #[cfg(not(test))]
    fn si_hidden() -> bool;
    fn si_hide();
    fn si_stop();
    fn si_bind(index: i32, mods: u32, key: u32) -> bool;
    fn si_menu(
        mode: i32,
        first: bool,
        second: bool,
        startup: bool,
        label: *const c_char,
        other: *const c_char,
        language: i32,
    );
    fn si_begin(action: i32, mode: i32, area: *const i32);
    fn si_feedback(s: *const c_char);
    fn si_login(change: i32) -> i32;
    fn si_time(out: *mut u16);
    fn si_choose(kind: i32) -> *mut c_char;
    fn si_viewers() -> *mut c_char;
    fn si_font_paths() -> *mut c_char;
    fn si_release(ptr: *mut u8);
    fn si_text(text: *const c_char, size: i32, wrap: u32, w: *mut u32, h: *mut u32) -> *mut u8;
    fn si_languages() -> *mut c_char;
    fn si_ocr(rgba: *const u8, w: u32, h: u32, language: i32) -> *mut c_char;
}
fn take(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        si_release(ptr.cast());
        Some(s)
    }
}
pub fn clock() -> [u16; 3] {
    let mut out = [0; 3];
    unsafe { si_time(out.as_mut_ptr()) };
    out
}
pub fn startup() -> io::Result<bool> {
    Ok(unsafe { si_login(-1) } == 1)
}
pub fn set_startup(enabled: bool) -> io::Result<()> {
    if unsafe { si_login(enabled as i32) } < 0 {
        Err(io::Error::other(
            "Move SnapInk to Applications and allow it in Login Items.",
        ))
    } else {
        Ok(())
    }
}
pub fn viewers() -> Vec<(String, PathBuf)> {
    take(unsafe { si_viewers() })
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub fn font_paths() -> Vec<PathBuf> {
    take(unsafe { si_font_paths() })
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub mod editor {
    use super::*;
    pub fn install(view: isize, quiet: bool) {
        unsafe { si_install(view, quiet) }
    }
    #[cfg(not(test))]
    pub fn parked(_: isize) -> bool {
        unsafe { si_hidden() }
    }
    #[cfg(test)]
    thread_local! {static PARKED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
    #[cfg(test)]
    pub fn parked(_: isize) -> bool {
        PARKED.get()
    }
    #[cfg(test)]
    pub fn set_parked_for_test(parked: bool) {
        PARKED.set(parked);
    }
    pub fn park(_: isize) {
        unsafe { si_hide() }
    }
}
pub mod native {
    use super::*;
    pub fn choose(_: isize, save: bool) -> Result<Option<PathBuf>, String> {
        Ok(take(unsafe { si_choose(i32::from(save)) }).map(PathBuf::from))
    }
    #[cfg(not(test))]
    pub fn choose_translation(_: isize) -> Result<Option<PathBuf>, String> {
        Ok(take(unsafe { si_choose(2) }).map(PathBuf::from))
    }
    pub fn choose_pack(_: isize) -> Result<Option<PathBuf>, String> {
        Ok(take(unsafe { si_choose(3) }).map(PathBuf::from))
    }
    pub fn text_mask(text: &str, size: i32, w: u32, h: u32) -> Result<image::GrayImage, String> {
        make_mask(text, size, w, (w, h))
    }
    fn make_mask(
        text: &str,
        size: i32,
        wrap: u32,
        (mut w, mut h): (u32, u32),
    ) -> Result<image::GrayImage, String> {
        let c = CString::new(text).map_err(|_| "Invalid text")?;
        let p = unsafe { si_text(c.as_ptr(), size, wrap, &mut w, &mut h) };
        if p.is_null() {
            return Err("Text does not fit. Reduce the font size or shorten the text.".into());
        }
        let pixels = unsafe {
            let v = std::slice::from_raw_parts(p, w as usize * h as usize).to_vec();
            si_release(p);
            v
        };
        image::GrayImage::from_raw(w, h, pixels).ok_or_else(|| "Unable to draw text".into())
    }
    include!("text.rs");
}
pub mod ocr {
    use super::*;
    use image::imageops;
    include!("ocr_tag.rs");

    fn base_languages() -> &'static [(Tag, String)] {
        static LIST: std::sync::OnceLock<Vec<(Tag, String)>> = std::sync::OnceLock::new();
        LIST.get_or_init(|| {
            // Keep the original indices so the menu and the request both refer
            // to the exact language identifier returned by this Mac's Vision.
            let mut list: Vec<(Tag, String)> = take(unsafe { si_languages() })
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_else(|| vec![(Tag::default(), "Auto".into())]);
            if let Some(entry) = list
                .iter_mut()
                .find(|(id, _)| id.as_str().starts_with("zh-Hans"))
            {
                *entry = (
                    Tag::from("zh-Hans-local".to_owned()),
                    "Chinese (built in)".into(),
                );
            }
            list
        })
    }

    pub fn recognize_in(img: RgbaImage, language: Tag) -> Result<String, String> {
        let lines = vision(img, language)?;
        Ok(lines
            .into_iter()
            .map(|r| r.4)
            .collect::<Vec<_>>()
            .join("\n"))
    }

    pub fn regions(img: RgbaImage) -> Result<Vec<TextRegion>, String> {
        tagged_regions(img, Tag::default())
    }

    // Vision can miss a short label surrounded by a desktop of solid color.
    // Discard only exact background pixels. Stop scanning as soon as the
    // foreground cannot fit the bounded enlargement below.
    fn sparse_crop(img: RgbaImage, trim_small: bool) -> (RgbaImage, u32, u32) {
        let (w, h) = img.dimensions();
        if !trim_small && w <= 1024 && h <= 128 {
            return (img, 0, 0);
        }
        let bg = img[(0, 0)];
        if img[(w - 1, h - 1)] != bg || img[(0, h - 1)] != bg || img[(w - 1, 0)] != bg {
            return (img, 0, 0);
        }
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (y, mut row) in img.rows().enumerate() {
            let Some(a) = row.clone().position(|p| *p != bg) else {
                continue;
            };
            let b = row.rposition(|p| *p != bg).unwrap();
            left = left.min(a as u32);
            right = right.max(b as u32 + 1);
            top = top.min(y as u32);
            bottom = y as u32 + 1;
            if right - left > 1016 || bottom - top > 120 {
                return (img, 0, 0);
            }
        }
        if right == 0 {
            return (img, 0, 0);
        }
        left = left.saturating_sub(4);
        top = top.saturating_sub(4);
        right = (right + 4).min(w);
        bottom = (bottom + 4).min(h);
        (
            imageops::crop_imm(&img, left, top, right - left, bottom - top).to_image(),
            left,
            top,
        )
    }

    // Tiny crops need space around the outermost glyphs. Keep this work
    // bounded and never enlarge an entire Retina screenshot.
    fn prepare(mut img: RgbaImage) -> (RgbaImage, u32, u32) {
        let (w, h) = img.dimensions();
        if h > 128 || w > 1024 {
            return (img, 1, 0);
        }
        let gray = |p: &image::Rgba<u8>| {
            ((u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8) as u8
        };
        let (mut low, mut high) = (255, 0);
        for p in img.pixels() {
            let v = gray(p);
            low = low.min(v);
            high = high.max(v);
        }
        let low_contrast = high > low && high - low < 100;
        let light_on_dark = low_contrast && gray(&img[(0, 0)]) == low && low < 128;
        if low_contrast {
            for p in img.pixels_mut() {
                let v = (u32::from(gray(p) - low) * 255 / u32::from(high - low)) as u8;
                let v = if light_on_dark { 255 - v } else { v };
                *p = image::Rgba([v, v, v, 255]);
            }
        }
        let scale = if h < 60 || (light_on_dark && w <= 512) {
            4
        } else {
            2
        };
        let pad = 12;
        let mut padded = RgbaImage::from_pixel(w + 2 * pad, h + 2 * pad, img[(0, 0)]);
        imageops::replace(&mut padded, &img, pad.into(), pad.into());
        let scaled = imageops::resize(
            &padded,
            padded.width() * scale,
            padded.height() * scale,
            imageops::FilterType::CatmullRom,
        );
        (scaled, scale, pad)
    }

    pub(crate) fn tagged_regions(img: RgbaImage, tag: Tag) -> Result<Vec<TextRegion>, String> {
        let mut boxes = vision(img, tag)?;
        // Only the explicit Chinese *translation* pass should skip unrelated
        // labels. The OCR shortcut must still be able to copy Latin text and numbers.
        if tag.as_str() == "zh-Hans-local" {
            boxes.retain(|r| {
                r.4.chars()
                    .any(|c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'))
            });
        }
        Ok(boxes)
    }

    fn vision(img: RgbaImage, tag: Tag) -> Result<Vec<TextRegion>, String> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err("Empty image.".into());
        }
        let language =
            i32::try_from(language_id(tag)).map_err(|_| "Selected OCR language unavailable.")?;
        // Only one Vision request at a time, even if a hotkey interrupts a
        // dashboard translation. Each request drains its own autorelease pool.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _job = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (img, left, top) = sparse_crop(img, false);
        let small = img.width() <= 1024 && img.height() <= 128;
        let retry = (small && img.pixels().any(|p| *p != img[(0, 0)]))
            .then(|| img.clone());
        let (w, h) = img.dimensions();
        let (scaled, scale, pad) = prepare(img);
        let mut boxes = detect(&scaled, language, (left, top, w, h), scale, pad)?;
        if boxes.is_empty() && let Some(original) = retry {
            // Vision can miss small glyphs surrounded by wide margins. Trim
            // the uniform surround and keep the offset for image translation.
            let (tight, dx, dy) = sparse_crop(original, true);
            let bounds = (left + dx, top + dy, tight.width(), tight.height());
            let (mut line, scale, pad) = prepare(tight);
            boxes = detect(&line, language, bounds, scale, pad)?;
            if boxes.is_empty() {
                // Separate touching antialiased strokes. A final pass reverses
                // the polarity for bright labels on a dark background.
                for p in line.pixels_mut() {
                    let v = if p[0] > 96 { 255 } else { 0 };
                    *p = image::Rgba([v, v, v, 255]);
                }
                boxes = detect(&line, language, bounds, scale, pad)?;
                if boxes.is_empty() {
                    imageops::invert(&mut line);
                    for pixel in line.pixels_mut() {
                        pixel[3] = 255;
                    }
                    boxes = detect(&line, language, bounds, scale, pad)?;
                }
            }
        }
        if boxes.is_empty() {
            return Err("No text found. Try cropping closer to the text.".into());
        }
        boxes.sort_by_key(|r| (r.1 + r.3 / 2, r.0));
        Ok(boxes)
    }

    fn detect(
        img: &RgbaImage,
        language: i32,
        (left, top, w, h): (u32, u32, u32, u32),
        scale: u32,
        pad: u32,
    ) -> Result<Vec<TextRegion>, String> {
        let json = take(unsafe { si_ocr(img.as_ptr(), img.width(), img.height(), language) })
            .ok_or("Apple Vision could not read the image.")?;
        let mut boxes: Vec<TextRegion> =
            serde_json::from_str(&json).map_err(|_| "Invalid Vision result.")?;
        boxes.retain_mut(|(x, y, width, height, text)| {
            let right = (*x + *width).div_ceil(scale).saturating_sub(pad).min(w);
            let bottom = (*y + *height).div_ceil(scale).saturating_sub(pad).min(h);
            *x = (*x / scale).saturating_sub(pad);
            *y = (*y / scale).saturating_sub(pad);
            *width = right.saturating_sub(*x);
            *height = bottom.saturating_sub(*y);
            *x += left;
            *y += top;
            *width > 0 && *height > 0 && !text.trim().is_empty() && !text.contains('\0')
        });
        Ok(boxes)
    }

    #[cfg(test)]
    include!("ocr_tests.rs");

    #[test]
    fn sparse_label_restores_desktop_coordinates() {
        let mut img = RgbaImage::from_pixel(2560, 1440, image::Rgba([35, 35, 35, 255]));
        let text = "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}";
        crate::native::label(&mut img, (533, 699), text, 16, [238, 238, 238, 255]).unwrap();
        let boxes = regions(img).unwrap();
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        let (x, y, w, h, label) = &boxes[0];
        assert_eq!(label, text);
        assert!(x.abs_diff(533) < 10 && y.abs_diff(699) < 10, "{boxes:?}");
        assert!((45..=80).contains(w) && (8..=25).contains(h), "{boxes:?}");
    }
}
pub mod capture {
    use super::*;
    use crate::output::Delivery;
    #[derive(Clone, Copy)]
    pub enum Action {
        Capture,
        Read,
        SetArea,
    }
    pub enum Event {
        Ready(u32, [bool; 2], bool),
        Config(Prefs, [bool; 2]),
        Startup(bool),
        Copied(&'static str),
        Recent { id: u64, background: bool },
        Image(Arc<RgbaImage>, bool),
        Error(String),
        Quit,
        Show,
    }

    fn wakes_ui(event: &Event, foreground: bool) -> bool {
        foreground || matches!(event, Event::Ready(..) | Event::Quit | Event::Show)
    }

    #[derive(Clone)]
    struct Channel {
        tx: Sender<Event>,
        ctx: Context,
    }
    impl Channel {
        // Used by AppKit on the main thread. The worker receives a visibility
        // snapshot from the capture callback instead of touching NSWindow.
        fn send(&self, event: Event) {
            self.send_capture(event, editor::parked(0));
        }
        fn send_capture(&self, event: Event, background: bool) {
            let wake = wakes_ui(&event, !background);
            let _ = self.tx.send(event);
            if wake {
                self.ctx.request_repaint();
            }
        }
        fn feedback(&self, message: &str) {
            if let Ok(msg) = CString::new(message) {
                unsafe { si_feedback(msg.as_ptr()) }
            }
        }
        fn error(&self, message: &str) {
            self.capture_error(message, editor::parked(0));
        }
        fn capture_error(&self, message: &str, background: bool) {
            self.feedback(message);
            self.send_capture(Event::Error(message.into()), background);
        }
    }
    struct Job {
        path: PathBuf,
        prefs: Prefs,
        read: bool,
        background: bool,
    }
    impl Drop for Job {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
    struct State {
        channel: Channel,
        prefs: Prefs,
        jobs: Sender<Job>,
        active: [bool; 2],
    }
    thread_local! {static STATE:RefCell<Option<State>>=const{RefCell::new(None)};}
    impl State {
        fn menu(&self) {
            let keys = [0, 1].map(|i| {
                CString::new(if self.active[i] {
                    self.prefs.shortcuts[i].label()
                } else {
                    "Unavailable".to_string()
                })
                .unwrap()
            });
            unsafe {
                si_menu(
                    self.prefs.mode as i32,
                    self.prefs.output[0] == Output::Preview,
                    self.prefs.output[1] == Output::Preview,
                    startup().unwrap_or(false),
                    keys[0].as_ptr(),
                    keys[1].as_ptr(),
                    ocr::language_id(self.prefs.language) as i32,
                )
            }
        }
        fn changed(&self) {
            self.menu();
            self.channel.send(Event::Config(self.prefs, self.active));
            if self.prefs.save().is_err() {
                self.channel.error("Cannot save preferences.")
            }
        }
    }
    fn with(f: impl FnOnce(&mut State)) -> bool {
        STATE.with_borrow_mut(|s| s.as_mut().map(f).is_some())
    }
    pub fn start(ctx: Context, prefs: Prefs, recent: Recent) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        let active = [0, 1].map(|i| {
            let k = prefs.shortcuts[i];
            unsafe { si_bind(i as i32, k.mods, k.key) }
        });
        let channel = Channel { tx, ctx };
        let output = channel.clone();
        let (jobs, queue) = mpsc::channel::<Job>();
        // Serialize the slow work so an earlier OCR cannot overwrite a newer capture.
        std::thread::spawn(move || {
            for job in queue {
                let image = image::open(&job.path);
                let (prefs, read, background) = (job.prefs, job.read, job.background);
                drop(job);
                match image {
                    Ok(image) => deliver(
                        &output,
                        &recent,
                        prefs,
                        image.into_rgba8(),
                        read,
                        background,
                        output::copy,
                    ),
                    Err(_) => output.capture_error("The screenshot could not be read.", background),
                }
            }
        });
        let s = State {
            channel,
            prefs,
            jobs,
            active,
        };
        s.menu();
        s.channel.send(Event::Ready(1, active, true));
        s.channel.send(Event::Startup(startup().unwrap_or(false)));
        STATE.set(Some(s));
        rx
    }
    pub fn request(_: u32, action: Action) -> bool {
        with(|s| {
            let area = s
                .prefs
                .fixed
                .map(|r| [r.x, r.y, r.w, r.h])
                .unwrap_or_default();
            unsafe { si_begin(action as i32, s.prefs.mode as i32, area.as_ptr()) }
        })
    }
    pub fn mode(_: u32, m: Mode) -> bool {
        with(|s| {
            s.prefs.mode = m;
            s.changed()
        })
    }
    pub fn after(_: u32, i: usize, out: Output) -> bool {
        with(|s| {
            s.prefs.output[i] = out;
            s.changed()
        })
    }
    pub fn language(_: u32, id: usize) -> bool {
        let Some(tag) = ocr::language_by_id(id) else {
            return false;
        };
        with(|s| {
            s.prefs.language = tag;
            s.changed()
        })
    }
    pub fn bind(_: u32, i: usize, k: Shortcut) -> bool {
        with(|s| {
            if !k.valid()
                || s.prefs.shortcuts[1 - i] == k
                || !unsafe { si_bind(i as i32, k.mods, k.key) }
            {
                s.channel
                    .error("Shortcut in use. Choose another combination.");
                return;
            }
            s.active[i] = true;
            s.prefs.shortcuts[i] = k;
            s.changed()
        })
    }
    pub fn hide(_: u32, _: isize) -> bool {
        unsafe { si_hide() };
        true
    }
    pub fn stop(_: u32) {
        unsafe { si_stop() };
        STATE.set(None)
    }
    #[unsafe(no_mangle)]
    extern "C" fn snap_action(code: i32) {
        match code {
            0..=2 => {
                request(
                    1,
                    [Action::Capture, Action::Read, Action::SetArea][code as usize],
                );
            }
            3 => {
                with(|s| s.channel.send(Event::Show));
            }
            4 => {
                with(|s| s.channel.send(Event::Quit));
            }
            5 => {
                with(|s| {
                    let on = !startup().unwrap_or(false);
                    if let Err(e) = set_startup(on) {
                        s.channel.error(&e.to_string())
                    } else {
                        s.channel.send(Event::Startup(on));
                        s.menu();
                    }
                });
            }
            10..=13 => {
                mode(1, Mode::ALL[(code - 10) as usize]);
            }
            20..=23 => {
                after(
                    1,
                    ((code - 20) / 2) as usize,
                    Output::ALL[(code % 2) as usize],
                );
            }
            100.. => {
                language(1, (code - 100) as usize);
            }
            _ => {}
        }
    }
    #[unsafe(no_mangle)]
    extern "C" fn snap_region(x: i32, y: i32, w: i32, h: i32) {
        let area = Area { x, y, w, h };
        if area.valid() {
            with(|s| {
                s.prefs.fixed = Some(area);
                s.prefs.mode = Mode::Fixed;
                s.changed()
            });
        }
    }
    #[unsafe(no_mangle)]
    extern "C" fn snap_result(path: *const c_char, read: bool, background: bool) {
        if path.is_null() {
            with(|s| {
                s.channel
                    .error("Screen capture failed. Check Screen Recording permission.")
            });
            return;
        }
        let path = PathBuf::from(unsafe { CStr::from_ptr(path) }.to_string_lossy().as_ref());
        let mut job = Job {
            path,
            read,
            background,
            prefs: Prefs::default(),
        };
        with(|s| {
            job.prefs = s.prefs;
            if s.jobs.send(job).is_err() {
                s.channel.error("Capture service stopped. Reopen SnapInk.")
            }
        });
    }
    fn deliver(
        channel: &Channel,
        recent: &Recent,
        prefs: Prefs,
        image: RgbaImage,
        read: bool,
        background: bool,
        write: impl FnOnce(output::Content<'_>) -> Result<(), String>,
    ) {
        let img = Arc::new(image);
        let id = recent.add(img.clone(), prefs.mode, read);
        channel.send_capture(Event::Recent { id, background }, background);
        let outputs = if background {
            [Output::Clipboard; 2]
        } else {
            prefs.output
        };
        match output::deliver_with(img, read, outputs, write, |img| {
            ocr::recognize_in(img, prefs.language)
        }) {
            Ok(Delivery::Preview(img, read)) => {
                channel.send_capture(Event::Image(img, read), background)
            }
            Ok(Delivery::Copied(message)) => {
                channel.feedback(message);
                channel.send_capture(Event::Copied(message), background);
            }
            Err(e) => channel.capture_error(&e, background),
        }
    }
    #[test]
    fn set_area_outputs_one_fixed_screenshot_without_ocr() {
        for (background, setting, should_copy) in [
            (false, Output::Preview, false),
            (false, Output::Clipboard, true),
            (true, Output::Preview, true),
            (true, Output::Clipboard, true),
        ] {
            let (tx, rx) = mpsc::channel();
            let ch = Channel { tx, ctx: Context::default() };
            let recent = Recent::default();
            let prefs = Prefs {
                mode: Mode::Fixed,
                fixed: Some(Area { x: -220, y: 100, w: 200, h: 60 }),
                output: [setting, Output::Preview],
                ..Default::default()
            };
            // 2x Retina pixels for a 200 by 60 point selection.
            let crop = RgbaImage::from_pixel(400, 120, image::Rgba([33, 11, 21, 255]));
            let mut copied = false;
            deliver(&ch, &recent, prefs, crop.clone(), false, background, |content| {
                let output::Content::Image(pixels) = content else { panic!("unexpected OCR") };
                assert_eq!(pixels, &crop);
                copied = true;
                Ok(())
            });
            assert_eq!(copied, should_copy);
            let shots = recent.snapshot();
            assert_eq!(shots.len(), 1);
            assert_eq!(shots[0].mode, Mode::Fixed);
            assert!(!shots[0].ocr);
            assert_eq!(*shots[0].image, crop);
            assert!(matches!(rx.try_recv().unwrap(), Event::Recent { background: bg, .. } if bg == background));
            match rx.try_recv().unwrap() {
                Event::Copied("Image copied") => assert!(should_copy),
                Event::Image(image, false) => {
                    assert!(!should_copy);
                    assert_eq!(*image, crop);
                }
                _ => panic!("wrong Set area output"),
            }
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn hidden_capture_keeps_original_and_skips_preview() {
        for read in [false, true] {
            let (tx, rx) = mpsc::channel();
            let ch = Channel {
                tx,
                ctx: Context::default(),
            };
            let recent = Recent::default();
            let prefs = Prefs {
                output: [Output::Preview; 2],
                ..Prefs::default()
            };
            let img = native::text_card("SnapInk 4827", 48).unwrap();
            deliver(&ch, &recent, prefs, img.clone(), read, true, |c| {
                match c {
                    output::Content::Text(t) => assert!(read && t.contains("4827")),
                    output::Content::Image(pixels) => assert!(!read && *pixels == img),
                }
                Ok(())
            });
            assert_eq!(recent.snapshot()[0].image.as_ref(), &img);
            assert!(matches!(
                rx.recv().unwrap(),
                Event::Recent {
                    background: true,
                    ..
                }
            ));
            assert!(matches!(rx.recv().unwrap(), Event::Copied(_)));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn menu_language_ids_match_the_supported_recognizers() {
        let choices = ocr::languages();
        assert_eq!(choices[0].0, ocr::Tag::default());
        for (index, (tag, label)) in choices.iter().enumerate() {
            assert_eq!(ocr::language_id(*tag), index);
            assert_eq!(ocr::language_by_id(index), Some(*tag));
            assert_eq!(tag.label(), *label);
        }
        assert!(!language(1, usize::MAX));
        assert!(ocr::language_by_id(choices.len()).is_none());
    }

    #[test]
    fn parked_ocr_keeps_plain_text_in_every_mode() {
        let (tx, rx) = mpsc::channel();
        let ch = Channel {
            tx,
            ctx: Context::default(),
        };
        let recent = Recent::default();
        let card = native::text_card("4827", 48).unwrap();
        for mode in Mode::ALL {
            let prefs = Prefs {
                mode,
                language: ocr::Tag::from("zh-Hans-local".to_owned()),
                output: [Output::Preview; 2],
                ..Prefs::default()
            };
            deliver(&ch, &recent, prefs, card.clone(), true, true, |content| {
                let output::Content::Text(text) = content else {
                    panic!("Expected plain text")
                };
                assert!(text.contains("4827"), "{text:?}");
                Ok(())
            });
            assert!(matches!(
                rx.try_recv().unwrap(),
                Event::Recent {
                    background: true,
                    ..
                }
            ));
            assert!(matches!(
                rx.try_recv().unwrap(),
                Event::Copied("Text copied")
            ));
            assert!(rx.try_recv().is_err());
        }
        let shots = recent.snapshot();
        assert_eq!(shots.len(), Mode::ALL.len());
        for (shot, mode) in shots.iter().zip(Mode::ALL.into_iter().rev()) {
            assert!(shot.ocr);
            assert_eq!(shot.mode, mode);
            assert_eq!(*shot.image, card);
        }
    }

    #[test]
    fn failed_background_ocr_keeps_the_original_without_waking_the_editor() {
        let (tx, rx) = mpsc::channel();
        let ch = Channel {
            tx,
            ctx: Context::default(),
        };
        let recent = Recent::default();
        for tag in [ocr::Tag::default(), ocr::Tag::from("xx-XX".to_owned())] {
            let img = if tag == ocr::Tag::default() {
                RgbaImage::from_pixel(320, 100, image::Rgba([255; 4]))
            } else {
                native::text_card("SnapInk 4827", 48).unwrap()
            };
            let prefs = Prefs {
                language: tag,
                output: [Output::Preview; 2],
                ..Prefs::default()
            };
            deliver(&ch, &recent, prefs, img.clone(), true, true, |_| {
                panic!("OCR failure wrote to clipboard")
            });
            let first = rx.try_recv().unwrap();
            let error = rx.try_recv().unwrap();
            assert!(matches!(
                first,
                Event::Recent {
                    background: true,
                    ..
                }
            ));
            assert!(matches!(error, Event::Error(_)));
            assert!(!wakes_ui(&first, false));
            assert!(!wakes_ui(&error, false));
            assert!(wakes_ui(&error, true));
            assert!(rx.try_recv().is_err());
            assert_eq!(*recent.snapshot()[0].image, img);
        }
        assert!(!wakes_ui(&Event::Copied("Text copied"), false));
        assert!(!wakes_ui(&Event::Copied("Image copied"), false));
        assert!(wakes_ui(&Event::Show, false));
        assert!(wakes_ui(&Event::Quit, false));
    }
}
