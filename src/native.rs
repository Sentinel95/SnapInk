use image::RgbaImage;
use std::{mem::size_of, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::Controls::Dialogs::*},
    core::w,
};

pub fn choose(owner: isize, save: bool) -> Result<Option<PathBuf>, String> {
    choose_file(owner, save.then_some("SnapInk.png"), false)
}

#[cfg(not(test))]
pub fn choose_translation(owner: isize) -> Result<Option<PathBuf>, String> {
    choose_file(owner, Some("SnapInk-translated.png"), false)
}

pub fn choose_pack(owner: isize) -> Result<Option<PathBuf>, String> {
    choose_file(owner, None, true)
}

fn choose_file(owner: isize, filename: Option<&str>, pack: bool) -> Result<Option<PathBuf>, String> {
    let save = filename.is_some();
    let mut file = vec![0u16; 32768];
    if let Some(filename) = filename {
        let name: Vec<u16> = filename.encode_utf16().collect();
        file[..name.len()].copy_from_slice(&name);
    }
    let mut spec = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as HWND,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFilter: if pack {
            w!("Hy-MT2 translation pack\0*.gguf\0")
        } else if save {
            w!("PNG image\0*.png\0")
        } else {
            w!("Images\0*.png;*.jpg;*.jpeg;*.bmp;*.webp\0")
        },
        lpstrDefExt: if pack { w!("gguf") } else { w!("png") },
        nFilterIndex: 1,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    unsafe {
        let ok = if save {
            GetSaveFileNameW(&mut spec)
        } else {
            GetOpenFileNameW(&mut spec)
        };
        if ok == 0 {
            let code = CommDlgExtendedError();
            return if code == 0 {
                Ok(None)
            } else {
                Err(format!("File dialog error {code}"))
            };
        }
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    let path = PathBuf::from(std::ffi::OsString::from_wide(&file[..n]));
    if save
        && !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err("Please use the .png extension.".into());
    }
    Ok(Some(path))
}

// Top-down 32-bit BGRX surface. The DC and selected bitmap stay on one thread.
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    data: *mut u8,
    pub w: i32,
    pub h: i32,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
impl Surface {
    pub fn new(w: i32, h: i32) -> Result<Self, String> {
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 80_000_000 {
            return Err("Image dimensions are too large or invalid.".into());
        }
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err("Could not create graphics context.".into());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut data = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return Err("Could not allocate bitmap.".into());
            }
            let old = SelectObject(dc, bmp);
            if old.is_null() {
                DeleteObject(bmp);
                DeleteDC(dc);
                return Err("Cannot select bitmap.".into());
            }
            Ok(Self {
                dc,
                bmp,
                old,
                data: data.cast(),
                w,
                h,
            })
        }
    }
    pub fn bytes(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.data, (self.w * self.h * 4) as usize)
        }
    }
    pub fn image(&mut self, x: i32, y: i32, w: i32, h: i32) -> RgbaImage {
        let stride = self.w as usize;
        let bytes = self.bytes();
        RgbaImage::from_fn(w as u32, h as u32, |i, j| {
            let at = ((y as usize + j as usize) * stride + x as usize + i as usize) * 4;
            image::Rgba([bytes[at + 2], bytes[at + 1], bytes[at], 255])
        })
    }
}

// Measure once, then paint a compact antialiased mask. Moving a label
// never re-wraps its lines, changes its font, or samples the underlying image.
pub fn text_mask(
    text: &str,
    size: i32,
    max_w: u32,
    max_h: u32,
) -> Result<image::GrayImage, String> {
    make_mask(text, size, max_w, (max_w, max_h))
}

fn make_mask(
    text: &str,
    size: i32,
    wrap_width: u32,
    (max_w, max_h): (u32, u32),
) -> Result<image::GrayImage, String> {
    let measure = Surface::new(1, 1)?;
    let mut bounds = RECT {
        right: wrap_width as i32,
        ..Default::default()
    };
    let chars: Vec<u16> = text.encode_utf16().collect();
    let flags = DT_LEFT | DT_TOP | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL;
    unsafe {
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            ANTIALIASED_QUALITY as _,
            0,
            w!("Segoe UI"),
        );
        if font.is_null() {
            return Err("Cannot load Segoe UI.".into());
        }

        let prev = SelectObject(measure.dc, font);
        let height = DrawTextW(
            measure.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut bounds,
            flags | DT_CALCRECT,
        );
        SelectObject(measure.dc, prev);
        let result = (|| {
            let (w, h) = (bounds.right, bounds.bottom);
            if height <= 0 || w <= 0 || h <= 0 || w as u32 > max_w || h as u32 > max_h {
                return Err("Text does not fit. Reduce the font size or shorten the text.".into());
            }
            let mut mask = Surface::new(w, h)?;
            mask.bytes().fill(0);
            let prev = SelectObject(mask.dc, font);
            SetBkMode(mask.dc, TRANSPARENT as _);
            SetTextColor(mask.dc, 0xffffff);
            // Use the same wrap width during measurement and rendering.
            bounds.right = bounds.right.max(wrap_width as i32);
            let drawn = DrawTextW(
                mask.dc,
                chars.as_ptr(),
                chars.len() as i32,
                &mut bounds,
                flags,
            );
            SelectObject(mask.dc, prev);
            if drawn == 0 {
                return Err("Unable to draw text.".into());
            }
            Ok(image::GrayImage::from_fn(w as u32, h as u32, {
                let bytes = mask.bytes();
                move |x, y| image::Luma([bytes[((y * w as u32 + x) * 4) as usize]])
            }))
        })();
        DeleteObject(font);
        result
    }
}

include!("text.rs");
