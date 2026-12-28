use super::*;

impl App {
    pub(super) fn capture_hint(&self) -> String {
        match self.prefs.mode {
            Mode::Free => "Drag over any part of the screen to capture it.".into(),
            Mode::Window => "Hover to highlight a visible window, then click to capture it.".into(),
            Mode::Fixed => match self.prefs.fixed {
                None => "Your first capture sets the region for future shots.".into(),
                Some(a) => format!(
                    "Capture {} x {} pixels at ({}, {}). Use Set area to change it.",
                    a.w, a.h, a.x, a.y
                ),
            },
            Mode::Full => if cfg!(windows) {
                "Capture all connected displays in one image."
            } else {
                "Capture the entire main display."
            }
            .into(),
        }
    }
    pub(super) fn capture_bar(&mut self, ui: &mut Ui) {
        Panel::top("capture options")
            .exact_size(42.)
            .frame(
                Frame::NONE
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(15, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    ui.weak("Mode");
                    ui.add_space(5.);
                    for mode in Mode::ALL {
                        let selected = mode == self.prefs.mode;
                        let mut button = Button::new(RichText::new(mode.label()).size(13.5))
                            .frame_when_inactive(false)
                            .corner_radius(7);
                        if selected {
                            button = button.fill(tint(ui)).stroke(Stroke::NONE);
                        }
                        if ui.add(button).clicked()
                            && !selected
                            && !capture::mode(self.worker, mode)
                        {
                            self.status = "Capture is unavailable.".into();
                        }
                    }
                    if self.prefs.mode == Mode::Fixed {
                        ui.add_space(4.);
                        if ui
                            .button("Set area")
                            .on_hover_text("Drag a new region without replacing your image")
                            .clicked()
                        {
                            self.capture(Action::SetArea)
                        }
                        if ui.available_width() > 360.
                            && let Some(a) = self.prefs.fixed
                        {
                            ui.weak(format!("{} x {}", a.w, a.h));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet(ui, "Settings")
                            .on_hover_text("Capture behavior, shortcuts and startup")
                            .clicked()
                        {
                            self.settings_open = true;
                            self.pending_keys = self.prefs.shortcuts;
                            self.feedback.clear();
                            match settings::startup() {
                                Ok(on) => self.startup = on,
                                Err(e) => {
                                    self.feedback = format!("Could not read startup setting. {e}")
                                }
                            }
                        }
                        let count = self.recent.len();
                        let resume = self.dashboard.shown && self.doc.is_some();
                        if ui
                            .add_enabled(
                                count > 0,
                                Button::new(format!("Dashboard ({count})"))
                                    .selected(self.dashboard.shown),
                            )
                            .on_hover_text(if resume {
                                "Return to your current edit   Esc"
                            } else {
                                "Browse original screenshots from this session"
                            })
                            .on_disabled_hover_text("Your captures will appear here")
                            .clicked()
                        {
                            if resume {
                                self.dashboard.close();
                            } else {
                                self.dashboard.shown = true;
                                if let Some(id) = self.editing_id {
                                    self.dashboard.selected = Some(id);
                                }
                            }
                        }
                    });
                });
            });
    }

    pub(super) fn preferences(&mut self, ctx: &Context) {
        let mut close = false;
        let frame = Frame::popup(&ctx.style_of(ctx.theme()))
            .inner_margin(22)
            .corner_radius(14);
        let modal = Modal::new(Id::unique("preferences"))
            .frame(frame)
            .show(ctx, |ui| {
                let height = (ctx.content_rect().height() - 68.).max(170.);
                ui.set_max_height(height);
                ScrollArea::vertical()
                    .max_height(height)
                    .scroll_bar_visibility(scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| self.settings_content(ui, &mut close));
            });
        if close || modal.should_close() {
            self.settings_open = false
        }
    }
    fn settings_content(&mut self, ui: &mut Ui, close: &mut bool) {
        ui.set_width(488.);
        ui.horizontal(|ui| {
            ui.heading("Settings");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, "Done", vec2(70., 30.)).clicked() {
                    *close = true
                }
            });
        });
        ui.add_space(8.);
        ui.strong("After capture with the editor open");
        for (index, label) in ["Screenshot", "Capture + OCR"].into_iter().enumerate() {
            ui.push_id(("output", index), |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([121., 28.], Label::new(label).halign(Align::Min));
                    for output in Output::ALL {
                        let selected = self.prefs.output[index] == output;
                        if ui.selectable_label(selected, output.label(index)).clicked()
                            && !selected
                            && !capture::after(self.worker, index, output)
                        {
                            self.feedback = "Capture settings are unavailable.".into();
                        }
                    }
                });
            });
        }
        ui.weak(platform_hint!(
            "Direct copy skips the preview. Press Ctrl+V to paste."
        ));
        ui.add_space(6.);
        ui.separator();
        ui.add_space(6.);
        {
            ComboBox::new("ocr-language-picker", "OCR language")
                .width(285.)
                .selected_text(self.prefs.language.label())
                .show_ui(ui, |ui| {
                    for (tag, name) in ocr::languages().iter() {
                        if ui
                            .selectable_label(self.prefs.language == *tag, name)
                            .clicked()
                            && !capture::language(self.worker, ocr::language_id(*tag))
                        {
                            self.feedback = "OCR settings unavailable.".into();
                        }
                    }
                });
            ui.weak(if cfg!(target_os = "macos") {
                "Auto detects languages on this Mac with Apple Vision."
            } else {
                "Auto uses Windows OCR and built-in Chinese recognition."
            });
            ui.separator();
        }
        ui.strong("Global shortcuts");
        ui.weak("Both shortcuts use the selected mode, even in the background.");
        ui.add_space(5.);
        for (index, title) in ["Capture", "Capture + OCR"].into_iter().enumerate() {
            let shortcut = &mut self.pending_keys[index];
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([121., 30.], Label::new(title).halign(Align::Min));
                    ComboBox::from_id_salt("modifiers")
                        .width(163.)
                        .selected_text(shortcut.modifier())
                        .show_ui(ui, |ui| {
                            for (mods, name) in settings::MODS {
                                if ui
                                    .selectable_value(&mut shortcut.mods, mods, name)
                                    .changed()
                                    && !shortcut.valid()
                                {
                                    shortcut.key = 0x75;
                                }
                            }
                        });
                    ComboBox::from_id_salt("key")
                        .width(73.)
                        .height(168.)
                        .selected_text(settings::key_name(shortcut.key))
                        .show_ui(ui, |ui| {
                            for key in settings::keys() {
                                if (Shortcut { key, ..*shortcut }).valid() {
                                    ui.selectable_value(
                                        &mut shortcut.key,
                                        key,
                                        settings::key_name(key),
                                    );
                                }
                            }
                        });
                    let changed = self.prefs.shortcuts[index] != *shortcut;
                    let action = if changed {
                        "Apply"
                    } else if self.active[index] {
                        "Active"
                    } else {
                        "Retry"
                    };
                    if ui
                        .add_enabled(
                            changed || !self.active[index],
                            Button::new(action).min_size(vec2(76., 28.)),
                        )
                        .clicked()
                    {
                        self.feedback = if capture::bind(self.worker, index, *shortcut) {
                            "Applying shortcut...".into()
                        } else {
                            "Shortcut service is unavailable.".into()
                        };
                    }
                });
            });
        }
        if !self.feedback.is_empty() {
            ui.label(RichText::new(&self.feedback).color(accent(ui)));
        } else if self.active.contains(&false) {
            ui.label("The system could not register a shortcut. Change it or click Retry.");
        } else {
            ui.weak("Click Apply for each changed shortcut.");
        }
        ui.add_space(7.);
        ui.separator();
        ui.add_space(7.);
        ui.strong("Background");
        ui.weak("In the background, SnapInk copies the image or OCR text and keeps the original in Dashboard.");
        if ui
            .checkbox(
                &mut self.startup,
                "Start SnapInk in the background when I sign in",
            )
            .changed()
        {
            match settings::set_startup(self.startup) {
                Ok(()) => self.feedback.clear(),
                Err(e) => {
                    self.startup = !self.startup;
                    self.feedback = format!("Startup setting unchanged. {e}");
                }
            }
        }
        let tray_help = if cfg!(target_os = "macos") && self.tray {
            "Close the window to keep capturing. Use the menu bar icon to reopen SnapInk or quit."
        } else if self.tray {
            "Closing the window keeps SnapInk in the tray. Right-click its icon and choose Exit SnapInk to quit."
        } else {
            "Background mode is unavailable. Closing the window will exit SnapInk."
        };
        ui.weak(tray_help);
        ui.add_space(4.);
        if quiet(ui, "Exit SnapInk").clicked() {
            self.exit = true;
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
#[test]
fn ocr_controls_fit_the_minimum_settings_window() {
    let ctx = Context::default();
    install(&ctx);
    let (_, events) = mpsc::channel();
    let mut app = App::with_events(0, Prefs::default(), recent::Recent::default(), events);
    app.settings_open = true;
    let mut frame = || {
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(790., 490.))),
                ..Default::default()
            },
            |ui| app.preferences(ui.ctx()),
        )
    };
    let _ = frame();
    let output = frame();
    {
        let label = "OCR language";
        assert!(
            output.shapes.iter().any(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label =>
                    s.clip_rect.contains(t.visual_bounding_rect().center()),
                _ => false,
            }),
            "Control outside visible settings area: {label}"
        );
    }
}
