use super::*;

pub(super) const MIN_ZOOM: f32 = 0.25;
pub(super) const MAX_ZOOM: f32 = 16.;

// Use the current wheel events, without momentum from a previous frame.
// Alt is allowed so zoom and pan can be used in one gesture.
pub(super) fn wheel_delta(ui: &Ui, height: f32) -> f32 {
    ui.input(|i| i.events.iter().map(|event| match event {
        Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.command => {
            delta.y * match unit {
                MouseWheelUnit::Point => 1.,
                MouseWheelUnit::Line => 40.,
                MouseWheelUnit::Page => height,
            }
        }
        _ => 0.,
    }).sum())
}

pub(super) struct LayerDrag {
    was_selected: bool,
    index: usize,
    bounds: Rect,
    grab: Vec2,
    erased: TextureHandle,
    preview: Option<((u32, u32), TextureHandle)>,
}

fn image_texture(ctx: &Context, img: &RgbaImage) -> TextureHandle {
    let max = ctx.input(|i| i.max_texture_side) as u32;
    let scaled;
    let pixels = if img.width().max(img.height()) > max {
        let ratio = max as f64 / img.width().max(img.height()) as f64;
        let rescale = |n: u32| ((n as f64 * ratio).round() as u32).clamp(1, max);
        scaled = image::imageops::thumbnail(img, rescale(img.width()), rescale(img.height()));
        &scaled
    } else {
        img
    };
    let data = ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    );
    ctx.load_texture("working image", data, TextureOptions::LINEAR)
}

fn label_outline(p: &Painter, r: Rect) {
    p.rect_stroke(
        r.expand(2.),
        3,
        Stroke::new(3., Color32::from_white_alpha(215)),
        StrokeKind::Middle,
    );
    p.rect_stroke(r.expand(2.), 3, Stroke::new(1.5, BLUE), StrokeKind::Middle);
}

