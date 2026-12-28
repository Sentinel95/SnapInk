use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use image::{Rgba, RgbaImage, imageops};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Move,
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
            Self::Move => "Move",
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
type Point = (u32, u32);

#[derive(Clone)]
enum Layer {
    Text {
        at: Point,
        mask: Arc<image::GrayImage>,
        text: Option<Arc<str>>,
        size: i32,
        color: [u8; 4],
    },
    Stroke {
        offset: Vec2,
        bounds: Rect,
        tool: Tool,
        points: Arc<[Pos2]>,
        width: f32,
        color: Color32,
    },
}
impl Layer {
    fn bounds(&self) -> Rect {
        match self {
            Self::Text { at, mask, .. } => Rect::from_min_size(
                pos2(at.0 as f32, at.1 as f32),
                vec2(mask.width() as f32, mask.height() as f32),
            ),
            Self::Stroke { bounds, .. } => *bounds,
        }
    }
    fn hit(&self, point: Pos2, tolerance: f32) -> bool {
        let Self::Stroke { tool, points, width, offset, bounds, .. } = self else {
            return self.bounds().contains(point);
        };
        if matches!(tool, Tool::Highlight | Tool::Blackout) {
            return bounds.contains(point);
        }
        if !bounds.expand(tolerance).contains(point) {
            return false;
        }
        // Prefer a visible line when several unselected bounds overlap.
        let q = point + *offset;
        segments(*tool, points, *width).into_iter().any(|[a, b]| {
            let d = b - a;
            let t = ((q - a).dot(d) / d.length_sq().max(0.0001)).clamp(0., 1.);
            q.distance(a + d * t) <= *width * 0.5 + tolerance
        })
    }
    fn paint(&self, img: &mut RgbaImage, origin: Point) {
        match self {
            Self::Text { at, mask, color, .. } => crate::native::paint_mask(
                img,
                mask,
                (at.0 as i32 - origin.0 as i32, at.1 as i32 - origin.1 as i32),
                *color,
            ),
            Self::Stroke {
                offset,
                bounds,
                tool,
                points,
                width,
                color,
            } => {
                let patch = vec2(origin.0 as f32, origin.1 as f32);
                let clip = bounds.translate(-patch).intersect(image_rect(img));
                if !clip.is_positive() {
                    return;
                }
                if matches!(tool, Tool::Highlight | Tool::Blackout) {
                    for y in clip.min.y as u32..clip.max.y as u32 {
                        for x in clip.min.x as u32..clip.max.x as u32 {
                            let p = img.get_pixel_mut(x, y);
                            if *tool == Tool::Blackout {
                                *p = Rgba([0, 0, 0, 255]);
                            } else {
                                blend(p, *color, 0.4);
                            }
                        }
                    }
                } else {
                    for pair in segments(*tool, points, *width) {
                        line(img, pair, *width * 0.5, *color, patch + *offset, clip);
                    }
                }
            }
        }
    }
}

#[derive(Clone)]
struct Scene {
    base: Arc<RgbaImage>,
    // Keep paint order so later blackouts, highlights and arrows still cover text.
    layers: Vec<Layer>,
}
impl Scene {
    fn new(base: Arc<RgbaImage>) -> Self {
        Self {
            base,
            layers: vec![],
        }
    }
    fn composite(&self) -> Arc<RgbaImage> {
        if self.layers.is_empty() {
            return self.base.clone();
        }
        let mut out = (*self.base).clone();
        for layer in &self.layers {
            layer.paint(&mut out, (0, 0));
        }
        Arc::new(out)
    }
    fn crop(&mut self, points: &[Pos2]) {
        let (x, y, w, h) = crop_rect(&self.base, points);
        self.base = Arc::new(imageops::crop_imm(self.base.as_ref(), x, y, w, h).to_image());
        self.layers.retain_mut(|layer| match layer {
            Layer::Text { at, mask, text, .. } => {
                // Only keep pixels inside the crop, even if the user moves the label later.
                let left = at.0.max(x);
                let top = at.1.max(y);
                let right = (at.0 + mask.width()).min(x + w);
                let bottom = (at.1 + mask.height()).min(y + h);
                if left >= right || top >= bottom {
                    return false;
                }
                if (right - left, bottom - top) != mask.dimensions() {
                    // A clipped label must never reveal cropped text when reopened.
                    *text = None;
                    *mask = Arc::new(
                        imageops::crop_imm(
                            mask.as_ref(),
                            left - at.0,
                            top - at.1,
                            right - left,
                            bottom - top,
                        )
                        .to_image(),
                    );
                    if !mask.iter().any(|v| *v != 0) {
                        return false;
                    }
                }
                *at = (left - x, top - y);
                true
            }
            Layer::Stroke { offset, bounds, .. } => {
                let shift = vec2(x as f32, y as f32);
                *offset += shift;
                *bounds = bounds.translate(-shift).intersect(image_rect(&self.base));
                bounds.is_positive()
            }
        });
    }
}

