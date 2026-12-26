use image::RgbaImage;
use std::{mem::size_of, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::Controls::Dialogs::*},
    core::w,
};

pub fn choose(owner: isize, save: bool) -> Result<Option<PathBuf>, String> {
    let mut file = vec![0u16; 32768];
    if save {
        let name: Vec<u16> = "SnapInk.png".encode_utf16().collect();
        file[..name.len()].copy_from_slice(&name);
    }
    let mut spec = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as HWND,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrFilter: if save {
            w!("PNG image\0*.png\0")
        } else {
            w!("Images\0*.png;*.jpg;*.jpeg;*.bmp;*.webp\0")
        },
        lpstrDefExt: w!("png"),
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

pub fn text_card(text: &str, size: i32) -> Result<RgbaImage, String> {
    let mask = Surface::new(1, 1)?;
    let mut bounds = RECT {
        right: 1400,
        ..Default::default()
    };
    let chars: Vec<_> = text.encode_utf16().collect();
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
        let prev = SelectObject(mask.dc, font);
        DrawTextW(
            mask.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut bounds,
            DT_LEFT | DT_TOP | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT,
        );
        SelectObject(mask.dc, prev);
        DeleteObject(font);
    }
    if bounds.bottom > 8000 || bounds.right > 8000 {
        return Err("Use fewer words, add line breaks or reduce the font size.".into());
    }
    let mut img = RgbaImage::from_pixel(
        bounds.right.max(10) as u32 + 64,
        bounds.bottom.max(size) as u32 + 64,
        image::Rgba([255; 4]),
    );
    label(&mut img, (32, 32), text, size, [0, 0, 0, 255])?;
    Ok(img)
}

pub fn label(
    img: &mut RgbaImage,
    at: (u32, u32),
    text: &str,
    size: i32,
    color: [u8; 4],
) -> Result<(), String> {
    let w = (img.width() - at.0) as i32;
    let h = (img.height() - at.1) as i32;
    let mut mask = Surface::new(w, h)?;
    mask.bytes().fill(0);
    let chars: Vec<u16> = text.encode_utf16().collect();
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
        let prev = SelectObject(mask.dc, font);
        SetBkMode(mask.dc, TRANSPARENT as _);
        SetTextColor(mask.dc, 0xffffff);
        let mut rect = RECT {
            right: w,
            bottom: h,
            ..Default::default()
        };
        let mut needed = rect;
        DrawTextW(
            mask.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut needed,
            DT_LEFT | DT_TOP | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT,
        );
        let drawn = DrawTextW(
            mask.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut rect,
            DT_LEFT | DT_TOP | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL,
        );
        SelectObject(mask.dc, prev);
        DeleteObject(font);
        if drawn == 0 || needed.bottom > h || needed.right > w {
            return Err("Text does not fit here. Try a smaller font or click higher up.".into());
        }
    }
    for (i, p) in mask.bytes().as_chunks::<4>().0.iter().enumerate() {
        if p[0] == 0 {
            continue;
        }
        let pixel = img.get_pixel_mut(at.0 + i as u32 % w as u32, at.1 + i as u32 / w as u32);
        for (v, c) in pixel.0.iter_mut().zip(color) {
            *v = ((*v as u32 * (255 - p[0] as u32) + c as u32 * p[0] as u32 + 127) / 255) as u8;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_card_png_roundtrip() {
        let card = text_card("SnapInk & Rust\nWindows OCR", 38).unwrap();
        assert!(card.pixels().any(|p| p[0] < 32));
        let mut png = std::io::Cursor::new(Vec::new());
        card.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let decoded = image::load_from_memory(&png.into_inner())
            .unwrap()
            .into_rgba8();
        assert_eq!(card, decoded);
    }

    #[test]
    fn rejects_clipped_text() {
        let mut img = RgbaImage::from_pixel(120, 100, image::Rgba([255; 4]));
        assert!(label(&mut img, (50, 98), "Sample", 25, [0, 0, 0, 255]).is_err());
        assert!(img.pixels().all(|p| p[0] == 255));
    }
}
