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

pub fn text_card(text: &str, size: i32) -> Result<RgbaImage, String> {
    let mask = make_mask(text, size, 1400, (8000, 8000))?;
    let mut img = RgbaImage::from_pixel(
        mask.width().max(10) + 64,
        mask.height().max(size as u32) + 64,
        image::Rgba([255; 4]),
    );
    paint_mask(&mut img, &mask, (32, 32), [0, 0, 0, 255]);
    Ok(img)
}

pub fn paint_mask(
    img: &mut RgbaImage,
    mask: &image::GrayImage,
    (left, top): (i32, i32),
    color: [u8; 4],
) {
    let x0 = (-left).max(0) as u32;
    let y0 = (-top).max(0) as u32;
    let x1 = mask.width().min((img.width() as i32 - left).max(0) as u32);
    let y1 = mask.height().min((img.height() as i32 - top).max(0) as u32);
    for y in y0..y1 {
        for x in x0..x1 {
            let alpha = mask[(x, y)][0] as u32;
            if alpha == 0 {
                continue;
            }
            let pixel = img.get_pixel_mut((left + x as i32) as u32, (top + y as i32) as u32);
            for (v, c) in pixel.0.iter_mut().zip(color) {
                *v = ((*v as u32 * (255 - alpha) + c as u32 * alpha + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
pub fn label(
    img: &mut RgbaImage,
    at: (u32, u32),
    text: &str,
    size: i32,
    color: [u8; 4],
) -> Result<(), String> {
    let mask = text_mask(
        text,
        size,
        img.width().saturating_sub(at.0),
        img.height().saturating_sub(at.1),
    )?;
    paint_mask(img, &mask, (at.0 as i32, at.1 as i32), color);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_card_renders_the_end_of_a_long_unbroken_word() {
        // Windows can wrap the word. Verify the last glyph still contributes ink.
        let ink = |n| {
            text_card(&"W".repeat(n), 32)
                .unwrap()
                .pixels()
                .filter(|p| p[0] < 32)
                .count()
        };
        assert!(ink(70) > ink(69));
    }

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