pub struct Document {
    // Flattened export for canvas, clipboard, PNG and OCR. History shares layer data.
    pub image: Arc<RgbaImage>,
    scene: Scene,
    past: VecDeque<Scene>,
    future: Vec<Scene>,
}

impl Document {
    pub fn new(img: RgbaImage) -> Self {
        Self::from_capture(Arc::new(img))
    }
    pub fn from_capture(image: Arc<RgbaImage>) -> Self {
        Self {
            scene: Scene::new(image.clone()),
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
    fn commit(&mut self, scene: Scene) {
        self.image = scene.composite();
        self.record(scene);
    }
    fn record(&mut self, scene: Scene) {
        self.future.clear();
        self.past
            .push_back(std::mem::replace(&mut self.scene, scene));
        // Shared backgrounds and label masks only count once against the undo budget.
        let mut bytes = 0usize;
        let mut seen = std::collections::HashSet::new();
        let mut keep = 0;
        for state in self.past.iter().rev().take(40) {
            if seen.insert(state.base.as_ptr() as usize) {
                bytes += state.base.len();
            }
            for layer in &state.layers {
                let (ptr, size) = match layer {
                    Layer::Text { mask, .. } => (mask.as_ptr() as usize, mask.len()),
                    Layer::Stroke { points, .. } => (
                        points.as_ptr() as usize,
                        std::mem::size_of_val(points.as_ref()),
                    ),
                };
                if seen.insert(ptr) {
                    bytes += size;
                }
            }
            if keep > 0 && bytes > 192 * 1024 * 1024 {
                break;
            }
            keep += 1;
        }
        self.past.drain(..self.past.len() - keep);
    }
    #[cfg(test)]
    pub fn replace(&mut self, img: RgbaImage) {
        self.commit(Scene::new(Arc::new(img)));
    }
    pub fn undo(&mut self) {
        if let Some(prev) = self.past.pop_back() {
            self.future.push(std::mem::replace(&mut self.scene, prev));
            self.image = self.scene.composite();
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.future.pop() {
            self.past
                .push_back(std::mem::replace(&mut self.scene, next));
            self.image = self.scene.composite();
        }
    }
    pub fn draw(&mut self, tool: Tool, points: &[Pos2], width: f32, color: Color32) {
        let mut next = self.scene.clone();
        if matches!(tool, Tool::Text | Tool::Move) || points.is_empty() {
            return;
        }
        if tool == Tool::Crop {
            next.crop(points);
            self.commit(next);
        } else {
            let bounds = if matches!(tool, Tool::Highlight | Tool::Blackout) {
                Rect::from_two_pos(points[0], *points.last().unwrap())
            } else {
                let mut area = Rect::NOTHING;
                for [a, b] in segments(tool, points, width) {
                    area.extend_with(a);
                    area.extend_with(b);
                }
                area.expand(width * 0.5 + 0.5)
            };
            let bounds = Rect::from_min_max(bounds.min.floor(), bounds.max.ceil())
                .intersect(image_rect(&self.image));
            if !bounds.is_positive() {
                return;
            }
            let layer = Layer::Stroke {
                offset: Vec2::ZERO,
                bounds,
                tool,
                points: Arc::from(points),
                width,
                color,
            };
            // Appending a stroke only needs the new pixels. Replay layers for moves and history.
            layer.paint(Arc::make_mut(&mut self.image), (0, 0));
            next.layers.push(layer);
            self.record(next);
        }
    }
    pub fn add_label(
        &mut self,
        at: Point,
        text: &str,
        size: i32,
        color: [u8; 4],
    ) -> Result<(), String> {
        let (w, h) = self.image.dimensions();
        let mask = crate::native::text_mask(text, size, w, h)?;
        let at = (at.0.min(w - mask.width()), at.1.min(h - mask.height()));
        let mut next = self.scene.clone();
        next.layers.push(Layer::Text {
            at,
            mask: Arc::new(mask),
            text: Some(Arc::from(text)),
            size,
            color,
        });
        self.commit(next);
        Ok(())
    }
    pub fn layer_bounds(&self, index: usize) -> Option<Rect> {
        self.scene.layers.get(index).map(Layer::bounds)
    }
    pub fn label_text(&self, index: usize) -> Option<(Option<&str>, i32)> {
        match self.scene.layers.get(index)? {
            Layer::Text { text, size, .. } => Some((text.as_deref(), *size)),
            _ => None,
        }
    }
    pub fn last_label(&self) -> Option<usize> {
        let index = self.scene.layers.len().checked_sub(1)?;
        self.label_text(index).map(|_| index)
    }
    pub fn edit_label(&mut self, index: usize, value: &str, font: i32) -> Result<(), String> {
        let mut next = self.scene.clone();
        let Some(Layer::Text { at, mask, text, size, .. }) = next.layers.get_mut(index) else {
            return Err("This label is no longer available.".into());
        };
        if text.as_deref() == Some(value) && *size == font {
            return Ok(());
        }
        let (w, h) = self.image.dimensions();
        let replacement = crate::native::text_mask(value, font, w, h)?;
        *at = (at.0.min(w - replacement.width()), at.1.min(h - replacement.height()));
        *mask = Arc::new(replacement);
        *text = Some(Arc::from(value));
        *size = font;
        self.commit(next);
        Ok(())
    }
    pub fn delete_layer(&mut self, index: usize) -> bool {
        if self.layer_bounds(index).is_none() {
            return false;
        }
        let mut next = self.scene.clone();
        next.layers.remove(index);
        self.commit(next);
        true
    }
    pub fn hit_label(&self, point: Pos2) -> Option<(usize, Rect)> {
        self.scene
            .layers
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, l)| {
                if !matches!(l, Layer::Text { .. }) { return None; }
                let r = l.bounds();
                r.contains(point).then_some((i, r))
            })
    }
    pub fn hit_layer(
        &self,
        point: Pos2,
        tolerance: f32,
        selected: Option<usize>,
    ) -> Option<(usize, Rect)> {
        // The active rectangle owns the full drag area, including the drawn outline.
        if let Some(index) = selected
            && let Some(bounds) = self.layer_bounds(index)
            && bounds.expand(tolerance).contains(point)
        {
            return Some((index, bounds));
        }
        let mut fallback = None;
        for (index, layer) in self.scene.layers.iter().enumerate().rev() {
            let bounds = layer.bounds();
            if !bounds.expand(tolerance).contains(point) {
                continue;
            }
            if layer.hit(point, tolerance) {
                return Some((index, bounds));
            }
            // Empty space inside a shape still grabs its topmost enclosing box.
            fallback.get_or_insert((index, bounds));
        }
        fallback
    }
    pub fn move_layer(&mut self, index: usize, point: Point) -> bool {
        let Some(bounds) = self.layer_bounds(index) else { return false };
        let max = image_rect(&self.image).size() - bounds.size();
        let dest = (point.0.min(max.x as u32), point.1.min(max.y as u32));
        let delta = pos2(dest.0 as f32, dest.1 as f32) - bounds.min;
        if delta == Vec2::ZERO { return false; }
        let mut next = self.scene.clone();
        match &mut next.layers[index] {
            Layer::Text { at, .. } => *at = dest,
            Layer::Stroke { offset, bounds, .. } => {
                *offset -= delta;
                *bounds = bounds.translate(delta);
            }
        }
        self.commit(next);
        true
    }

    // Recompose only the small patches at the old and new positions during a drag.
    // The committed image and its history remain untouched until release.
    pub fn layer_patch(&self, index: usize, destination: Option<Point>) -> RgbaImage {
        let bounds = self.scene.layers[index].bounds();
        let at = (bounds.min.x as u32, bounds.min.y as u32);
        let origin = destination.unwrap_or(at);
        let mut out = imageops::crop_imm(
            self.scene.base.as_ref(),
            origin.0,
            origin.1,
            bounds.width() as u32,
            bounds.height() as u32,
        )
        .to_image();
        for (i, layer) in self.scene.layers.iter().enumerate() {
            if i != index {
                layer.paint(&mut out, origin);
            } else if destination.is_some() {
                layer.paint(&mut out, at);
            }
        }
        out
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

fn image_rect(img: &RgbaImage) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(img.width() as f32, img.height() as f32))
}
fn line(img: &mut RgbaImage, [a, b]: [Pos2; 2], radius: f32, color: Color32, origin: Vec2, clip: Rect) {
    let d = b - a;
    let steps = (d.length() / 12.).ceil().max(1.) as usize;
    let len2 = d.length_sq().max(0.0001);
    for i in 0..steps {
        let r = Rect::from_two_pos(
            a + d * (i as f32 / steps as f32),
            a + d * ((i + 1) as f32 / steps as f32),
        )
        .expand(radius + 1.)
        .translate(-origin).intersect(clip);
        for y in r.min.y as u32..(r.max.y.ceil() as u32).min(img.height()) {
            for x in r.min.x as u32..(r.max.x.ceil() as u32).min(img.width()) {
                let p = pos2(x as f32 + 0.5, y as f32 + 0.5) + origin;
                let t = ((p - a).dot(d) / len2).clamp(0., 1.);
                let k = (radius + 0.5 - p.distance(a + d * t)).clamp(0., 1.);
                if k > 0. {
                    blend(img.get_pixel_mut(x, y), color, k)
                }
            }
        }
    }
}
fn crop_rect(img: &RgbaImage, points: &[Pos2]) -> (u32, u32, u32, u32) {
    let rect = Rect::from_two_pos(points[0], *points.last().unwrap());
    let x = (rect.min.x as u32).min(img.width() - 1);
    let y = (rect.min.y as u32).min(img.height() - 1);
    let end_x = (rect.max.x.ceil() as u32).clamp(x + 1, img.width());
    let end_y = (rect.max.y.ceil() as u32).clamp(y + 1, img.height());
    (x, y, end_x - x, end_y - y)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apply(
        img: &RgbaImage,
        tool: Tool,
        points: &[Pos2],
        width: f32,
        color: Color32,
    ) -> RgbaImage {
        let mut d = Document::new(img.clone());
        d.draw(tool, points, width, color);
        (*d.image).clone()
    }
    fn white() -> RgbaImage {
        RgbaImage::from_pixel(100, 60, Rgba([255; 4]))
    }
    #[test]
    fn every_stroke_moves_as_one_layer_and_keeps_its_pixels() {
        for tool in [Tool::Arrow, Tool::Box, Tool::Pen, Tool::Highlight, Tool::Blackout] {
            let mut d = Document::new(white());
            d.draw(tool, &[pos2(10., 7.), pos2(22., 14.), pos2(37., 24.)], 3., Color32::RED);
            let original = d.image.clone();
            let bounds = d.layer_bounds(0).unwrap();
            let dest = (57, 31);
            let preview = d.layer_patch(0, Some(dest));
            assert!(d.move_layer(0, dest));
            let moved = d.image.clone();
            assert_eq!(preview, imageops::crop_imm(&*moved, dest.0, dest.1, preview.width(), preview.height()).to_image(), "{tool:?}");
            assert_eq!(preview, imageops::crop_imm(&*original, bounds.min.x as u32, bounds.min.y as u32, preview.width(), preview.height()).to_image());
            assert_eq!(moved[(10, 7)], Rgba([255; 4]));
            d.undo();
            assert_eq!(d.image, original);
            d.redo();
            assert_eq!(d.image, moved);
            assert!(d.delete_layer(0));
            assert_eq!(*d.image, white());
        }
    }

    #[test]
    fn hit_test_grabs_interiors_and_prioritizes_selection_then_ink() {
        let mut d = Document::new(white());
        d.draw(Tool::Pen, &[pos2(10., 25.), pos2(80., 25.)], 2., Color32::BLUE);
        d.draw(Tool::Box, &[pos2(20., 5.), pos2(65., 50.)], 3., Color32::RED);
        assert_eq!(d.hit_layer(pos2(20., 25.), 2., None).unwrap().0, 1);
        assert_eq!(d.hit_layer(pos2(35., 25.), 2., None).unwrap().0, 0);
        assert_eq!(d.hit_layer(pos2(35., 35.), 2., None).unwrap().0, 1);
        assert_eq!(d.hit_layer(pos2(35., 25.), 2., Some(1)).unwrap().0, 1);
        let bounds = d.layer_bounds(1).unwrap();
        for p in [bounds.left_top(), bounds.right_bottom(), bounds.center(), bounds.left_center() - vec2(2., 0.)] {
            assert_eq!(d.hit_layer(p, 3., Some(1)).unwrap().0, 1);
        }
        assert!(d.hit_layer(pos2(95., 55.), 2., Some(1)).is_none());
        d.draw(Tool::Blackout, &[pos2(10., 5.), pos2(60., 50.)], 1., Color32::BLACK);
        assert_eq!(d.hit_layer(pos2(20., 25.), 2., None).unwrap().0, 2);
        d.move_layer(0, (0, 19));
        assert_eq!(d.image[(23, 21)], Rgba([0, 0, 0, 255]));
    }

    #[test]
    fn moving_a_cropped_stroke_never_restores_discarded_pixels() {
        let mut d = Document::new(white());
        d.draw(Tool::Pen, &[pos2(0., 20.), pos2(55., 20.)], 3., Color32::RED);
        d.draw(Tool::Crop, &[pos2(30., 0.), pos2(100., 60.)], 1., Color32::BLACK);
        assert!(d.move_layer(0, (15, 10)));
        assert_eq!(d.image[(14, 12)], Rgba([255; 4]));
        assert_eq!(d.image[(15, 12)], Rgba([255, 0, 0, 255]));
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

    fn page() -> RgbaImage {
        RgbaImage::from_fn(520, 260, |x, y| {
            Rgba([(x % 250) as u8, (y % 250) as u8, 140, 255])
        })
    }

    #[test]
    fn drag_preview_matches_export_even_through_overlapping_annotations() {
        let mut doc = Document::new(page());
        doc.add_label((13, 15), "A & B\nline 2", 30, [255, 60, 40, 255])
            .unwrap();
        doc.add_label((220, 80), "Other label", 32, [100, 230, 25, 255])
            .unwrap();
        doc.draw(
            Tool::Highlight,
            &[pos2(210., 60.), pos2(400., 115.)],
            5.,
            Color32::YELLOW,
        );
        doc.draw(
            Tool::Blackout,
            &[pos2(272., 78.), pos2(302., 126.)],
            1.,
            Color32::BLACK,
        );
        doc.draw(
            Tool::Arrow,
            &[pos2(206., 40.), pos2(400., 174.)],
            3.,
            Color32::WHITE,
        );
        let original = doc.image.clone();
        let (id, rect) = doc.hit_label(pos2(18., 19.)).unwrap();
        let erased = doc.layer_patch(id, None);
        let moved = doc.layer_patch(id, Some((235, 73)));
        assert!(doc.move_layer(id, (235, 73)));
        let exported = doc.image.clone();
        assert_eq!(rect.width() as u32, erased.width());
        assert_eq!(
            erased,
            imageops::crop_imm(exported.as_ref(), 13, 15, erased.width(), erased.height())
                .to_image()
        );
        assert_eq!(
            moved,
            imageops::crop_imm(exported.as_ref(), 235, 73, moved.width(), moved.height())
                .to_image()
        );
        assert_eq!(doc.hit_label(pos2(244., 85.)).unwrap().0, 1);
        assert_eq!(doc.image[(275, 80)], Rgba([0, 0, 0, 255]));
        doc.undo();
        assert_eq!(doc.image, original);
        assert!(!doc.move_layer(id, (13, 15)));
        assert!(doc.can_redo());
        doc.redo();
        assert_eq!(doc.image, exported);
        let mut png = std::io::Cursor::new(Vec::new());
        doc.image
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(
            image::load_from_memory(&png.into_inner())
                .unwrap()
                .into_rgba8(),
            *exported
        );
    }
    #[test]
    fn crop_retains_moveable_text_and_discards_clipped_pixels() {
        let mut d = Document::new(page());
        d.add_label((20, 25), "Keep this", 30, [255, 0, 0, 255])
            .unwrap();
        d.add_label((401, 15), "Gone", 20, [255, 255, 255, 255])
            .unwrap();
        d.draw(
            Tool::Box,
            &[pos2(10., 14.), pos2(180., 92.)],
            4.,
            Color32::BLACK,
        );
        let original = d.image.clone();
        let before = d.hit_label(pos2(30., 30.)).unwrap().1;
        d.draw(
            Tool::Crop,
            &[pos2(40., 10.), pos2(330., 215.)],
            0.,
            Color32::WHITE,
        );
        assert_eq!(
            *d.image,
            imageops::crop_imm(original.as_ref(), 40, 10, 290, 205).to_image()
        );
        let (index, rect) = d.hit_label(pos2(1., 28.)).unwrap();
        assert_eq!(d.label_text(index), Some((None, 30)));
        assert_eq!(before.width() - 20., rect.width());
        assert_eq!(d.scene.layers.len(), 2);
        let cropped = d.image.clone();
        assert!(d.move_layer(index, (50, 120)));
        assert_eq!(
            d.hit_label(pos2(51., 121.)).unwrap().1.width(),
            rect.width()
        );
        d.undo();
        assert_eq!(cropped, d.image);
        d.undo();
        assert_eq!(original, d.image);
        assert!(d.hit_label(pos2(405., 23.)).is_some());
    }
    #[test]
    fn editing_keeps_color_position_and_overlay_order() {
        let mut d = Document::new(page());
        let red = [245, 10, 10, 255];
        let cover = [pos2(30., 24.), pos2(64., 60.)];
        d.add_label((15, 20), "Before", 25, red).unwrap();
        d.draw(Tool::Blackout, &cover, 1., Color32::BLACK);
        let original = d.image.clone();
        assert!(!d.delete_layer(2));
        assert!(d.edit_label(1, "Wrong", 24).is_err());
        assert!(d.edit_label(0, &"X\n".repeat(100), 100).is_err());
        assert_eq!(original, d.image);
        d.edit_label(0, "After", 32).unwrap();
        let mut expected = Document::new(page());
        expected.add_label((15, 20), "After", 32, red).unwrap();
        expected.draw(Tool::Blackout, &cover, 1., Color32::BLACK);
        assert_eq!(d.image, expected.image);
        d.edit_label(0, "After", 32).unwrap();
        d.undo();
        assert_eq!(d.image, original);
        assert_eq!(d.label_text(0), Some((Some("Before"), 25)));
        d.redo();
        assert_eq!(d.image, expected.image);
    }
    #[test]
    fn repeated_moves_do_not_resample_text_or_modify_background() {
        let mut d = Document::new(page());
        d.add_label((519, 259), "Move me", 28, [20, 40, 190, 255])
            .unwrap();
        let (id, bounds) = d.hit_label(pos2(519., 259.)).unwrap();
        assert_eq!(bounds.max, pos2(520., 260.));
        let expected = d.image.clone();
        for n in 0..55 {
            assert!(d.move_layer(id, (n * 3, n)));
        }
        assert!(d.move_layer(id, (u32::MAX, u32::MAX)));
        assert_eq!(d.image, expected);
        assert_eq!(d.past.len(), 40);
        d.undo();
        assert!(d.move_layer(id, (10, 40)));
        assert!(!d.can_redo());
        assert_eq!(d.image[(519, 259)], page()[(519, 259)]);
    }
    #[test]
    fn oversized_label_preserves_pixels_and_history() {
        let mut d = Document::new(white());
        assert!(
            d.add_label((80, 40), "Cannot fit", 144, [0, 0, 0, 255])
                .is_err()
        );
        assert!(!d.can_undo());
        assert_eq!(*d.image, white());
    }
}
