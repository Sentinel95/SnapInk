#[cfg(any(test, target_os = "macos"))]
use crate::ocr;
use crate::settings::Output;
use image::RgbaImage;
use std::{borrow::Cow, sync::Arc};

pub fn copy_text(_ctx: &eframe::egui::Context, text: &str) -> String {
    #[cfg(all(windows, not(test)))]
    {
        copy(Content::Text(text.to_owned()))
            .map(|_| "Text copied".into())
            .unwrap_or_else(|e| e)
    }
    #[cfg(any(test, not(windows)))]
    {
        _ctx.copy_text(text.to_owned());
        "Text copied".into()
    }
}

pub enum Content<'a> {
    Image(&'a RgbaImage),
    Text(String),
}

pub fn copy(content: Content<'_>) -> Result<(), String> {
    #[cfg(windows)]
    if let Content::Text(text) = &content {
        return windows_text(text);
    }
    retry_busy(|| {
        arboard::Clipboard::new().and_then(|mut clipboard| match &content {
            Content::Image(image) => clipboard.set_image(arboard::ImageData {
                width: image.width() as usize,
                height: image.height() as usize,
                bytes: Cow::Borrowed(image.as_raw()),
            }),
            Content::Text(text) => clipboard.set_text(text.as_str()),
        })
    })
    .map_err(|e| format!("Copy failed. {e}"))
}

#[cfg(windows)]
fn windows_text(text: &str) -> Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    if text.trim().is_empty() || text.contains('\0') {
        return Err("No usable text to copy. Clipboard unchanged.".into());
    }
    // Keep the message-only clipboard owner alive for the worker's lifetime.
    // Windows destroys it when its owning thread exits.
    thread_local! { static OWNER: std::cell::Cell<HWND> = const {std::cell::Cell::new(null_mut())}; }
    let mut hwnd = OWNER.get();
    if hwnd.is_null() {
        hwnd = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        OWNER.set(hwnd);
    }
    if hwnd.is_null() {
        return Err("Unable to create clipboard owner.".into());
    }
    let result = retry_busy(|| {
        let _guard = clipboard_win::Clipboard::new_for(hwnd.cast())
            .map_err(|_| arboard::Error::ClipboardOccupied)?;
        clipboard_win::raw::set_string(text).map_err(|e| arboard::Error::Unknown {
            description: format!("Windows clipboard error {e:?}"),
        })?;
        // Check only our newly written CF_UNICODETEXT while the clipboard
        // is still locked. Never inspect its previous contents.
        let mut actual = Vec::new();
        clipboard_win::raw::get_string(&mut actual).map_err(|e| arboard::Error::Unknown {
            description: format!("Unable to verify copied text. {e:?}"),
        })?;
        if actual != text.as_bytes() {
            return Err(arboard::Error::Unknown {
                description: "Windows did not retain the complete text.".into(),
            });
        }
        Ok(())
    });
    result.map_err(|e| format!("Copy failed. {e}"))
}

// Only retry failure to open. Never repeat a partially completed write.
fn retry_busy(mut write: impl FnMut() -> Result<(), arboard::Error>) -> Result<(), arboard::Error> {
    for delay in [15, 30, 60, 100, 150, 250, 350] {
        match write() {
            Err(arboard::Error::ClipboardOccupied) => {
                std::thread::sleep(std::time::Duration::from_millis(delay))
            }
            other => return other,
        }
    }
    write()
}

#[test]
fn transient_clipboard_lock() {
    let mut tries = 0;
    retry_busy(|| {
        tries += 1;
        if tries <= 2 {
            Err(arboard::Error::ClipboardOccupied)
        } else {
            Ok(())
        }
    })
    .unwrap();
    assert_eq!(tries, 3);
}

