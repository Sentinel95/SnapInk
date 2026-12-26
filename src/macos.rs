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
    );
    fn si_begin(action: i32, mode: i32, area: *const i32);
    fn si_feedback(s: *const c_char);
    fn si_login(change: i32) -> i32;
    fn si_time(out: *mut u16);
    fn si_choose(save: bool) -> *mut c_char;
    fn si_viewers() -> *mut c_char;
    fn si_release(ptr: *mut u8);
    fn si_text(text: *const c_char, size: i32, wrap: u32, w: *mut u32, h: *mut u32) -> *mut u8;
    fn si_ocr(rgba: *const u8, w: u32, h: u32) -> *mut c_char;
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
pub mod editor {
    use super::*;
    pub fn install(view: isize, quiet: bool) {
        unsafe { si_install(view, quiet) }
    }
    pub fn parked(_: isize) -> bool {
        unsafe { si_hidden() }
    }
    pub fn park(_: isize) {
        unsafe { si_hide() }
    }
}
pub mod native {
    use super::*;
    pub fn choose(_: isize, save: bool) -> Result<Option<PathBuf>, String> {
        Ok(take(unsafe { si_choose(save) }).map(PathBuf::from))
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
    pub fn recognize(img: RgbaImage) -> Result<String, String> {
        let value = take(unsafe { si_ocr(img.as_ptr(), img.width(), img.height()) })
            .ok_or("Apple Vision could not read the image.")?;
        if value.trim().is_empty() {
            Err("No text found. Try cropping closer to the text.".into())
        } else {
            Ok(value)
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

    #[derive(Clone)]
    struct Channel {
        tx: Sender<Event>,
        ctx: Context,
    }
    impl Channel {
        fn send(&self, event: Event) {
            let _ = self.tx.send(event);
            self.ctx.request_repaint();
        }
        fn feedback(&self, message: &str) {
            if let Ok(msg) = CString::new(message) {
                unsafe { si_feedback(msg.as_ptr()) }
            }
        }
        fn error(&self, message: &str) {
            self.feedback(message);
            self.send(Event::Error(message.into()));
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
                    Err(_) => output.error("The screenshot could not be read."),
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
        channel.send(Event::Recent { id, background });
        let outputs = if background {
            [Output::Clipboard; 2]
        } else {
            prefs.output
        };
        match output::deliver(img, read, outputs, write) {
            Ok(Delivery::Preview(img, read)) => channel.send(Event::Image(img, read)),
            Ok(Delivery::Copied(message)) => {
                channel.feedback(message);
                channel.send(Event::Copied(message));
            }
            Err(e) => channel.error(&e),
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
}
