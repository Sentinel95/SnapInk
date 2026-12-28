use super::*;
use crate::{recent::Capture, viewer::Target};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
enum Confirm {
    #[cfg(windows)]
    Languages(u64),
    Choose(u64),
    Clear(u64),
    Replace(u64, bool),
}

#[derive(Default)]
pub(super) struct Dashboard {
    pub shown: bool,
    pub(super) selected: Option<u64>,
    scroll_to_newest: bool,
    thumbs: HashMap<u64, TextureHandle>,
    preview: Option<(u64, bool, TextureHandle)>,
    confirm: Option<Confirm>,
    #[cfg(windows)]
    english: crate::english::Preview,
    #[cfg(windows)]
    view_id: Option<u64>,
    #[cfg(windows)]
    image_view: ImageView,
    #[cfg(all(test, windows))]
    save_destination: Option<std::path::PathBuf>,
    #[cfg(windows)]
    target: usize,
    #[cfg(windows)]
    source: crate::ocr::Tag,
}
impl Dashboard {
    pub fn arrived(&mut self, id: u64, show: bool) {
        // A prompt for a different selection must never authorize this one.
        self.confirm = None;
        #[cfg(windows)]
        {
            self.view_id = None;
            self.english = Default::default();
        }
        self.selected = Some(id);
        self.scroll_to_newest = true;
        self.preview = None;
        self.shown |= show;
    }
    pub fn close(&mut self) {
        self.shown = false;
        self.confirm = None;
        #[cfg(windows)]
        {
            self.view_id = None;
            self.english = Default::default();
        }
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
#[cfg(windows)]
struct ImageView {
    zoom: f32,
    pan: Vec2,
}

#[cfg(windows)]
impl Default for ImageView {
    fn default() -> Self {
        Self { zoom: 1., pan: Vec2::ZERO }
    }
}

#[cfg(windows)]
impl ImageView {
    fn zoom_by(&mut self, factor: f32, anchor: Vec2) {
        let next = (self.zoom * factor).clamp(1., 16.);
        self.pan = anchor - (anchor - self.pan) * (next / self.zoom);
        self.zoom = next;
    }

    fn controls(&mut self, ui: &mut Ui) {
        if ui.add_enabled(self.zoom > 1., Button::new("−")).on_hover_text("Zoom out").clicked() {
            self.zoom_by(0.8, Vec2::ZERO);
        }
        ui.monospace(format!("{:.2}×", self.zoom));
        if ui.add_enabled(self.zoom < 16., Button::new("+")).on_hover_text("Zoom in").clicked() {
            self.zoom_by(1.25, Vec2::ZERO);
        }
        if ui.button("Fit").on_hover_text("Reset zoom and position").clicked() {
            *self = Self::default();
        }
    }

    fn paint(&mut self, ui: &Ui, tex: &TextureHandle, area: Rect, response: &Response) {
        if response.hovered() {
            // Only consume new wheel movement. Smoothed momentum can otherwise
            // keep zooming after a direction change or a click on Fit.
            let delta = ui.input(|i| i.events.iter().map(|event| {
                match event {
                    Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.command => {
                        delta.y * match unit {
                            MouseWheelUnit::Point => 1.,
                            MouseWheelUnit::Line => 40.,
                            MouseWheelUnit::Page => area.height(),
                        }
                    }
                    _ => 0.,
                }
            }).sum::<f32>());
            if delta != 0. {
                let cursor = response.hover_pos().unwrap_or(area.center());
                self.zoom_by((delta * 0.003).exp(), cursor - area.center());
            }
        }
        if self.zoom > 1. {
            if response.dragged_by(PointerButton::Primary) {
                self.pan += response.drag_delta();
            }
            response.clone().on_hover_cursor(if response.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
        let size = tex.resolution_vec2();
        let fit = (area.width() / size.x).min(area.height() / size.y).min(1.);
        let scaled = size * (fit * self.zoom);
        let bound = ((scaled - area.size()) * 0.5).max(Vec2::ZERO);
        self.pan = self.pan.clamp(-bound, bound);
        let rect = Rect::from_center_size(area.center() + self.pan, scaled);
        let painter = ui.painter_at(area);
        painter.image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
        painter.rect_stroke(rect, 0, Stroke::new(1., edge(ui)), StrokeKind::Outside);
    }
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

#[cfg(windows)]
fn translate_button(ui: &mut Ui) -> Response {
    // Draw the language mark as strokes so it also works without a CJK UI font.
    let label = "Translate to English";
    let font = TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, ui.visuals().text_color());
    let response = ui.add(Button::new("").min_size(vec2(galley.size().x + 49., 32.)));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let origin = response.rect.left_center() + vec2(10., -10.);
    let p = |x, y| origin + vec2(x, y);
    let pen = Stroke::new(1.6, accent(ui));
    let line = |a, b| {
        ui.painter().line_segment([a, b], pen);
    };
    line(p(6., 0.), p(7., 2.));
    line(p(0., 4.), p(13., 4.));
    line(p(10., 4.), p(7., 10.));
    line(p(7., 10.), p(1., 15.));
    line(p(3., 6.), p(9., 13.));
    line(p(11., 19.), p(15.5, 8.));
    line(p(15.5, 8.), p(20., 19.));
    line(p(13., 15.), p(18., 15.));
    ui.painter().galley(
        p(28., 10. - galley.size().y * 0.5),
        galley,
        ui.visuals().text_color(),
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Translate this image offline using automatic OCR")
}

#[derive(Clone, Copy)]
enum Command {
    #[cfg(windows)]
    English,
    #[cfg(windows)]
    CopyEnglish,
    #[cfg(windows)]
    SaveImage,
    Choose,
    Open(Target),
    Edit,
    Original,
    Copy,
    Read,
    Remove,
}

fn capture_menu(resp: &Response, id: u64, preview: bool, editing: bool) -> Option<Command> {
    let mut action = None;
    // Scrolling and new captures can change row indices while a menu is open.
    Popup::context_menu(resp)
        .id(Id::unique(("capture menu", id, preview)))
        .show(|ui| {
            ui.set_min_width(188.);
            ui.spacing_mut().interact_size.y = 30.;
            let mut item = |ui: &mut Ui, title: &str, command| {
                if ui.button(title).clicked() {
                    action = Some(command);
                    ui.close();
                }
            };
            item(ui, "Open in default viewer", Command::Open(Target::Default));
            item(ui, "Open with...", Command::Choose);
            ui.separator();
            if editing {
                item(ui, "Resume editing", Command::Edit);
                item(ui, "Edit original...", Command::Original);
            } else {
                item(ui, "Edit capture", Command::Edit);
            }
            item(ui, "Copy image", Command::Copy);
            item(ui, "Extract text (OCR)", Command::Read);
            #[cfg(windows)]
            item(ui, "Translate to English", Command::English);
            ui.separator();
            item(ui, "Remove from history", Command::Remove);
        });
    action
}

impl App {
    pub(super) fn edit_capture(&mut self, image: Arc<RgbaImage>, read: bool, ctx: &Context) {
        self.dashboard.close();
        self.settings_open = false;
        self.editing_id = self
            .recent
            .snapshot()
            .iter()
            .find(|s| Arc::ptr_eq(&s.image, &image))
            .map(|s| s.id);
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
            #[cfg(windows)]
            Confirm::Languages(_) => (
                "Translate offline",
                "Auto reads Chinese and your default Windows OCR language. For other scripts, select an installed recognizer. Translation runs on this PC.",
                "Translate",
            ),
            Confirm::Choose(_) => (
                "Open with",
                "Open a temporary PNG of the original capture. Your default app stays the same.",
                "",
            ),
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
        let mut target = Target::Default;
        let mut cancel = false;
        let modal = Modal::new(Id::unique("dashboard prompt")).show(ctx, |ui| {
            ui.set_width(365.);
            ui.heading(title);
            #[cfg(windows)]
            if matches!(action, Confirm::Languages(_)) {
                crate::offline::pack_controls(ui, self.hwnd);
                ui.separator();
                if crate::offline::installed() {
                    ui.label("Read text using");
                    ComboBox::from_id_salt("translation OCR")
                        .width(340.)
                        .selected_text(self.dashboard.source.label())
                        .show_ui(ui, |ui| {
                            for (tag, name) in crate::ocr::languages() {
                                ui.selectable_value(&mut self.dashboard.source, tag, name);
                            }
                        });
                    ui.add_space(6.);
                    ui.label("Translate to");
                    let targets = crate::offline::TARGETS;
                    ComboBox::from_id_salt("translation language")
                        .width(340.)
                        .selected_text(targets[self.dashboard.target])
                        .show_ui(ui, |ui| {
                            for (i, &name) in targets.iter().enumerate() {
                                ui.selectable_value(&mut self.dashboard.target, i, name);
                            }
                        });
                    ui.add_space(8.);
                }
            }
            #[cfg(windows)]
            if matches!(action, Confirm::Languages(_)) && !crate::offline::installed() {
                ui.weak(
                    "Without the pack, Translate to English uses the basic Chinese dictionary.",
                );
                cancel = quiet(ui, "Cancel").clicked();
                return;
            }
            ui.label(hint);
            ui.add_space(8.);
            let choosing = matches!(action, Confirm::Choose(_));
            if choosing {
                if self.viewer.apps.is_empty() {
                    ui.weak("The system did not list any other PNG viewers.");
                }
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 225.).clamp(98., 320.))
                    .show(ui, |ui| {
                        for (index, (name, _)) in self.viewer.apps.iter().enumerate() {
                            if ui
                                .add_sized([ui.available_width(), 34.], Button::new(name))
                                .clicked()
                            {
                                target = Target::App(index);
                                accept = true;
                            }
                        }
                    });
                ui.add_space(8.);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if choosing {
                    accept |= primary(ui, "Use default viewer", vec2(150., 32.)).clicked();
                } else {
                    accept = primary(ui, button, vec2(90., 32.)).clicked();
                }
                cancel = quiet(ui, "Cancel").clicked();
            });
        });
        if accept {
            self.dashboard.confirm = None;
            match action {
                #[cfg(windows)]
                Confirm::Languages(id) => {
                    if self.dashboard.selected == Some(id)
                        && let Some(shot) = shots.iter().find(|s| s.id == id)
                    {
                        self.dashboard.preview = None;
                        self.status = match self.dashboard.english.begin(
                            id,
                            shot.image.clone(),
                            Some((self.dashboard.source, self.dashboard.target)),
                        ) {
                            Ok(()) => "Translating offline...".into(),
                            Err(e) => e,
                        };
                        ctx.request_repaint();
                    }
                }
                Confirm::Choose(id) => {
                    if let Some(shot) = shots.iter().find(|s| s.id == id) {
                        self.status = self.viewer.open(self.hwnd, shot, target);
                    }
                }
                Confirm::Clear(id) => {
                    self.recent.clear_through(id);
                    self.viewer.retain(|key| key > id);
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
            && !Popup::is_any_open(&ctx)
            && !ctx.egui_wants_keyboard_input();
        let mut command = None;
        if keys && ctx.input(|i| i.key_pressed(Key::Enter)) {
            command = Some(Command::Edit);
        }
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
                        let editing = self.editing_id == Some(shot.id);
                        if resp.clicked() || resp.secondary_clicked() {
                            dash.selected = Some(shot.id);
                            if resp.double_clicked() {
                                command = Some(Command::Edit);
                            }
                        }
                        if let Some(action) = capture_menu(&resp, shot.id, false, editing) {
                            dash.selected = Some(shot.id);
                            command = Some(action);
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
                            if editing {
                                format!("{}   Editing", shot.clock())
                            } else {
                                shot.clock()
                            },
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
        let editing = self.editing_id == Some(shot.id);
        #[cfg(windows)]
        {
            if dash.view_id != Some(shot.id) {
                dash.view_id = Some(shot.id);
                dash.image_view = ImageView::default();
            }
            if let Some(message) = dash.english.poll(shot.id) {
                self.status = message;
                dash.preview = None;
            }
            if dash.english.busy() {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
        }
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
                #[cfg(windows)]
                dash.image_view.controls(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet(ui, "Remove")
                        .on_hover_text("Remove this original from Dashboard")
                        .clicked()
                    {
                        command = Some(Command::Remove);
                    }
                });
            });
            #[cfg(windows)]
            ui.horizontal(|ui| {
                if dash.english.busy() {
                    ui.spinner();
                    ui.label("Translating...");
                    if ui.button("Cancel").clicked() {
                        dash.english = Default::default();
                        self.status = "Translation cancelled".into();
                    }
                } else if dash.english.image.is_some() {
                    let target = crate::offline::TARGETS[dash.english.target];
                    for (name, show) in [("Original", false), (target, true)] {
                        if ui
                            .selectable_label(dash.english.showing == show, name)
                            .clicked()
                        {
                            dash.english.showing = show;
                            dash.preview = None;
                        }
                    }
                } else if translate_button(ui).clicked() {
                    command = Some(Command::English);
                }
                if !dash.english.busy()
                    && ui
                        .button("Languages...")
                        .on_hover_text("Choose the OCR language and translation target")
                        .clicked()
                {
                    dash.confirm = Some(Confirm::Languages(shot.id));
                }
            });
            #[cfg(windows)]
            let translated_visible = dash.english.image.is_some() && dash.english.showing;

            let (area, preview) = ui.allocate_exact_size(
                vec2(ui.available_width(), (ui.available_height() - 60.).max(40.)),
                #[cfg(windows)]
                Sense::click_and_drag(),
                #[cfg(not(windows))]
                Sense::click(),
            );
            if let Some(action) = capture_menu(&preview, shot.id, true, editing) {
                command = Some(action);
            }
            // Keep the small preview until the user actually zooms in.
            #[cfg(windows)]
            let detailed = dash.image_view.zoom > 1.
                && shot.image.width().max(shot.image.height()) > 1600;
            #[cfg(not(windows))]
            let detailed = false;
            if dash.preview.as_ref().map(|p| (p.0, p.1)) != Some((shot.id, detailed)) {
                #[cfg(windows)]
                let translated = dash
                    .english
                    .image
                    .as_ref()
                    .filter(|_| dash.english.showing)
                    .map(|image| {
                        let mut copy = shot.clone();
                        copy.image = image.clone();
                        copy
                    });
                #[cfg(windows)]
                let shot = translated.as_ref().unwrap_or(shot);
                let limit = if detailed { 4096 } else { 1600 };
                dash.preview = Some((shot.id, detailed, texture(&ctx, shot, limit)));
            }
            let tex = &dash.preview.as_ref().unwrap().2;
            #[cfg(windows)]
            dash.image_view.paint(ui, tex, area.shrink(10.), &preview);
            #[cfg(not(windows))]
            paint_image(ui, tex, area.shrink(10.));
            ui.add_space(5.);
            ui.horizontal(|ui| {
                let compact = ui.available_width() < 560.;
                if compact {
                    ui.spacing_mut().button_padding.x = 6.;
                    ui.spacing_mut().item_spacing.x = 4.;
                }
                if primary(
                    ui,
                    if editing {
                        "Resume editing"
                    } else {
                        "Edit capture"
                    },
                    vec2(if compact { 114. } else { 133. }, 35.),
                )
                .on_hover_text(if editing {
                    "Continue your current edit   Enter"
                } else {
                    "Open original in the editor   Enter"
                })
                .clicked()
                {
                    command = Some(Command::Edit);
                }
                if ui
                    .button("Open in viewer")
                    .on_hover_text("Open a temporary PNG of the original in your default viewer")
                    .clicked()
                {
                    command = Some(Command::Open(Target::Default));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    #[cfg(windows)]
                    if primary(ui, "Save image", vec2(99., 33.))
                        .on_hover_text("Save the full image shown as a PNG")
                        .clicked()
                    {
                        command = Some(Command::SaveImage);
                    }
                    if ui.button("Copy image").on_hover_text("Copy the full image shown").clicked() {
                        command = Some(Command::Copy);
                        #[cfg(windows)]
                        if translated_visible {
                            command = Some(Command::CopyEnglish);
                        }
                    }
                    if ui.button("OCR").on_hover_text("Open original in editor and read text").clicked() {
                        command = Some(Command::Read);
                    }
                });
            });
        });
        match command {
            #[cfg(windows)]
            Some(Command::English) => {
                if dash.english.image.is_some() && dash.english.target == 0 {
                    dash.english.showing = true;
                    dash.preview = None;
                } else if !dash.english.busy() {
                    dash.preview = None;
                    self.status = match dash.english.begin(shot.id, shot.image.clone(), None) {
                        Ok(()) => "Translating to English offline...".into(),
                        Err(e) => e,
                    };
                    ctx.request_repaint();
                }
            }
            #[cfg(windows)]
            Some(Command::CopyEnglish) => {
                if let Some(image) = dash.english.image.clone() {
                    self.copy_pixels(image, "Translated image copied");
                }
            }
            #[cfg(windows)]
            Some(Command::SaveImage) => {
                let translated = dash.english.image.as_ref().filter(|_| dash.english.showing);
                let image = translated.unwrap_or(&shot.image);
                #[cfg(not(test))]
                let destination = if translated.is_some() {
                    native::choose_translation(self.hwnd)
                } else {
                    native::choose(self.hwnd, true)
                };
                #[cfg(test)]
                let destination: Result<_, String> = Ok(dash.save_destination.take());
                match destination {
                    Ok(Some(path)) => {
                        self.status = match image.save_with_format(path, image::ImageFormat::Png) {
                            Ok(()) => "Image saved".into(),
                            Err(e) => format!("Save failed. {e}"),
                        };
                    }
                    Ok(None) => {}
                    Err(e) => self.status = e,
                }
            }
            Some(Command::Choose) => {
                self.viewer.refresh();
                dash.confirm = Some(Confirm::Choose(shot.id));
            }
            Some(Command::Open(target)) => {
                self.status = self.viewer.open(self.hwnd, shot, target);
            }
            Some(Command::Edit) if editing => {
                dash.close();
                ctx.request_repaint();
            }
            Some(Command::Edit | Command::Original) => self.request_edit(shot, false, &ctx),
            Some(Command::Read) => self.request_edit(shot, true, &ctx),
            Some(Command::Copy) => {
                self.copy_pixels(shot.image.clone(), "Original image copied");
            }
            Some(Command::Remove) => {
                self.recent.remove(shot.id);
                self.viewer.retain(|id| id != shot.id);
                dash.thumbs.remove(&shot.id);
                dash.preview = None;
                if self.recent.len() == 0 {
                    dash.close();
                }
                self.status = "Capture removed".into();
            }
            None => {}
        }
        self.confirm_dashboard(&ctx, &shots);
    }
}

#[cfg(test)]
#[path = "dashboard_tests.rs"]
mod tests;
