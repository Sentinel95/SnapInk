use super::*;
use crate::{recent::Capture, viewer::Target};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy)]
enum Confirm {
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

#[derive(Clone, Copy)]
enum Command {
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
        } else if keys
            && ctx.input(|i| {
                i.events.contains(&Event::Copy) || (i.modifiers.command && i.key_pressed(Key::C))
            })
        {
            command = Some(Command::Copy);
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
                    if quiet(ui, "Remove")
                        .on_hover_text("Remove this original from Dashboard")
                        .clicked()
                    {
                        command = Some(Command::Remove);
                    }
                });
            });
            let (area, preview) = ui.allocate_exact_size(
                vec2(ui.available_width(), (ui.available_height() - 60.).max(40.)),
                Sense::click(),
            );
            if let Some(action) = capture_menu(&preview, shot.id, true, editing) {
                command = Some(action);
            }
            if dash.preview.as_ref().map(|p| p.0) != Some(shot.id) {
                dash.preview = Some((shot.id, texture(&ctx, shot, 1600)));
            }
            paint_image(ui, &dash.preview.as_ref().unwrap().1, area.shrink(10.));
            ui.add_space(5.);
            ui.horizontal(|ui| {
                if primary(
                    ui,
                    if editing {
                        "Resume editing"
                    } else {
                        "Edit capture"
                    },
                    vec2(133., 35.),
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
                if ui
                    .button("Copy image")
                    .on_hover_text(platform_hint!("Copy original   Ctrl+C"))
                    .clicked()
                {
                    command = Some(Command::Copy);
                }
                if ui
                    .button("OCR")
                    .on_hover_text("Open in editor and read text")
                    .clicked()
                {
                    command = Some(Command::Read);
                }
            });
        });
        match command {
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
                self.status = match output::copy(output::Content::Image(&shot.image)) {
                    Ok(()) => "Original image copied".into(),
                    Err(e) => e,
                };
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
