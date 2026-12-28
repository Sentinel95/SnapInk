use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use std::{borrow::Cow, cell::RefCell, rc::Rc};
use windows::{
    AI::MachineLearning::{LearningModel, LearningModelBinding, LearningModelSession, TensorFloat},
    Security::Cryptography::CryptographicBuffer,
    Storage::Streams::{InMemoryRandomAccessStream, RandomAccessStreamReference},
    core::{HSTRING, Interface, Result as WinResult},
};
struct Net {
    session: LearningModelSession,
    input: HSTRING,
    output: HSTRING,
}
impl Net {
    fn load(bytes: &[u8]) -> WinResult<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        stream
            .WriteAsync(&CryptographicBuffer::CreateFromByteArray(bytes)?)?
            .join()?;
        stream.Seek(0)?;
        let model = LearningModel::LoadFromStream(&RandomAccessStreamReference::CreateFromStream(
            &stream,
        )?)?;
        Ok(Self {
            input: model.InputFeatures()?.GetAt(0)?.Name()?,
            output: model.OutputFeatures()?.GetAt(0)?.Name()?,
            session: LearningModelSession::CreateFromModel(&model)?,
        })
    }
    fn run(&self, img: &RgbaImage, det: bool) -> WinResult<Vec<f32>> {
        let (w, h) = img.dimensions();
        let stride = (w * h) as usize;
        let mut data = vec![0.; stride * 3];
        for (i, p) in img.pixels().enumerate() {
            for c in 0..3 {
                let b = p[2 - c] as f32 / 255.;
                data[c * stride + i] = if det {
                    (b - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
                } else {
                    2. * b - 1.
                };
            }
        }
        let tensor =
            TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 3, h as i64, w as i64], &data)?;
        drop(data);
        let binding = LearningModelBinding::CreateFromSession(&self.session)?;
        binding.Bind(&self.input, &tensor)?;
        let eval = self.session.Evaluate(&binding, &HSTRING::new())?;
        let out = eval
            .Outputs()?
            .Lookup(&self.output)?
            .cast::<TensorFloat>()?;
        let values = out.GetAsVectorView()?;
        let mut v = vec![0.; values.Size()? as usize];
        let n = values.GetMany(0, &mut v)?;
        v.truncate(n as usize);
        Ok(v)
    }
}
// Keep WinML's scratch arenas on the OCR apartment only while needed.
thread_local! {
    static DETECTOR: RefCell<Option<Rc<Net>>> = const { RefCell::new(None) };
    static CHINESE: RefCell<Option<Rc<Recognizer>>> = const { RefCell::new(None) };
}
pub(super) fn release_models() {
    DETECTOR.take();
    CHINESE.take();
}
fn detector() -> WinResult<Rc<Net>> {
    if let Some(net) = DETECTOR.with_borrow(Clone::clone) {
        return Ok(net);
    }
    let net = Rc::new(Net::load(include_bytes!("../models/ch_PP-OCRv3_det_infer.onnx"))?);
    DETECTOR.set(Some(net.clone()));
    Ok(net)
}

pub(super) struct Recognizer {
    net: Net,
    dict: Vec<String>,
}
impl Recognizer {
    pub(super) fn load(bytes: &[u8], keys: &str) -> WinResult<Self> {
        let dict = std::iter::once("")
            .chain(keys.lines())
            .chain([" "])
            .map(str::to_owned)
            .collect();
        Ok(Self {
            net: Net::load(bytes)?,
            dict,
        })
    }
    fn builtin() -> WinResult<Rc<Self>> {
        if let Some(model) = CHINESE.with_borrow(Clone::clone) {
            return Ok(model);
        }
        let model = Rc::new(Self::load(
            include_bytes!("../models/ch_PP-OCRv3_rec_infer.onnx"),
            include_str!("../models/ppocr_keys_v1.txt"),
        )?);
        CHINESE.set(Some(model.clone()));
        Ok(model)
    }
    fn line(&self, img: &RgbaImage) -> WinResult<(String, f32)> {
        let w = (img.width() * 48 / img.height()).clamp(8, 2048);
        let resized = imageops::resize(img, w, 48, FilterType::Triangle);
        let mut padded = RgbaImage::from_pixel(w.max(320), 48, image::Rgba([128, 128, 128, 255]));
        imageops::replace(&mut padded, &resized, 0, 0);
        let v = self.net.run(&padded, false)?;
        let dict = &self.dict;
        if v.is_empty() || v.len() % dict.len() != 0 {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(0x8007000Du32 as i32),
                "OCR dictionary does not match the model.",
            ));
        }
        let mut text = String::new();
        let mut last = 0;
        let mut score = 0.;
        let mut count = 0;
        for row in v.chunks_exact(dict.len()) {
            let (id, &p) = row
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            if id != 0 && id != last {
                text.push_str(&dict[id]);
                score += p;
                count += 1;
            }
            last = id;
        }
        Ok((text, score / (count.max(1) as f32)))
    }
}

