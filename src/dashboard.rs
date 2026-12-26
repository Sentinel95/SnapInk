use super::*;
use crate::recent::Capture;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
enum Confirm {
    Clear(u64),
    Replace(u64, bool),
}

#[derive(Default)]
pub(super) struct Dashboard {
    pub shown: bool,
    selected: Option<u64>,
    scroll_to_newest: bool,
    thumbs: HashMap<u64, TextureHandle>,
    preview: Option<(u64, TextureHandle)>,
    confirm: Option<Confirm>,
}
impl Dashboard {
    pub fn arrived(&mut self, id: u64, show: bool) {
        // A prompt for a different selection must never authorize this one.
        self.confirm = None;
        self.selected = Some(id);
        self.scroll_to_newest = true;
        self.preview = None;
        self.shown |= show;
    }
    pub fn close(&mut self) {
        self.shown = false;
        self.confirm = None;
        self.preview = None;
        self.thumbs.clear();
    }
    pub fn confirming(&self) -> bool {
        self.confirm.is_some()
    }
}

// Only the display textures are downsampled. Copy, OCR and edit use the original.
fn texture(ctx: &Context, shot: &Capture, limit: u32) -> TextureHandle {
    let limit = limit.min(ctx.input(|i| i.max_texture_side) as u32);
    let image = &shot.image;
    let (w, h) = image.dimensions();
    let longest = w.max(h);
    let scaled;
    let pixels = if longest > limit {
        scaled = image::imageops::thumbnail(
            image.as_ref(),
            (w * limit / longest).max(1),
            (h * limit / longest).max(1),
        );
        &scaled
    } else {
        image.as_ref()
    };
    let size = [pixels.width() as usize, pixels.height() as usize];
    ctx.load_texture(
        format!("capture-{}-{limit}", shot.id),
        ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()),
        TextureOptions::LINEAR,
    )
}
fn paint_image(ui: &Ui, tex: &TextureHandle, area: Rect) {
    let size = tex.resolution_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y).min(1.);
    let rect = Rect::from_center_size(area.center(), size * scale);
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    ui.painter()
        .rect_stroke(rect, 0, Stroke::new(1., edge(ui)), StrokeKind::Outside);
}

impl App {
    pub(super) fn edit_capture(&mut self, image: Arc<RgbaImage>, read: bool, ctx: &Context) {
        self.dashboard.close();
        self.settings_open = false;
        self.doc = Some(Document::from_capture(image));
        self.draft = None;
        self.invalidate();
        self.fit();
        if read {
            self.recognize(ctx);
        }
        ctx.request_repaint();
    }