#[derive(Debug)]
pub enum Delivery {
    Preview(Arc<RgbaImage>, bool),
    Copied(&'static str),
}

// This runs on the capture worker, independent of editor visibility. Finish
// recognition before opening the clipboard. A failed read must not clear it.
#[cfg(any(test, target_os = "macos"))]
pub fn deliver(
    image: impl Into<Arc<RgbaImage>>,
    read: bool,
    outputs: [Output; 2],
    write: impl FnOnce(Content<'_>) -> Result<(), String>,
) -> Result<Delivery, String> {
    deliver_with(image, read, outputs, write, ocr::recognize)
}

pub fn deliver_with(
    image: impl Into<Arc<RgbaImage>>,
    read: bool,
    outputs: [Output; 2],
    write: impl FnOnce(Content<'_>) -> Result<(), String>,
    recognize: impl FnOnce(RgbaImage) -> Result<String, String>,
) -> Result<Delivery, String> {
    let image = image.into();
    if outputs[usize::from(read)] == Output::Preview {
        return Ok(Delivery::Preview(image, read));
    }
    if read {
        let text = recognize(Arc::unwrap_or_clone(image))?;
        write(Content::Text(text))?;
        Ok(Delivery::Copied("Text copied"))
    } else {
        write(Content::Image(&image))?;
        Ok(Delivery::Copied("Image copied"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Output::*;
    fn card() -> RgbaImage {
        let mut image = RgbaImage::from_pixel(700, 130, image::Rgba([255; 4]));
        crate::native::label(
            &mut image,
            (18, 14),
            "Test capture 4827",
            48,
            [0, 0, 0, 255],
        )
        .unwrap();
        image
    }
    #[test]
    fn preview_never_writes_clipboard() {
        for read in [false, true] {
            let img = card();
            let mut outputs = [Clipboard; 2];
            outputs[usize::from(read)] = Preview;
            let Delivery::Preview(pixels, ocr) =
                deliver(img.clone(), read, outputs, |_| panic!()).unwrap()
            else {
                panic!()
            };
            assert_eq!(ocr, read);
            assert_eq!(*pixels, img);
        }
    }
    #[test]
    fn direct_image_keeps_pixels_and_skips_preview() {
        let original = card();
        let result = deliver(original.clone(), false, [Clipboard, Preview], |c| {
            let Content::Image(pixels) = c else { panic!() };
            assert_eq!(pixels, &original);
            Ok(())
        })
        .unwrap();
        assert!(matches!(result, Delivery::Copied("Image copied")));
    }
    #[test]
    fn direct_ocr_copies_recognized_text_only() {
        let result = deliver(
            card(),
            true,
            crate::settings::Prefs::default().output,
            |c| {
                let Content::Text(text) = c else { panic!() };
                assert!(text.contains("4827"));
                Ok(())
            },
        )
        .unwrap();
        assert!(matches!(result, Delivery::Copied("Text copied")));
    }
    #[test]
    fn empty_ocr_leaves_clipboard_untouched() {
        let blank = RgbaImage::from_pixel(450, 100, image::Rgba([255; 4]));
        let err = deliver(blank, true, [Clipboard; 2], |_| panic!()).unwrap_err();
        assert!(err.contains("No text found"));
    }
    #[test]
    fn busy_clipboard_cannot_report_success() {
        let err = deliver(card(), false, [Clipboard; 2], |_| Err("Busy".into())).unwrap_err();
        assert_eq!(err, "Busy");
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "Live Windows clipboard round trip. Run explicitly with an empty clipboard."]
    fn paste_ocr_into_windows_edit_and_roundtrip_image() {
        use std::ptr::{null, null_mut};
        use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CountClipboardFormats() -> i32;
            fn GetClipboardSequenceNumber() -> u32;
            fn OpenClipboard(hwnd: *mut std::ffi::c_void) -> i32;
            fn EmptyClipboard() -> i32;
            fn CloseClipboard() -> i32;
        }
        struct TestClipboard(u32);
        impl Drop for TestClipboard {
            fn drop(&mut self) {
                unsafe {
                    if OpenClipboard(null_mut()) != 0 {
                        if self.0 != 0 && GetClipboardSequenceNumber() == self.0 {
                            EmptyClipboard();
                        }
                        CloseClipboard();
                    }
                }
            }
        }
        for read in [true, false] {
            let mut guard = TestClipboard(0);
            let expected = card();
            let result = deliver(expected.clone(), read, [Clipboard; 2], |content| {
                unsafe {
                    assert_ne!(OpenClipboard(null_mut()), 0);
                    let count = CountClipboardFormats();
                    CloseClipboard();
                    assert_eq!(count, 0, "Skipping write to a nonempty clipboard");
                    copy(content)?;
                    guard.0 = GetClipboardSequenceNumber();
                }
                Ok(())
            })
            .unwrap();
            assert!(matches!(result, Delivery::Copied(_)));
            assert_ne!(guard.0, 0);
            assert_eq!(unsafe { GetClipboardSequenceNumber() }, guard.0);
            if read {
                unsafe {
                    let edit = CreateWindowExW(
                        0,
                        w!("EDIT"),
                        null(),
                        WS_POPUP,
                        0,
                        0,
                        640,
                        50,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null(),
                    );
                    assert!(!edit.is_null());
                    SendMessageW(edit, WM_PASTE, 0, 0);
                    let mut buffer = [0u16; 128];
                    let len = GetWindowTextW(edit, buffer.as_mut_ptr(), 128);
                    DestroyWindow(edit);
                    let text = String::from_utf16_lossy(&buffer[..len as usize]);
                    assert!(text.contains("4827") && text.to_lowercase().contains("capture"));
                    println!("Native Windows text field accepted OCR paste");
                }
            } else {
                let data = arboard::Clipboard::new().unwrap().get_image().unwrap();
                assert_eq!(data.width, expected.width() as usize);
                assert_eq!(data.height, expected.height() as usize);
                assert!(data.bytes.as_ref() == expected.as_raw());
                println!("Windows clipboard image pixels verified");
            }
        }
    }
}