#[test]
fn release_and_reload_sessions() {
    super::on_mta(|| {
        let previous = Rc::downgrade(&detector().unwrap());
        let reader = Rc::downgrade(&Recognizer::builtin().unwrap());
        assert!(previous.upgrade().is_some() && reader.upgrade().is_some());
        release_models();
        assert!(previous.upgrade().is_none() && reader.upgrade().is_none());
        assert!(detector().is_ok() && Recognizer::builtin().is_ok());
        release_models();
        Ok(())
    }).unwrap();
}

#[test]
fn model_smoke() {
    super::on_mta(|| {
        let img = crate::native::text_card("\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}", 48).unwrap();
        let i = imageops::crop_imm(&img, 28, 28, img.width() - 56, img.height() - 56).to_image();
        let (t, p) = Recognizer::builtin().unwrap().line(&i).unwrap();
        println!(
            "{t:?} {p} {:?}",
            t.chars().map(u32::from).collect::<Vec<_>>()
        );
        let map = detector()
            .unwrap()
            .run(
                &imageops::resize(&img, 320, 128, FilterType::Triangle),
                true,
            )
            .unwrap();
        assert_eq!(map.len(), 320 * 128);
        assert!(t.contains("\u{4e2d}\u{6587}"));
        Ok(())
    })
    .unwrap();
}

// PP-OCRv3's detection map contains shrunken text regions. Grow each
// connected region back to a line crop before running the CTC recognizer.
#[derive(Clone, Copy, Debug)]
struct Region {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}
impl Region {
    fn height(self) -> u32 {
        self.bottom - self.top
    }
    fn width(self) -> u32 {
        self.right - self.left
    }
}
fn regions(img: &RgbaImage) -> WinResult<Vec<Region>> {
    let (ow, oh) = img.dimensions();
    let scale = (1600. / ow.max(oh) as f32).min(2.);
    let dim = |n: u32| ((n as f32 * scale / 32.).round() as u32).max(1) * 32;
    let (w, h) = (dim(ow), dim(oh));
    let input = imageops::resize(img, w, h, FilterType::Triangle);
    let mut map = detector()?.run(&input, true)?;
    if map.len() != (w * h) as usize {
        return Ok(vec![]);
    }
    let mut boxes = Vec::new();
    let mut stack = Vec::new();
    for i in 0..map.len() {
        if map[i] < 0.30 {
            continue;
        }
        let mut r = Region {
            left: w,
            top: h,
            right: 0,
            bottom: 0,
        };
        let mut sum = 0.;
        let mut count = 0;
        stack.push(i);
        while let Some(j) = stack.pop() {
            let score = std::mem::take(&mut map[j]);
            if score < 0.30 {
                continue;
            }
            sum += score;
            count += 1;
            let (x, y) = (j as u32 % w, j as u32 / w);
            r.left = r.left.min(x);
            r.right = r.right.max(x + 1);
            r.top = r.top.min(y);
            r.bottom = r.bottom.max(y + 1);
            for row in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let k = (row * w + col) as usize;
                    if map[k] >= 0.30 {
                        stack.push(k);
                    }
                }
            }
        }
        if count < 12 || sum < 0.53 * count as f32 || r.height() < 3 || r.width() < 3 {
            continue;
        }
        let pad = (r.width().min(r.height()) * 3 / 5).max(2);
        let x = |n: u32| ((n as u64 * ow as u64) / w as u64) as u32;
        let y = |n: u32| ((n as u64 * oh as u64) / h as u64) as u32;
        let rect = Region {
            left: x(r.left.saturating_sub(pad)),
            right: x((r.right + pad).min(w)),
            top: y(r.top.saturating_sub(pad)),
            bottom: y((r.bottom + pad).min(h)),
        };
        if rect.height() > 1 && rect.width() > 1 {
            boxes.push(rect);
        }
    }
    boxes.sort_by_key(|r| (r.top + r.height() / 2, r.left));
    Ok(boxes)
}
fn han(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c,'\u{3400}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'))
}

pub(super) struct Page<'a> {
    img: Cow<'a, RgbaImage>,
    boxes: Vec<Region>,
}
pub(super) struct Reading {
    pub text: String,
    pub han: bool,
}

