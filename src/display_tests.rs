//! Logical desktop sizes in points. The bitmap at Retina scale can be
//! larger than the physical panel when macOS resamples a scaled mode.
//! https://www.hallo.io/tools/dev/mac-screen-sizes
//! https://www.apple.com/macbook-neo/specs/
use crate::{native, ocr};
use image::{Rgba, RgbaImage};

pub const NEO: &[(u32, u32)] = &[(1024, 640), (1204, 753), (1408, 881), (1637, 1024)];

#[rustfmt::skip]
pub const RETINA: &[(u32, u32)] = &[
    // MacBook Neo, MacBook Air and 13-inch Pro
    (1024,640), (1204,753), (1408,881), (1637,1024),
    (1280,800), (1440,900), (1680,1050),
    (1024,664), (1280,832), (1470,956), (1710,1112),
    (1024,663), (1280,828), (1440,932), (1710,1107), (1920,1243),
    // MacBook Pro 14 and 16
    (1024,665), (1147,745), (1352,878), (1512,982), (1800,1169),
    (1168,755), (1312,848), (1496,967), (1728,1117), (2056,1329),
    // iMac, Studio Display, Pro Display XDR and other HiDPI screens
    (1280,720), (1600,900), (1920,1080), (2048,1152), (2240,1260),
    (2560,1440), (2880,1620), (3008,1692), (3200,1800), (3360,1890),
    (3840,2160), (1720,720), (2560,1080), (1080,1920), (1440,2560),
];

#[rustfmt::skip]
pub const EXTERNAL: &[(u32, u32)] = &[
    (800,600), (1024,768), (1152,864), (1280,720), (1280,800), (1280,960),
    (1280,1024), (1366,768), (1440,900), (1536,864), (1600,900), (1600,1200),
    (1680,1050), (1920,1080), (1920,1200), (2048,1152), (2560,1080),
    (2560,1440), (2560,1600), (3440,1440), (3840,1600), (3840,2160),
    (4096,2160), (5120,1440), (5120,2160), (5120,2880), (6016,3384),
    (7680,4320), (900,1440), (1080,1920), (1440,2560), (2160,3840),
];

#[cfg(target_os = "macos")]
#[test]
fn vision_preserves_label_coordinates_across_displays() {
    // Full-size images, with a small label well away from the origin. Check
    // both the text and its pixel coordinates before painting translations.
    for (modes, scale) in [(RETINA, 2), (EXTERNAL, 1)] {
        for &(w, h) in modes {
            let (width, height) = (w * scale, h * scale);
            let (x, y) = (width - 240, height - 140);
            let mut image = RgbaImage::from_pixel(width, height, Rgba([35, 35, 35, 255]));
            native::label(&mut image, (x, y), "中文测试", 16 * scale as i32, [238, 238, 238, 255]).unwrap();
            let lines = ocr::regions(image).unwrap_or_else(|e| panic!("{width}x{height}: {e}"));
            assert_eq!(lines.len(), 1, "{width}x{height}: {lines:?}");
            let line = &lines[0];
            assert_eq!(line.4, "中文测试", "{width}x{height}");
            assert!(line.0.abs_diff(x) < 12 && line.1.abs_diff(y) < 12, "{width}x{height}: {line:?}");
            assert!(line.0 + line.2 <= width && line.1 + line.3 <= height);
        }
    }
}

#[test]
#[ignore = "Requires the staged offline model and CPU worker"]
fn macbook_neo_model_roundtrip() {
    use std::sync::atomic::AtomicBool;
    for &(w, h) in NEO {
        assert!(RETINA.contains(&(w, h)));
        let (width, height) = (w * 2, h * 2);
        let mut image = RgbaImage::from_pixel(width, height, Rgba([255; 4]));
        let (x, y) = (width - 540, height - 230);
        native::label(&mut image, (x, y), "Good morning", 42, [0, 0, 0, 255]).unwrap();
        let before = image.clone();
        let translated = crate::offline::translate(&image, ocr::Tag::default(), 1, &AtomicBool::new(false))
            .unwrap_or_else(|e| panic!("{width}x{height}: {e}"));
        assert_eq!(translated.dimensions(), (width, height));
        assert!(image == before);
        assert!(image != *translated);
        let label = image::imageops::crop_imm(&*translated, x - 40, y - 40, 480, 140).to_image();
        let text = ocr::recognize_in(label, "zh-Hans-local".to_owned().into()).unwrap();
        assert!(text.contains('早'), "{width}x{height}: {text}");
        println!("Neo {w}x{h} at 2x ({width}x{height} pixels): {text}");
    }
}
