//! Background Windows QA only. Build with cargo rustc --release --example ocr_paste -- --cfg test.
//! Explicit opt-in via renaming the binary. Never install this with the app.
//! Uses the real OCR, message loop and clipboard. Only the input frame,
//! shortcut registration and tray icon are simulated. No desktop capture.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![allow(unused, dead_code)]

#[cfg(not(all(windows, test)))]
fn main() {}

#[cfg(all(windows, test))]
#[path = "../src/capture.rs"]
mod capture;
#[cfg(all(windows, test))]
#[path = "../src/edit.rs"]
mod edit;
#[cfg(all(windows, test))]
#[path = "../src/editor.rs"]
mod editor;
#[cfg(all(windows, test))]
#[path = "../src/native.rs"]
mod native;
#[cfg(all(windows, test))]
#[path = "../src/ocr.rs"]
mod ocr;
#[cfg(all(windows, test))]
#[path = "../src/output.rs"]
mod output;
#[cfg(all(windows, test))]
#[path = "../src/recent.rs"]
mod recent;
#[cfg(all(windows, test))]
#[path = "../src/settings.rs"]
mod settings;
#[cfg(all(windows, test))]
#[path = "../src/tray.rs"]
mod tray;

#[cfg(all(windows, test))]
fn main() {
    let Ok(path) = std::env::current_exe() else {
        return;
    };
    if !path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("SnapInk-Clipboard-Check.exe"))
    {
        return;
    }
    let Ok(mut log) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.with_extension("log"))
    else {
        return;
    };
    use std::io::Write;
    let _ = writeln!(log, "Started background synthetic text paste checks");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&mut log)));
    let _ = writeln!(log, "{result:?}");
}
#[cfg(all(windows, test))]
fn check(log: &mut std::fs::File) -> Result<(), String> {
    use capture::Event;
    use std::{
        io::Write,
        ptr::{null, null_mut},
        thread,
        time::Duration,
    };
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
    }
    let owner = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            2,
            2,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    if owner.is_null() {
        return Err("No hidden window".into());
    }
    editor::install(owner as isize, true);
    let prefs = settings::Prefs::load();
    let recent = recent::Recent::default();
    let samples = [
        ("zh-Hans-local", "简体中文", 12, true),
        ("", "Test capture 4827", 42, false),
        ("", "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}", 38, false),
        ("zh-Hans-local", "中文测试", 22, false),
    ];
    for (index, (tag, text, size, tight)) in samples.into_iter().enumerate() {
        let before = unsafe { GetClipboardSequenceNumber() };
        let prefs = settings::Prefs {
            language: ocr::Tag::from(tag.to_owned()),
            ..prefs
        };
        let (events, thread) = capture::start_with(
            owner as isize,
            eframe::egui::Context::default(),
            prefs,
            recent.clone(),
            move |_, action| {
                if !matches!(action, capture::Action::Read) {
                    return Err("Wrong action".into());
                }
                let mut img = native::text_card(text, size)?;
                if tight {
                    let (mut l, mut t, mut r, mut b) = (img.width(), img.height(), 0, 0);
                    for (x, y, p) in img.enumerate_pixels() {
                        if p[0] < 235 {
                            l = l.min(x);
                            t = t.min(y);
                            r = r.max(x + 1);
                            b = b.max(y + 1);
                        }
                    }
                    img = image::imageops::crop_imm(&img, l, t, r - l, b - t).to_image();
                    for p in img.pixels_mut() {
                        let v = (240 - 205 * i32::from(p[0]) / 255) as u8;
                        p.0 = [v, v, v, 255];
                    }
                }
                Ok(Some((Some(img), None)))
            },
            output::copy,
        );
        let next = || {
            events
                .recv_timeout(Duration::from_secs(15))
                .map_err(|_| "Timed out".to_owned())
        };
        let Event::Ready(tid, [true, true], true) = next()? else {
            return Err("worker failed".into());
        };
        if unsafe { PostThreadMessageW(tid, WM_HOTKEY, 2, (0x35 << 16) | 6) } == 0 {
            return Err("hotkey dispatch".into());
        }
        if !matches!(
            next()?,
            Event::Recent {
                background: true,
                ..
            }
        ) {
            return Err("not in background".into());
        }
        match next()? {
            Event::Copied("Text copied") => {}
            Event::Error(e) => return Err(e),
            _ => return Err("did not copy text".into()),
        };
        capture::stop(tid);
        thread.join().map_err(|_| "worker failed")?;
        thread::sleep(Duration::from_millis(180));
        if unsafe { GetClipboardSequenceNumber() } == before {
            return Err("clipboard unchanged".into());
        }
        let pasted = unsafe {
            let edit = CreateWindowExW(
                0,
                w!("EDIT"),
                null(),
                WS_POPUP,
                0,
                0,
                640,
                60,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if edit.is_null() {
                return Err("hidden edit failed".into());
            }
            SendMessageW(edit, WM_PASTE, 0, 0);
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), 128);
            DestroyWindow(edit);
            String::from_utf16_lossy(&buf[..n as usize])
        };
        if pasted != text {
            return Err(format!("Sample {} did not paste exactly", index + 1));
        }
        if unsafe { IsWindowVisible(owner) } != 0
            || !editor::parked(owner)
            || recent.len() != index + 1
        {
            return Err("visibility or history".into());
        }
        let _ = writeln!(
            log,
            "PASS {}: new clipboard sequence, exact WM_PASTE, editor hidden, history {}",
            index + 1,
            recent.len()
        );
    }
    unsafe {
        DestroyWindow(owner);
    }
    Ok(())
}