// A close selection often cuts straight through the character margins.
// Give the detector context without changing the original capture.
const PAD: u32 = 16;
fn prepare(img: &RgbaImage) -> Cow<'_, RgbaImage> {
    let (w, h) = img.dimensions();
    if w > 2048 || h > 1024 {
        return Cow::Borrowed(img);
    }
    let mut edge = [0u32; 256];
    let luma = |p: &image::Rgba<u8>| {
        ((77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2])) >> 8) as u8
    };
    for x in 0..w {
        for y in [0, h - 1] {
            edge[luma(img.get_pixel(x, y)) as usize] += 1;
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            edge[luma(img.get_pixel(x, y)) as usize] += 1;
        }
    }
    let mut count = 0;
    let bg = edge
        .iter()
        .position(|n| {
            count += n;
            count >= w + h
        })
        .unwrap_or(255) as u8;
    let scale = if h <= 48 && w <= 800 {
        3
    } else if h <= 96 && w <= 1200 {
        2
    } else {
        1
    };
    let pad = PAD;
    let mut padded = RgbaImage::from_pixel(
        w * scale + pad * 2,
        h * scale + pad * 2,
        image::Rgba([bg, bg, bg, 255]),
    );
    if scale > 1 {
        let larger = imageops::resize(img, w * scale, h * scale, FilterType::CatmullRom);
        imageops::replace(&mut padded, &larger, pad.into(), pad.into());
    } else {
        imageops::replace(&mut padded, img, pad.into(), pad.into());
    }
    if bg < 112 {
        for pixel in padded.pixels_mut() {
            for v in &mut pixel.0[..3] {
                *v = 255 - *v;
            }
        }
    }
    Cow::Owned(padded)
}
impl<'a> Page<'a> {
    pub(super) fn detect(original: &'a RgbaImage) -> Result<Self, String> {
        if original.pixels().all(|p| p == original.get_pixel(0, 0)) {
            return Err("No text found. The selected region is blank.".into());
        }
        let img = prepare(original);
        let mut boxes = regions(&img).map_err(|e| format!("Text detection failed. {e}"))?;
        let (w, h) = img.dimensions();
        if original.height() <= 22 && w <= 2048 && boxes.len() <= 1 {
            // A detector can confidently find only part of a tightly selected
            // line. Read the entire selection, including the first/last glyph.
            boxes = vec![Region {
                left: 4,
                top: 4,
                right: w - 4,
                bottom: h - 4,
            }];
        } else if boxes.is_empty() && h <= 300 && w <= 2600 {
            boxes.push(Region {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            });
        }
        Ok(Self { img, boxes })
    }
    pub(super) fn chinese(&self) -> Result<Reading, String> {
        let model = Recognizer::builtin().map_err(|e| format!("Chinese OCR unavailable. {e}"))?;
        model.read(self)
    }

    // Return individual Han runs, without joining text across columns.
    // Undo prepare's border and magnification before rendering on the source.
    pub(super) fn han_regions(&self, (w, h): (u32, u32)) -> WinResult<Vec<super::TextRegion>> {
        let model = Recognizer::builtin()?;
        let pad = if matches!(self.img, Cow::Owned(_)) {
            PAD
        } else {
            0
        };
        let scale = (self.img.width() - 2 * pad) / w;
        let mut output = Vec::new();
        for r in &self.boxes {
            let crop = imageops::crop_imm(self.img.as_ref(), r.left, r.top, r.width(), r.height());
            let (text, score) = model.line(&crop.to_image())?;
            if score < 0.76 || !han(&text) {
                continue;
            }
            let x = r.left.saturating_sub(pad) / scale;
            let y = r.top.saturating_sub(pad) / scale;
            let right = r.right.saturating_sub(pad).div_ceil(scale).min(w);
            let bottom = r.bottom.saturating_sub(pad).div_ceil(scale).min(h);
            if right > x && bottom > y {
                output.push((x, y, right - x, bottom - y, text.trim().to_owned()));
            }
        }
        Ok(output)
    }
}

impl Recognizer {
    pub(super) fn read(&self, page: &Page<'_>) -> Result<Reading, String> {
        let img = page.img.as_ref();
        let name = "Chinese";
        let err = |e: windows::core::Error| format!("{name} OCR unavailable. {e}");
        type Row = (u32, u32, Vec<(u32, String)>);
        let mut rows: Vec<Row> = vec![];
        let mut chinese = false;
        for r in &page.boxes {
            let crop = imageops::crop_imm(img, r.left, r.top, r.width(), r.height()).to_image();
            let (text, score) = self.line(&crop).map_err(err)?;
            let text = text.trim();
            if text.is_empty() || score < 0.55 {
                continue;
            }
            if han(text) && score >= 0.76 {
                chinese = true;
            }
            let center = r.top + r.height() / 2;
            if let Some((y, height, items)) = rows.last_mut()
                && center.abs_diff(*y) * 2 < r.height().min(*height)
            {
                items.push((r.left, text.to_owned()));
            } else {
                rows.push((center, r.height(), vec![(r.left, text.to_owned())]));
            }
        }
        if rows.is_empty() {
            return Err(format!(
                "No text recognized with {name} OCR. Leave a little space around the text or zoom in."
            ));
        }
        let text = rows
            .into_iter()
            .map(|(_, _, mut row)| {
                row.sort_by_key(|item| item.0);
                row.into_iter()
                    .map(|(_, s)| s)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\r\n");
        Ok(Reading { text, han: chinese })
    }
}
