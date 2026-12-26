use eframe::egui::{Color32, Pos2, Rect, pos2, vec2};
use image::{Rgba, RgbaImage, imageops};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pen,
    Arrow,
    Box,
    Highlight,
    Blackout,
    Text,
    Crop,
}
impl Tool {
    pub const ALL: [Self; 7] = [
        Self::Pen,
        Self::Arrow,
        Self::Box,
        Self::Highlight,
        Self::Blackout,
        Self::Text,
        Self::Crop,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Pen => "Pen",
            Self::Arrow => "Arrow",
            Self::Box => "Box",
            Self::Highlight => "Highlight",
            Self::Blackout => "Blackout",
            Self::Text => "Text",
            Self::Crop => "Crop",
        }
    }
}
pub struct Document {
    pub image: Arc<RgbaImage>,
    past: VecDeque<Arc<RgbaImage>>,
    future: Vec<Arc<RgbaImage>>,
}
impl Document {
    pub fn new(img: RgbaImage) -> Self {
        Self::from_capture(Arc::new(img))
    }
    pub fn from_capture(image: Arc<RgbaImage>) -> Self {
        Self {
            image,
            past: VecDeque::new(),
            future: Vec::new(),
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn replace(&mut self, img: RgbaImage) {
        self.future.clear();
        self.past
            .push_back(std::mem::replace(&mut self.image, Arc::new(img)));
        let mut bytes: usize = self.past.iter().map(|i| i.len()).sum();
        while self.past.len() > 1 && (bytes > 192 * 1024 * 1024 || self.past.len() > 40) {
            bytes -= self.past.pop_front().unwrap().len();
        }
    }
    pub fn undo(&mut self) {
        if let Some(img) = self.past.pop_back() {
            self.future.push(std::mem::replace(&mut self.image, img));
        }
    }
    pub fn redo(&mut self) {
        if let Some(img) = self.future.pop() {
            self.past.push_back(std::mem::replace(&mut self.image, img));
        }
    }
}

pub fn segments(tool: Tool, points: &[Pos2], width: f32) -> Vec<[Pos2; 2]> {
    let a = points[0];
    let b = *points.last().unwrap();
    let r = Rect::from_two_pos(a, b);
    match tool {
        Tool::Arrow => {
            let v = (b - a).normalized();
            let n = vec2(-v.y, v.x);
            let len = (width * 4.5 + 6.).min(a.distance(b) * 0.45);
            vec![
                [a, b],
                [b, b - (v + n * 0.53) * len],
                [b, b - (v - n * 0.53) * len],
            ]
        }
        Tool::Box => vec![
            [r.left_top(), r.right_top()],
            [r.right_top(), r.right_bottom()],
            [r.right_bottom(), r.left_bottom()],
            [r.left_bottom(), r.left_top()],
        ],
        _ if points.len() == 1 => vec![[a, a]],
        _ => points.windows(2).map(|w| [w[0], w[1]]).collect(),
    }
}
fn blend(p: &mut Rgba<u8>, color: Color32, amount: f32) {
    for (dst, src) in p.0.iter_mut().take(3).zip(color.to_array()) {
        *dst = (*dst as f32 + (src as f32 - *dst as f32) * amount).round() as u8;
    }
}

fn line(img: &mut RgbaImage, [a, b]: [Pos2; 2], radius: f32, color: Color32) {
    let d = b - a;
    let steps = (d.length() / 12.).ceil().max(1.) as usize;
    let len2 = d.length_sq().max(0.0001);
    for i in 0..steps {
        let r = Rect::from_two_pos(
            a + d * (i as f32 / steps as f32),
            a + d * ((i + 1) as f32 / steps as f32),
        )
        .expand(radius + 1.);
        for y in r.min.y as u32..(r.max.y.ceil() as u32).min(img.height()) {
            for x in r.min.x as u32..(r.max.x.ceil() as u32).min(img.width()) {
                let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let t = ((p - a).dot(d) / len2).clamp(0., 1.);
                let k = (radius + 0.5 - p.distance(a + d * t)).clamp(0., 1.);
                if k > 0. {
                    blend(img.get_pixel_mut(x, y), color, k)
                }
            }
        }
    }
}
pub fn apply(
    img: &RgbaImage,
    tool: Tool,
    points: &[Pos2],
    width: f32,
    color: Color32,
) -> RgbaImage {
    let rect = Rect::from_two_pos(points[0], *points.last().unwrap());
    let x = (rect.min.x as u32).min(img.width() - 1);
    let y = (rect.min.y as u32).min(img.height() - 1);
    let end_x = (rect.max.x.ceil() as u32).clamp(x + 1, img.width());
    let end_y = (rect.max.y.ceil() as u32).clamp(y + 1, img.height());
    if tool == Tool::Crop {
        return imageops::crop_imm(img, x, y, end_x - x, end_y - y).to_image();
    }
    let mut out = img.clone();
    if matches!(tool, Tool::Highlight | Tool::Blackout) {
        for py in y..end_y {
            for px in x..end_x {
                let p = out.get_pixel_mut(px, py);
                if tool == Tool::Blackout {
                    *p = Rgba([0, 0, 0, 255])
                } else {
                    blend(p, color, 0.4)
                }
            }
        }
    } else {
        for pair in segments(tool, points, width) {
            line(&mut out, pair, width * 0.5, color)
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn white() -> RgbaImage {
        RgbaImage::from_pixel(100, 60, Rgba([255; 4]))
    }
    #[test]
    fn crop_undo_redo_and_branch() {
        let mut d = Document::new(white());
        let pts = [pos2(89., 55.), pos2(4., 7.)];
        d.replace(apply(&d.image, Tool::Crop, &pts, 4., Color32::BLACK));
        assert_eq!(d.image.dimensions(), (85, 48));
        d.undo();
        assert_eq!(*d.image, white());
        d.redo();
        assert_eq!(d.image.dimensions(), (85, 48));
        d.undo();
        d.replace(white());
        assert!(!d.can_redo());
    }
    #[test]
    fn blackout_is_opaque_and_bounded() {
        let img = apply(
            &white(),
            Tool::Blackout,
            &[pos2(10., 5.), pos2(110., 85.)],
            2.,
            Color32::RED,
        );
        assert_eq!(img[(99, 59)].0, [0, 0, 0, 255]);
        assert_eq!(img[(9, 5)].0, [255; 4]);
    }
    #[test]
    fn highlight_preserves_detail() {
        let img = apply(
            &white(),
            Tool::Highlight,
            &[pos2(1., 2.), pos2(80., 50.)],
            3.,
            Color32::RED,
        );
        assert_eq!(img[(4, 4)].0, [255, 153, 153, 255]);
    }
    #[test]
    fn strokes_are_clipped() {
        for tool in [Tool::Pen, Tool::Box, Tool::Arrow] {
            let img = apply(
                &white(),
                tool,
                &[pos2(0., 0.), pos2(99., 59.)],
                5.,
                Color32::BLUE,
            );
            assert_eq!(img[(99, 59)].0, [0, 0, 255, 255]);
        }
    }
}