    fn request_edit(&mut self, shot: &Capture, read: bool, ctx: &Context) {
        if self
            .doc
            .as_ref()
            .is_some_and(|d| d.can_undo() || d.can_redo())
            || self.ocr.is_some()
        {
            self.dashboard.confirm = Some(Confirm::Replace(shot.id, read));
        } else {
            self.edit_capture(shot.image.clone(), read, ctx);
        }
    }
    fn confirm_dashboard(&mut self, ctx: &Context, shots: &[Capture]) {
        let Some(action) = self.dashboard.confirm else {
            return;
        };
        let (title, hint, button) = match action {
            Confirm::Clear(_) => (
                "Clear recent captures?",
                "Remove these originals from Dashboard. Your editor and clipboard will stay as they are.",
                "Clear captures",
            ),
            Confirm::Replace(..) => (
                "Replace your current edit?",
                "Opening this original will discard your current changes, OCR panel and undo history. Cancel and go back to the editor to save first.",
                "Replace",
            ),
        };
        let mut accept = false;
        let mut cancel = false;
        let modal = Modal::new(Id::unique("dashboard prompt")).show(ctx, |ui| {
            ui.set_width(365.);
            ui.heading(title);
            ui.label(hint);
            ui.add_space(8.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                accept = primary(ui, button, vec2(90., 32.)).clicked();
                cancel = quiet(ui, "Cancel").clicked();
            });
        });
        if accept {
            self.dashboard.confirm = None;
            match action {
                Confirm::Clear(id) => {
                    self.recent.clear_through(id);
                    self.dashboard.close();
                    self.dashboard.shown = self.recent.len() > 0;
                    self.status = "Recent captures cleared".into();
                }
                Confirm::Replace(id, read) => {
                    if let Some(shot) = shots.iter().find(|s| s.id == id) {
                        self.edit_capture(shot.image.clone(), read, ctx);
                    } else {
                        self.status = "That capture is no longer available.".into();
                    }
                }
            }
        } else if cancel || modal.should_close() {
            self.dashboard.confirm = None;
        }
    }

    pub(super) fn dashboard_ui(&mut self, ui: &mut Ui) {
        let shots = self.recent.snapshot();
        let Some(first) = shots.first() else {
            self.dashboard.close();
            ui.ctx().request_repaint();
            return;
        };
        let ctx = ui.ctx().clone();
        let dash = &mut self.dashboard;
        dash.thumbs
            .retain(|id, _| shots.iter().any(|s| s.id == *id));
        if !shots.iter().any(|s| Some(s.id) == dash.selected) {
            dash.selected = Some(first.id);
        }
        let keys = !self.settings_open
            && self.draft.is_none()
            && !dash.confirming()
            && !ctx.egui_wants_keyboard_input();
        let mut edit = keys && ctx.input(|i| i.key_pressed(Key::Enter));
        let mut copy = keys
            && ctx.input(|i| {
                i.events.contains(&Event::Copy) || (i.modifiers.ctrl && i.key_pressed(Key::C))
            });
        if keys && self.doc.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            dash.close();
            ctx.request_repaint();
            return;
        }
        Panel::left("recent list")
            .exact_size(255.)
            .frame(Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Recent captures").strong().size(17.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet(ui, "Clear").clicked() {
                            dash.confirm = Some(Confirm::Clear(first.id));
                        }
                    });
                });
                ui.add_space(3.);
                let mut scroll = ScrollArea::vertical().auto_shrink([false, false]);
                if std::mem::take(&mut dash.scroll_to_newest) {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show(ui, |ui| {
                    for shot in &shots {
                        let (row, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::click());
                        if !ui.is_rect_visible(row) {
                            continue;
                        }
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            dash.selected = Some(shot.id);
                            edit |= resp.double_clicked();
                        }
                        let selected = dash.selected == Some(shot.id);
                        if selected || resp.hovered() {
                            ui.painter().rect_filled(
                                row,
                                8,
                                if selected { tint(ui) } else { surface(ui) },
                            );
                        }
                        let area = Rect::from_min_size(row.min + vec2(9., 10.), vec2(80., 52.));
                        let thumb = dash
                            .thumbs
                            .entry(shot.id)
                            .or_insert_with(|| texture(&ctx, shot, 160));
                        paint_image(ui, thumb, area);
                        let label = if shot.ocr {
                            format!("{}  OCR", shot.mode.label())
                        } else {
                            shot.mode.label().into()
                        };
                        let color = if selected {
                            accent(ui)
                        } else {
                            ui.visuals().text_color()
                        };
                        ui.painter().text(
                            row.min + vec2(100., 24.),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.5),
                            color,
                        );
                        ui.painter().text(
                            row.min + vec2(100., 47.),
                            Align2::LEFT_CENTER,
                            shot.clock(),
                            FontId::proportional(13.),
                            ui.visuals().weak_text_color(),
                        );
                    }
                });
            });
        let shot = shots
            .iter()
            .find(|s| Some(s.id) == dash.selected)
            .unwrap_or(first);
        let mut remove = false;
        let mut read = false;
        Frame::NONE.inner_margin(18).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Capture {}", shot.id))
                        .size(20.)
                        .strong(),
                );
                ui.add_space(6.);
                ui.weak(format!(
                    "{} x {} px",
                    shot.image.width(),
                    shot.image.height()
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    remove = quiet(ui, "Remove")
                        .on_hover_text("Remove this original from Dashboard")
                        .clicked();
                });
            });
            let (area, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), (ui.available_height() - 60.).max(40.)),
                Sense::hover(),
            );
            if dash.preview.as_ref().map(|p| p.0) != Some(shot.id) {
                dash.preview = Some((shot.id, texture(&ctx, shot, 1600)));
            }
            paint_image(ui, &dash.preview.as_ref().unwrap().1, area.shrink(10.));
            ui.add_space(5.);
            ui.horizontal(|ui| {
                edit |= primary(ui, "Edit capture", vec2(120., 35.))
                    .on_hover_text("Open original in the editor   Enter")
                    .clicked();
                copy |= ui
                    .button("Copy image")
                    .on_hover_text("Copy original   Ctrl+C")
                    .clicked();
                read = ui
                    .button("OCR")
                    .on_hover_text("Open in editor and read text")
                    .clicked();
            });
        });
        if remove {
            self.recent.remove(shot.id);
            dash.thumbs.remove(&shot.id);
            dash.preview = None;
            if self.recent.len() == 0 {
                dash.close();
            }
            self.status = "Capture removed".into();
        } else if edit || read {
            self.request_edit(shot, read, &ctx);
        } else if copy {
            self.status = match output::copy(output::Content::Image(&shot.image)) {
                Ok(()) => "Original image copied".into(),
                Err(e) => e,
            };
        }
        self.confirm_dashboard(&ctx, &shots);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use capture::Event as Notice;
    struct Session {
        ctx: Context,
        app: App,
        events: mpsc::Sender<Notice>,
    }
    impl Session {
        fn new() -> Self {
            let ctx = Context::default();
            install(&ctx);
            let (events, rx) = mpsc::channel();
            let app = App::with_events(0, Prefs::default(), recent::Recent::default(), rx);
            Self { ctx, app, events }
        }
        fn shot(&mut self, pixel: u8, background: bool, ocr: bool) {
            let image = Arc::new(RgbaImage::from_pixel(
                1800,
                900,
                image::Rgba([pixel, 30, 25, 255]),
            ));
            let id = self.app.recent.add(image, Mode::Free, ocr);
            self.events.send(Notice::Recent { id, background }).unwrap();
            self.app.process_events(&self.ctx);
        }
        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(790., 490.))),
                events,
                ..Default::default()
            };
            self.ctx.run_ui(input, |ui| self.app.render(ui))
        }
        fn gesture(&mut self, from: Pos2, to: Pos2) {
            self.frame(vec![Event::PointerMoved(from)]);
            for (pos, pressed) in [(from, true), (to, false)] {
                self.frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
        }
        fn click(&mut self, label: &str) {
            self.frame(vec![]);
            let output = self.frame(vec![]);
            let point = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing button {label}"));
            assert!(point.x < 790. && point.y < 490.);
            self.gesture(point, point);
        }
    }
    #[test]
    fn select_original_edit_and_resume_after_tray_capture() {
        let mut s = Session::new();
        s.shot(50, true, false);
        s.shot(100, true, true);
        assert_eq!(s.app.dashboard.selected, Some(2));
        s.click("Free capture  OCR");
        s.click("Edit capture");
        assert!(!s.app.dashboard.shown);
        let doc = s.app.doc.as_ref().unwrap();
        assert_eq!(doc.image.dimensions(), (1800, 900));
        assert_eq!(doc.image[(0, 0)][0], 100);
        // At minimum window size the toolbar has icons without text.
        s.frame(vec![]);
        let blackout = pos2(206., 123.);
        s.gesture(blackout, blackout);
        assert_eq!(s.app.tool, Tool::Blackout);
        s.gesture(pos2(350., 270.), pos2(420., 330.));
        let doc = s.app.doc.as_ref().unwrap();
        assert!(doc.can_undo());
        assert_eq!(doc.image[(900, 450)][0], 0);
        assert_eq!(s.app.recent.snapshot()[0].image[(900, 450)][0], 100);
        s.shot(150, false, false);
        assert!(!s.app.dashboard.shown);
        s.shot(200, true, false);
        assert!(s.app.dashboard.shown);
        s.click("Edit capture");
        assert!(s.app.dashboard.confirming());
        s.click("Cancel");
        s.click("Back to editor");
        assert!(!s.app.dashboard.shown);
        assert_eq!(s.app.doc.as_ref().unwrap().image[(900, 450)][0], 0);
        s.click("Undo");
        assert_eq!(s.app.doc.as_ref().unwrap().image[(900, 450)][0], 100);
    }
    #[test]
    fn new_capture_cancels_stale_prompt_and_replace_opens_latest() {
        let mut s = Session::new();
        s.app.load(RgbaImage::new(50, 50));
        s.app.doc.as_mut().unwrap().replace(RgbaImage::new(10, 10));
        s.shot(10, true, false);
        s.click("Edit capture");
        assert!(s.app.dashboard.confirming());
        s.shot(20, true, false);
        assert!(!s.app.dashboard.confirming());
        assert_eq!(s.app.doc.as_ref().unwrap().image.dimensions(), (10, 10));
        s.click("Edit capture");
        s.click("Replace");
        assert!(!s.app.dashboard.shown);
        let doc = s.app.doc.as_ref().unwrap();
        assert_eq!(doc.image[(0, 0)][0], 20);
        assert!(!doc.can_undo());
    }
    #[test]
    fn older_shot_remove_and_clear_using_dashboard_buttons() {
        let mut s = Session::new();
        s.shot(1, true, true);
        s.shot(2, true, false);
        s.click("Free capture  OCR");
        assert_eq!(s.app.dashboard.selected, Some(1));
        s.click("Remove");
        assert_eq!(s.app.recent.snapshot()[0].id, 2);
        assert_eq!(s.app.recent.len(), 1);
        s.click("Clear");
        assert!(s.app.dashboard.confirming());
        s.click("Clear captures");
        assert!(!s.app.dashboard.shown);
        assert_eq!(s.app.recent.len(), 0);
        assert!(s.app.dashboard.thumbs.is_empty());
        assert!(s.app.dashboard.preview.is_none());
    }
}