impl App {
    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let c = ui.max_rect().center();
        hero(ui, c - vec2(0., 96.));
        let painter = ui.painter();
        painter.text(
            c - vec2(0., 15.),
            Align2::CENTER_CENTER,
            self.prefs.mode.label(),
            FontId::proportional(27.),
            ui.visuals().text_color(),
        );
        painter.text(
            c + vec2(0., 19.),
            Align2::CENTER_CENTER,
            self.capture_hint(),
            FontId::proportional(15.),
            ui.visuals().weak_text_color(),
        );
        let r = Rect::from_center_size(c + vec2(0., 75.), vec2(300., 44.));
        let label = if self.active[0] {
            format!("New capture      {}", self.prefs.shortcuts[0].label())
        } else {
            platform_hint!("New capture      Ctrl + N").to_string()
        };
        if ui
            .put(
                r,
                Button::new(RichText::new(label).color(Color32::WHITE).size(15.))
                    .fill(BLUE)
                    .corner_radius(9),
            )
            .clicked()
        {
            self.capture(Action::Capture)
        }
        ui.painter().text(
            c + vec2(0., 129.),
            Align2::CENTER_CENTER,
            platform_hint!("Or drop an image here   /   Ctrl + V to paste"),
            FontId::proportional(13.),
            ui.visuals().weak_text_color(),
        );
    }
    pub(super) fn reader(&mut self, ui: &mut Ui) {
        let Some(ocr) = self.ocr.as_mut() else { return };
        if let Some(rx) = &ocr.pending {
            match rx.try_recv() {
                Ok(result) => {
                    ocr.pending = None;
                    match result {
                        Ok(s) => ocr.text = s,
                        Err(e) => ocr.error = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    ocr.pending = None;
                    ocr.error = "OCR stopped unexpectedly.".to_owned()
                }
                Err(_) => {}
            }
        }
        ocr.translator.poll(&mut self.status);
        let mut close = false;
        let mut retry = false;
        let mut retry_language = None;
        Panel::right("reader")
            .default_size(310.)
            .min_size(230.)
            .max_size(450.)
            .resizable(true)
            .frame(Frame::NONE.fill(ui.visuals().panel_fill).inner_margin(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title = ocr.translator.title();
                    ui.label(RichText::new(title).strong().size(17.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = quiet(ui, "x").on_hover_text("Close").clicked()
                    });
                });
                ui.add_space(6.);
                if ocr.translator.visible().is_some() {
                    ui.weak("Offline translation");
                } else {
                    ui.weak(ocr.language.label());
                }
                if ocr.pending.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak("Reading image...");
                    });
                } else if !ocr.error.is_empty() {
                    ui.label(&ocr.error);
                    ui.horizontal_wrapped(|ui| {
                        retry = ui.button("Try again").clicked();
                        ui.menu_button("Read with...", |ui| {
                            for (tag, label) in ocr::languages() {
                                if ui.button(label).clicked() {
                                    retry_language = Some(tag);
                                    ui.close();
                                }
                            }
                        });
                    });
                } else {
                    let height = (ui.available_height() - 56.).max(110.);
                    let height = (height - 120.).max(64.);
                    let (mut translation, field) =
                        (ocr.translator.visible(), ocr.translator.field_id());
                    let edited = Frame::NONE
                        .fill(surface(ui))
                        .inner_margin(10)
                        .corner_radius(8)
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .max_height(height - 20.)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let edit = match translation.as_mut() {
                                        Some(read_only) => TextEdit::multiline(read_only),
                                        None => TextEdit::multiline(&mut ocr.text),
                                    };
                                    ui.add_sized(
                                        vec2(ui.available_width(), height - 20.),
                                        edit.id(field)
                                            .frame(Frame::NONE)
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed()
                                })
                                .inner
                        })
                        .inner;
                    ui.add_space(4.);
                    let label = if translation.is_some() {
                        "Copy translation"
                    } else {
                        "Copy text"
                    };
                    if primary(ui, label, vec2(ui.available_width(), 34.)).clicked() {
                        self.status = output::copy_text(ui.ctx(), translation.unwrap_or(&ocr.text));
                    }
                    if edited && translation.is_none() {
                        ocr.translator.edited();
                    }
                    ScrollArea::vertical()
                        .id_salt("translation")
                        .show(ui, |ui| {
                            ocr.translator.show(ui, &ocr.text, &mut self.status);
                        });
                }
            });
        if close {
            self.ocr = None
        }
        if retry {
            self.recognize(ui.ctx())
        }
        if let Some(tag) = retry_language {
            self.recognize_as(ui.ctx(), tag);
        }
    }
    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let Some(doc) = self.doc.as_ref() else { return };
        let img = doc.image.clone();
        let size = vec2(img.width() as f32, img.height() as f32);
        let tex = self
            .texture
            .get_or_insert_with(|| image_texture(ui.ctx(), &img))
            .id();
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let pad = area.shrink(22.);
        let fit = (pad.width() / size.x)
            .min(pad.height() / size.y)
            .clamp(0.001, 1.);
        // Decide at mouse-down. Releasing Alt before the mouse must not turn
        // the rest of a pan into a stroke, a layer move or a text click.
        let idle = self.stroke.is_empty() && self.moving_layer.is_none();
        let (down, pressed, released, origin) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.press_origin(),
            )
        });
        if pressed {
            self.pan_pointer = None;
            if idle && !self.settings_open && self.draft.is_none() && response.contains_pointer() {
                self.pan_pointer = ui.input(|i| i.events.iter().rev().find_map(|event| match event {
                    Event::PointerButton {
                        button: PointerButton::Primary, pressed: true, pos, modifiers,
                    } if modifiers.alt && area.contains(*pos) => Some(*pos),
                    _ => None,
                }));
            }
        }
        let alt_pan = self.pan_pointer.is_some();
        if let Some(previous) = self.pan_pointer {
            let (pointer, focused) = ui.input(|i| (i.pointer.interact_pos(), i.focused));
            if focused && let Some(current) = pointer {
                self.pan += current - previous;
            }
            self.pan_pointer = pointer.filter(|_| down && focused);
        }
        // Apply the drag first, then zoom about the updated pointer. Egui's
        // hover position can be absent while a button is held.
        if idle && (response.hovered() || alt_pan)
            && let Some(cursor) = ui.input(|i| i.pointer.interact_pos())
            && area.contains(cursor)
        {
            let delta = wheel_delta(ui, area.height());
            if delta != 0. {
                let next = (self.zoom * (delta * 0.003).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
                let offset = cursor - area.center();
                // Reaching minimum zoom isn't a Fit command. Keep the same
                // image point under the cursor, including on the last step.
                if next != self.zoom {
                    self.pan = offset - (offset - self.pan) * (next / self.zoom);
                    self.zoom = next;
                }
            }
        }
        let scale = fit * self.zoom;
        let pan = alt_pan || response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle);
        if pan && !alt_pan && self.moving_layer.is_none() {
            self.pan += response.drag_delta()
        }
        // Allow panning even on an axis that fits. Keep at least half of the
        // smaller span (image or viewport) visible along each axis.
        let bound = (size * scale).max(pad.size()) * 0.5;
        self.pan = self.pan.clamp(-bound, bound);
        let rect = Rect::from_center_size(area.center() + self.pan, size * scale);
        let p = ui.painter_at(area);
        p.rect_stroke(
            rect.expand(1.),
            1,
            Stroke::new(1., edge(ui)),
            StrokeKind::Inside,
        );
        p.image(
            tex,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        let to_img = |q: Pos2| ((q - rect.min) / scale).clamp(Vec2::ZERO, size).to_pos2();
        let to_ui = |q: Pos2| rect.min + q.to_vec2() * scale;
        let pos = response.interact_pointer_pos();
        if alt_pan || (idle && !down && !released && !pan && response.hovered()
            && ui.input(|i| i.modifiers.alt))
        {
            ui.ctx().set_cursor_icon(if alt_pan { CursorIcon::Grabbing } else { CursorIcon::Grab });
            if let Some(bounds) = self.selected_layer.and_then(|i| doc.layer_bounds(i)) {
                label_outline(&p.with_clip_rect(area.intersect(rect)),
                    Rect::from_min_max(to_ui(bounds.min), to_ui(bounds.max)));
            }
            return;
        }
        if pan {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing)
        } else if response.hover_pos().is_some_and(|q| rect.contains(q)) {
            ui.ctx().set_cursor_icon(if self.tool == Tool::Text {
                CursorIcon::Text
            } else {
                CursorIcon::Crosshair
            });
        }
        if matches!(self.tool, Tool::Text | Tool::Move) {
            let moving = self.tool == Tool::Move;
            if self.draft.is_some()
                || self.settings_open
                || ui.input(|i| i.key_pressed(Key::Escape) || !i.focused)
            {
                self.moving_layer = None;
                return;
            }
            if pressed {
                self.ignore_layer_release = false;
            } else if self.ignore_layer_release {
                if !down {
                    self.ignore_layer_release = false;
                }
                return;
            }
            let painter = p.with_clip_rect(area.intersect(rect));
            let widget = |r: Rect| Rect::from_min_max(to_ui(r.min), to_ui(r.max));
            if moving && response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Move);
            }
            if moving && pressed
                && response.contains_pointer()
                && let Some(q) = origin.or(pos)
                && rect.contains(q)
                && let Some((index, bounds)) = doc.hit_layer(to_img(q), 3. / scale, self.selected_layer)
            {
                let was_selected = self.selected_layer == Some(index);
                self.selected_layer = Some(index);
                self.moving_layer = Some(LayerDrag {
                    was_selected,
                    index,
                    bounds,
                    grab: to_img(q) - bounds.min,
                    erased: image_texture(ui.ctx(), &doc.layer_patch(index, None)),
                    preview: None,
                });
            }
            if let Some(drag) = &mut self.moving_layer {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let Some(q) = ui.input(|i| i.pointer.interact_pos()) else {
                    self.moving_layer = None;
                    return;
                };
                let target = (to_img(q) - drag.grab)
                    .clamp(Pos2::ZERO, (size - drag.bounds.size()).to_pos2());
                let dest = (target.x.round() as u32, target.y.round() as u32);
                let moved = pos2(dest.0 as f32, dest.1 as f32);
                let dest_rect = widget(Rect::from_min_size(moved, drag.bounds.size()));
                if moved != drag.bounds.min {
                    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
                    painter.image(drag.erased.id(), widget(drag.bounds), uv, Color32::WHITE);
                    if drag.preview.as_ref().map(|p| p.0) != Some(dest) {
                        drag.preview = Some((
                            dest,
                            image_texture(ui.ctx(), &doc.layer_patch(drag.index, Some(dest))),
                        ));
                    }
                    painter.image(
                        drag.preview.as_ref().unwrap().1.id(),
                        dest_rect,
                        uv,
                        Color32::WHITE,
                    );
                }
                label_outline(&painter, dest_rect);
                if released || !down {
                    let index = drag.index;
                    let edit = drag.was_selected && doc.label_text(index).is_some()
                        && response.double_clicked_by(PointerButton::Primary);
                    self.moving_layer = None;
                    if edit {
                        self.edit_selected_text();
                    } else if released && self.doc.as_mut().unwrap().move_layer(index, dest) {
                        self.invalidate();
                        self.selected_layer = Some(index);
                    }
                    ui.ctx().request_repaint();
                }
                return;
            }
            if let Some(bounds) = self.selected_layer.and_then(|i| doc.layer_bounds(i)) {
                label_outline(&painter, widget(bounds));
            }
            if !pan
                && let Some(q) = response.hover_pos()
                && rect.contains(q)
                && let Some((index, bounds)) = if moving {
                    doc.hit_layer(to_img(q), 3. / scale, self.selected_layer)
                } else {
                    doc.hit_label(to_img(q))
                }
            {
                if moving {
                    ui.ctx().set_cursor_icon(CursorIcon::Grab);
                } else if response.clicked_by(PointerButton::Primary) {
                    let edit = self.selected_layer == Some(index)
                        && response.double_clicked_by(PointerButton::Primary);
                    self.selected_layer = Some(index);
                    if edit {
                        self.edit_selected_text();
                    }
                    ui.ctx().request_repaint();
                }
                if self.selected_layer != Some(index) {
                    label_outline(&painter, widget(bounds));
                }
                return;
            }
            if response.clicked_by(PointerButton::Primary)
                && let Some(q) = pos
                && rect.contains(q)
            {
                self.selected_layer = None;
                if moving { return; }
                let point = to_img(q);
                self.type_text(Some((
                    (point.x as u32).min(img.width() - 1),
                    (point.y as u32).min(img.height() - 1),
                )));
            }
            return;
        }
        if pressed
            && response.contains_pointer()
            && let Some(q) = origin.or(pos)
            && rect.contains(q)
        {
            self.stroke = vec![to_img(q)]
        }
        if self.stroke.is_empty() {
            return;
        }
        if let Some(q) = pos.or_else(|| ui.input(|i| i.pointer.interact_pos())) {
            let pt = to_img(q);
            if self.tool != Tool::Pen {
                self.stroke.truncate(1)
            }
            if self.stroke.last() != Some(&pt) {
                self.stroke.push(pt)
            }
        }
        let tool = self.tool;
        let color = SWATCHES[self.swatch];
        let width = self.width as f32;
        let bounds = Rect::from_two_pos(to_ui(self.stroke[0]), to_ui(*self.stroke.last().unwrap()));
        let p = p.with_clip_rect(rect.intersect(area));
        match tool {
            Tool::Blackout => {
                p.rect_filled(bounds, 0, Color32::BLACK);
            }
            Tool::Highlight => {
                p.rect_filled(bounds, 0, color.gamma_multiply(0.4));
            }
            Tool::Crop => {
                for r in [
                    Rect::from_min_max(rect.min, pos2(rect.max.x, bounds.min.y)),
                    Rect::from_min_max(pos2(rect.min.x, bounds.max.y), rect.max),
                    Rect::from_min_max(pos2(rect.min.x, bounds.min.y), bounds.left_bottom()),
                    Rect::from_min_max(bounds.right_top(), pos2(rect.max.x, bounds.max.y)),
                ] {
                    p.rect_filled(r, 0, Color32::from_black_alpha(140));
                }
                p.rect_stroke(
                    bounds,
                    0,
                    Stroke::new(1.5, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
            _ => {
                for [a, b] in edit::segments(tool, &self.stroke, width) {
                    p.line_segment([to_ui(a), to_ui(b)], Stroke::new(width * scale, color));
                }
            }
        }
        if released {
            if tool == Tool::Pen
                || (bounds.width() >= 2. && bounds.height() >= 2.)
                || (tool == Tool::Arrow && bounds.size().length() > 2.)
            {
                self.doc
                    .as_mut()
                    .unwrap()
                    .draw(tool, &self.stroke, width, color);
                if tool == Tool::Crop {
                    self.fit()
                }
                self.invalidate();
                ui.ctx().request_repaint();
            }
            self.stroke.clear();
        } else if !down {
            self.stroke.clear()
        }
    }
    pub(super) fn dialog(&mut self, ctx: &Context) {
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let editing = draft.editing.is_some();
        let new = !editing && draft.point.is_none();
        let mut cancel = false;
        let mut apply = false;
        let modal = Modal::new(Id::unique("type")).show(ctx, |ui| {
            ui.set_width(420.);
            ui.heading(if editing {
                "Edit text label"
            } else if new {
                "Text to image"
            } else {
                "New text label"
            });
            if draft.clipped {
                ui.weak("This label was cropped. Type replacement text or cancel to keep the visible part.");
            } else if editing {
                ui.weak("Update the text or font size. The label keeps its color.");
            } else if new {
                ui.weak("Create a new image with black text on white.");
            } else {
                ui.weak("After adding text, press V to move it.");
            }
            ui.add_space(6.);
            // Keep text-field undo history local to this draft, including after crops.
            let field_id = *draft.field_id.get_or_insert_with(|| {
                Id::unique(("label-input", ctx.cumulative_frame_nr()))
            });
            let text = ui.add_sized(
                [418., 126.],
                TextEdit::multiline(&mut draft.text)
                    .id(field_id)
                    .hint_text("Type or paste text here...")
                    .char_limit(6000),
            );
            if draft.focus {
                text.request_focus();
                draft.focus = false;
            }
            if !draft.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &draft.error);
            }
            ui.horizontal(|ui| {
                ui.label("Font size");
                ui.add(DragValue::new(&mut draft.font).range(10..=144).suffix(" px"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    apply = primary(
                        ui,
                        if editing { "Apply" } else if new { "Create image" } else { "Add text" },
                        vec2(105., 33.),
                    )
                    .clicked();
                    cancel = quiet(ui, "Cancel").clicked();
                });
            });
        });
        if cancel || modal.should_close() {
            return;
        }
        if apply && draft.text.trim().is_empty() {
            draft.error = "Enter text before applying.".into();
        } else if apply {
            let result = if let Some(index) = draft.editing {
                let Some(doc) = self.doc.as_mut() else { return };
                doc.edit_label(index, &draft.text, draft.font)
            } else if let Some(point) = draft.point {
                let Some(doc) = self.doc.as_mut() else { return };
                doc.add_label(
                    point,
                    &draft.text,
                    draft.font,
                    SWATCHES[self.swatch].to_array(),
                )
            } else {
                native::text_card(&draft.text, draft.font).map(|img| self.load(img))
            };
            match result {
                Ok(()) => {
                    if !editing {
                        self.font = draft.font;
                    }
                    self.invalidate();
                    self.selected_layer = draft.editing.or_else(|| {
                        draft.point.and_then(|_| self.doc.as_ref()?.last_label())
                    });
                    ctx.request_repaint();
                    return;
                }
                Err(err) => draft.error = err,
            }
        }
        self.draft = Some(draft);
    }
}
