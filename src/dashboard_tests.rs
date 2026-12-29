use super::*;
use capture::Event as Notice;
struct Session {
    ctx: Context,
    app: App,
    events: mpsc::Sender<Notice>,
    size: Vec2,
    pixels_per_point: f32,
}

#[cfg(target_os = "macos")]
#[test]
fn mac_ocr_panel_can_display_chinese_text() {
    let mut s = Session::new();
    s.frame(vec![]);
    assert!(
        s.ctx
            .fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.), "中文测试")),
        "The OCR panel needs a system font containing Simplified Chinese glyphs"
    );
}

#[test]
fn extracted_text_retries_original_capture_in_chinese() {
    let mut s = Session::new();
    let expected = "中文测试";
    let card = crate::native::text_card(expected, 16).unwrap();
    s.app.load(card.clone());
    s.app.ocr = Some(Recognition {
        language: Default::default(),
        translator: Default::default(),
        pending: None,
        text: String::new(),
        error: "No text found".into(),
    });
    s.click("Read with...");
    s.click("Chinese (built in)");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    while s.app.ocr.as_ref().unwrap().pending.is_some() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(12));
        s.frame(vec![]);
    }
    let panel = s.app.ocr.as_ref().unwrap();
    assert_eq!(panel.text, expected);
    assert!(panel.error.is_empty());
    assert_eq!(panel.language.as_str(), "zh-Hans-local");
    assert_eq!(s.app.prefs.language, ocr::Tag::default());
    assert_eq!(*s.app.doc.as_ref().unwrap().image, card);
}

#[cfg(windows)]
fn install_parked_test_editor(app: &mut App) {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        )
    };
    assert!(!hwnd.is_null());
    app.hwnd = hwnd as isize;
    editor::install(app.hwnd, true);
}

#[test]
fn queued_preview_and_repeated_tray_shots_do_not_reopen_the_window() {
    let mut s = Session::new();
    #[cfg(windows)]
    install_parked_test_editor(&mut s.app);
    #[cfg(target_os = "macos")]
    editor::set_parked_for_test(true);
    s.app.tray = true;
    // A pending foreground preview may arrive after the editor was closed.
    s.events
        .send(Notice::Image(Arc::new(RgbaImage::new(8, 8)), true))
        .unwrap();
    for (index, read) in [true, false, true, true].into_iter().enumerate() {
        let image = Arc::new(RgbaImage::from_pixel(
            8,
            8,
            image::Rgba([index as u8, 0, 0, 255]),
        ));
        let id = s.app.recent.add(image, Mode::Free, read);
        s.events
            .send(Notice::Recent {
                id,
                background: true,
            })
            .unwrap();
        s.events
            .send(if index == 3 {
                Notice::Error("No text found".into())
            } else if read {
                Notice::Copied("Text copied")
            } else {
                Notice::Copied("Image copied")
            })
            .unwrap();
    }
    let mut output = s
        .ctx
        .run_ui(RawInput::default(), |ui| s.app.process_events(ui.ctx()));
    output.textures_delta.clear();
    let parked = editor::parked(s.app.hwnd as _);
    #[cfg(target_os = "macos")]
    editor::set_parked_for_test(false);
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, IsWindowVisible};
        let visible = IsWindowVisible(s.app.hwnd as _);
        DestroyWindow(s.app.hwnd as _);
        assert_eq!(visible, 0);
    }
    assert!(output.viewport_output.values().all(|v| {
        !v.commands
            .iter()
            .any(|c| matches!(c, ViewportCommand::Focus | ViewportCommand::Visible(true)))
    }));
    assert!(parked);
    assert!(s.app.doc.is_none() && s.app.ocr.is_none());
    assert!(s.app.dashboard.shown);
    assert_eq!(s.app.dashboard.selected, Some(4));
    assert_eq!(s.app.recent.len(), 4);
    assert_eq!(s.app.status, "No text found");
}
impl Session {
    fn assert_image_copy(&mut self, expected: &Arc<RgbaImage>, events: Vec<Event>) {
        let out = self.frame(events);
        assert!(
            !out.platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(_))),
            "GUI overwrote the image with text"
        );
        let writes = std::mem::take(&mut self.app.copied_images);
        assert_eq!(writes.len(), 1);
        assert!(Arc::ptr_eq(&writes[0], expected));
    }
    fn new() -> Self {
        let ctx = Context::default();
        install(&ctx);
        let (events, rx) = mpsc::channel();
        let app = App::with_events(0, Prefs::default(), recent::Recent::default(), rx);
        Self {
            ctx,
            app,
            events,
            size: vec2(790., 490.),
            pixels_per_point: 1.,
        }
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
    fn frame_with_modifiers(&mut self, mut events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
        events.insert(0, Event::ModifiersChanged(modifiers));
        self.frame(events)
    }
    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point =
            Some(self.pixels_per_point);
        let mut output = self.ctx.run_ui(input, |ui| self.app.render(ui));
        // This headless harness inspects shapes and events. It has no GPU
        // renderer to consume the frame's texture uploads and frees.
        output.textures_delta.clear();
        output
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
    fn history_icon(&mut self, redo: bool) {
        self.frame(vec![]);
        let pos = pos2(if redo { 758. } else { 719. }, 123.);
        self.gesture(pos, pos);
    }
    fn right_click(&mut self, pos: Pos2) {
        self.frame(vec![]);
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
        assert!(Popup::is_any_open(&self.ctx));
    }
    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    fn click(&mut self, label: &str) {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        let point = output
            .shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing button {label}"));
        assert!(Rect::from_min_size(Pos2::ZERO, self.size).contains(point));
        self.gesture(point, point);
    }

    fn assert_bottom_actions(&mut self) {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        assert_eq!(output.pixels_per_point, self.pixels_per_point);
        let labels = if self.app.dashboard.shown {
            ["OCR", "Copy image", "Save image"]
        } else {
            ["OCR", "Copy", "Save PNG"]
        };
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
        if self.app.dashboard.shown {
            for label in ["−", "+", "Fit", "Edit capture", "Languages..."] {
                assert!(output.shapes.iter().any(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label =>
                        screen.intersect(shape.clip_rect).contains_rect(t.visual_bounding_rect()),
                    _ => false,
                }), "missing or clipped {label} at {screen:?}");
            }
        }
        let mut right = 0.;
        for label in labels {
            let (rect, clip) = output.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == label =>
                    Some((t.visual_bounding_rect(), shape.clip_rect)),
                _ => None,
            }).unwrap_or_else(|| panic!("missing {label}"));
            assert!(
                rect.left() > right && rect.top() > self.size.y - 140.
                    && screen.intersect(clip).contains_rect(rect),
                "{label} {rect:?}, screen {screen:?}, clip {clip:?}"
            );
            right = rect.right();
        }
    }
}

fn command_key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            mac_cmd: cfg!(target_os = "macos"),
            ctrl: cfg!(windows),
            ..Modifiers::COMMAND
        },
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Writes to the system pasteboard on a disposable macOS runner only"]
fn mac_copy_pasteboard_after_ocr_selection() {
    let mut s = Session::new();
    s.app.prefs.output = [Output::Clipboard; 2];
    s.shot(12, true, true);
    s.click("Edit capture");
    s.app.ocr = Some(Recognition {
        language: Default::default(),
        translator: Default::default(),
        text: "Test capture 4827".into(),
        pending: None,
        error: String::new(),
    });
    s.frame(vec![]);
    s.click("Test capture 4827");
    s.frame(vec![command_key(Key::A)]);
    assert!(s.ctx.egui_wants_keyboard_input());
    let out = s.frame(vec![command_key(Key::C), Event::Copy]);
    assert!(s.app.copied_images.is_empty());
    let selected = out
        .platform_output
        .commands
        .into_iter()
        .find_map(|cmd| match cmd {
            OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .expect("Cmd+C must copy the selected OCR text");
    assert_eq!(selected, "Test capture 4827");
    let mut cb = arboard::Clipboard::new().unwrap();
    output::copy(output::Content::Text(selected)).unwrap();
    assert_eq!(cb.get_text().unwrap(), "Test capture 4827");
    let mut image = RgbaImage::from_pixel(700, 130, image::Rgba([255; 4]));
    crate::native::label(
        &mut image,
        (18, 14),
        "Test capture 9264",
        48,
        [0, 0, 0, 255],
    )
    .unwrap();
    output::deliver(image.clone(), true, s.app.prefs.output, output::copy).unwrap();
    assert!(cb.get_text().unwrap().contains("9264"));
    let image = Arc::new(image);
    let id = s.app.recent.add(image.clone(), Mode::Free, false);
    s.events
        .send(Notice::Recent {
            id,
            background: false,
        })
        .unwrap();
    output::deliver(image.clone(), false, s.app.prefs.output, output::copy).unwrap();
    s.app.process_events(&s.ctx);
    for _ in 0..2 {
        let out = s.frame(vec![Event::Copy]);
        let writes = std::mem::take(&mut s.app.copied_images);
        assert_eq!(writes.len(), 1);
        output::copy(output::Content::Image(&writes[0])).unwrap();
        for cmd in out.platform_output.commands {
            if let OutputCommand::CopyText(text) = cmd {
                output::copy(output::Content::Text(text)).unwrap();
            }
        }
        assert!(cb.get_text().is_err());
        let pasted = cb.get_image().unwrap();
        assert_eq!((pasted.width, pasted.height), (700, 130));
        assert!(pasted.bytes.as_ref() == image.as_raw());
    }
}

#[test]
fn repeated_copy_after_capture_ignores_selected_ocr_and_preserves_edit() {
    let mut s = Session::new();
    s.app.prefs.output = [Output::Clipboard; 2];
    s.shot(12, true, true);
    s.click("Edit capture");
    let edited = s.app.doc.as_ref().unwrap().image.clone();
    s.app.ocr = Some(Recognition {
        language: Default::default(),
        translator: Default::default(),
        text: "Test capture 4827".into(),
        pending: None,
        error: String::new(),
    });
    s.frame(vec![]);
    s.click("Test capture 4827");
    s.frame(vec![command_key(Key::A)]);
    assert!(s.ctx.egui_wants_keyboard_input());
    {
        let out = s.frame(vec![command_key(Key::C), Event::Copy]);
        assert!(
            s.app.copied_images.is_empty(),
            "OCR selection was replaced by pixels"
        );
        assert!(
            out.platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(t) if t == "Test capture 4827"))
        );
    }
    {
        s.key(Key::End);
        for _ in 0..4 {
            let mut left = command_key(Key::ArrowLeft);
            if let Event::Key { modifiers, .. } = &mut left {
                *modifiers = Modifiers::SHIFT;
            }
            s.frame(vec![left]);
        }
        let out = s.frame(vec![Event::Copy]);
        assert!(
            out.platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(t) if t == "4827"))
        );
        assert!(s.app.copied_images.is_empty());
    }
    s.shot(98, false, false);
    let latest = s.app.recent.snapshot()[0].image.clone();
    for _ in 0..2 {
        s.assert_image_copy(&latest, vec![Event::Copy]);
    }
    assert_eq!(s.app.ocr.as_ref().unwrap().text, "Test capture 4827");
    s.click("Test capture 4827");
    s.key(Key::ArrowRight);
    s.assert_image_copy(&edited, vec![command_key(Key::C), Event::Copy]);
    assert!(Arc::ptr_eq(&edited, &s.app.doc.as_ref().unwrap().image));
    {
        s.app.ocr.as_mut().unwrap().translator.worker = Some(|source, target, _| {
            assert_eq!(source, "Test capture 4827");
            assert_eq!(crate::offline::TARGETS[target], "English");
            Ok("Translated 4827".into())
        });
        s.click("Translate offline");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while s.app.ocr.as_ref().unwrap().translator.visible().is_none() {
            assert!(std::time::Instant::now() < deadline, "{}", s.app.status);
            std::thread::sleep(std::time::Duration::from_millis(10));
            s.frame(vec![]);
        }
        assert_eq!(s.app.ocr.as_ref().unwrap().text, "Test capture 4827");
        s.click("Translated 4827");
        s.frame(vec![command_key(Key::A)]);
        let out = s.frame(vec![Event::Copy]);
        assert!(
            out.platform_output
                .commands
                .iter()
                .any(|cmd| matches!(cmd, OutputCommand::CopyText(t) if t == "Translated 4827"))
        );
        s.click("Copy translation");
        assert_eq!(s.app.status, "Text copied");
        s.click("Show original");
        assert_eq!(s.app.ocr.as_ref().unwrap().text, "Test capture 4827");
    }
    s.click("Copy text");
    assert_eq!(s.app.status, "Text copied");
    assert!(s.app.copied_images.is_empty());
}

#[test]
fn dashboard_and_editor_copy_only_pixels_even_for_an_ocr_capture() {
    let mut s = Session::new();
    s.shot(45, true, true);
    s.shot(90, true, false);
    s.click("Free capture  OCR");
    let selected = s.app.recent.snapshot()[1].image.clone();
    for _ in 0..2 {
        s.assert_image_copy(&selected, vec![Event::Copy]);
    }
    s.click("Edit capture");
    s.app
        .doc
        .as_mut()
        .unwrap()
        .add_label((25, 20), "Notes", 24, [255; 4])
        .unwrap();
    let edited = s.app.doc.as_ref().unwrap().image.clone();
    assert!(!Arc::ptr_eq(&selected, &edited));
    s.assert_image_copy(&edited, vec![command_key(Key::C)]);
    s.assert_image_copy(&edited, vec![Event::Copy]);
    assert!(s.app.ocr.is_none());
}

#[test]
fn text_draft_still_supports_normal_text_copy() {
    let mut s = Session::new();
    s.app.load(RgbaImage::new(400, 200));
    s.app.type_text(Some((5, 5)));
    s.frame(vec![]);
    s.frame(vec![Event::Text("My label".into())]);
    s.frame(vec![command_key(Key::A)]);
    let out = s.frame(vec![Event::Copy]);
    assert!(
        out.platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, OutputCommand::CopyText(text) if text == "My label"))
    );
    assert!(s.app.copied_images.is_empty());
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
    s.history_icon(false);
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

#[test]
fn add_text_drag_undo_redo_and_resume_from_dashboard() {
    let mut s = Session::new();
    s.shot(80, true, false);
    s.click("Edit capture");
    s.frame(vec![]);
    let text_tool = pos2(249., 123.);
    s.gesture(text_tool, text_tool);
    assert_eq!(s.app.tool, Tool::Text);
    let at = pos2(240., 234.);
    s.gesture(at, at);
    assert!(s.app.draft.is_some());
    s.frame(vec![]);
    s.frame(vec![Event::Text("Drag me".into())]);
    assert_eq!(s.app.draft.as_ref().unwrap().text, "Drag me");
    s.click("Add text");
    assert!(s.app.draft.is_none());
    let start = s.app.doc.as_ref().unwrap().image.clone();
    let original = s.app.recent.snapshot()[0].image.clone();
    assert_ne!(original, start);
    let from = at + vec2(10., 5.);
    s.gesture(from, from);
    assert!(s.app.draft.is_none());
    s.gesture(from, from + vec2(110., 38.));
    assert_eq!(s.app.doc.as_ref().unwrap().image, start, "T must not move labels");
    s.key(Key::V);
    assert_eq!(s.app.tool, Tool::Move);
    s.gesture(from, from + vec2(110., 38.));
    let end = s.app.doc.as_ref().unwrap().image.clone();
    assert_ne!(start, end);
    assert_eq!(s.app.recent.snapshot()[0].image, original);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, start);
    s.history_icon(true);
    assert_eq!(s.app.doc.as_ref().unwrap().image, end);
    s.shot(200, true, false);
    s.click("Back to editor");
    s.gesture(from + vec2(110., 38.), from);
    assert_eq!(s.app.doc.as_ref().unwrap().image, start);
    s.history_icon(false);
    s.history_icon(false);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    assert!(!s.app.doc.as_ref().unwrap().can_undo());
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
}
fn pan_before_zoom_out() -> (Session, Vec2) {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(600, 360, image::Rgba([255; 4])));
    let center = pos2(395., 299.);
    let offset = vec2(73., -35.);
    let click = |pos, pressed| Event::PointerButton {
        pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::ALT,
    };
    s.click("+");
    assert_eq!(s.app.zoom, 1.25);
    s.frame(vec![Event::PointerMoved(center)]);
    s.frame(vec![click(center, true)]);
    s.frame(vec![Event::PointerMoved(center + offset)]);
    s.frame(vec![click(center + offset, false)]);
    assert_eq!(s.app.pan, offset);
    (s, offset)
}

fn alt_wheel(lines: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0., lines),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn editor_zoom_range_buttons() {
    let (mut s, offset) = pan_before_zoom_out();
    for _ in 0..12 { s.click("-"); }
    assert_eq!(s.app.zoom, 0.25);
    assert_eq!(s.app.pan, offset);
    s.click("+");
    assert!(s.app.zoom > 0.25);
    s.click("Fit");
    assert_eq!((s.app.zoom, s.app.pan), (1., Vec2::ZERO));
}

#[test]
fn editor_zoom_range_alt_wheel() {
    let (mut s, offset) = pan_before_zoom_out();
    for _ in 0..20 {
        s.frame_with_modifiers(vec![alt_wheel(-1.)], Modifiers::ALT);
    }
    assert_eq!(s.app.zoom, 0.25);
    assert!((s.app.pan - offset).length() < 0.01);
    s.frame_with_modifiers(vec![alt_wheel(1.)], Modifiers::ALT);
    assert!(s.app.zoom > 0.25);
    s.frame_with_modifiers(vec![alt_wheel(50.)], Modifiers::ALT);
    assert_eq!(s.app.zoom, 16.);
    s.frame_with_modifiers(vec![alt_wheel(-1.)], Modifiers::ALT);
    assert!(s.app.zoom < 16.);
}

#[test]
fn editor_zoom_range_quarter_scale_draw_and_undo() {
    let (mut s, offset) = pan_before_zoom_out();
    let center = pos2(395., 299.) + offset;
    s.frame_with_modifiers(vec![alt_wheel(-20.)], Modifiers::ALT);
    assert_eq!(s.app.zoom, 0.25);
    s.frame_with_modifiers(vec![], Modifiers::NONE);
    s.app.tool = Tool::Pen;
    let original = s.app.doc.as_ref().unwrap().image.clone();
    s.gesture(center - vec2(15., 0.), center + vec2(15., 0.));
    let edited = &s.app.doc.as_ref().unwrap().image;
    assert_eq!(edited.dimensions(), (600, 360));
    assert_ne!(edited[(300, 180)], original[(300, 180)]);
    assert_eq!(edited[(120, 180)], original[(120, 180)]);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
}

#[test]
fn editor_zoom_range_during_alt_drag() {
    for scale in [1., 2.] {
        let mut s = Session::new();
        s.pixels_per_point = scale;
        s.app.load(RgbaImage::from_pixel(600, 360, image::Rgba([255; 4])));
        let center = pos2(395., 299.);
        let grab = vec2(60., -25.);
        let start = center + grab;
        let button = |pos, pressed| Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::ALT,
        };
        s.frame_with_modifiers(vec![Event::PointerMoved(start)], Modifiers::ALT);
        s.frame_with_modifiers(vec![button(start, true)], Modifiers::ALT);
        let mut cursor = start;
        for lines in [-1., 2., -1., -20., 1.] {
            cursor += vec2(12., 5.);
            let before = s.app.zoom;
            s.frame_with_modifiers(vec![Event::PointerMoved(cursor), alt_wheel(lines)], Modifiers::ALT);
            assert!((s.app.zoom - before) * lines > 0., "zoom stayed at {before}");
            let point = (cursor - center - s.app.pan) / s.app.zoom;
            assert!((point - grab).length() < 0.01, "anchor shifted to {point:?}");
        }
        let zoom = s.app.zoom;
        s.frame_with_modifiers(vec![button(cursor, false)], Modifiers::ALT);
        s.frame(vec![]);
        assert_eq!(s.app.zoom, zoom);
        assert!(!s.app.doc.as_ref().unwrap().can_undo());
        assert!(s.app.stroke.is_empty() && s.app.pan_pointer.is_none());
    }
}

#[test]
fn editor_zoom_out_after_alt_drag_wheel() {
    let (mut s, offset) = pan_before_zoom_out();
    // The pointer is over the image center after panning. Keep that point
    // under the cursor when reaching the zoom limit and scrolling past it.
    for _ in 0..150 {
        s.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point, delta: vec2(0., -4.),
            phase: TouchPhase::Move, source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
    }
    assert_eq!(s.app.zoom, 0.25);
    assert!((s.app.pan - offset).length() < 0.01, "pan was {:?}", s.app.pan);
    s.click("Fit");
    assert_eq!(s.app.pan, Vec2::ZERO);
}

#[test]
fn editor_zoom_out_after_alt_drag_minus() {
    let (mut s, offset) = pan_before_zoom_out();
    for expected in [1., 0.8] {
        s.click("-");
        assert_eq!(s.app.zoom, expected);
        assert_eq!(s.app.pan, offset);
    }
    s.click("Fit");
    assert_eq!(s.app.pan, Vec2::ZERO);
}

#[test]
fn editor_pan_preserves_right_and_middle_drag_after_zoom() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(600, 360, image::Rgba([255; 4])));
    s.app.tool = Tool::Arrow;
    let center = pos2(395., 299.);
    for button in [PointerButton::Secondary, PointerButton::Middle] {
        s.app.fit();
        s.frame(vec![Event::PointerMoved(center)]);
        s.frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., 4.),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
        assert!(s.app.zoom > 1.);
        let click = |pos, pressed| Event::PointerButton {
            pos, button, pressed, modifiers: Modifiers::NONE,
        };
        s.frame(vec![click(center, true)]);
        let to = center + vec2(51., 20.);
        s.frame(vec![Event::PointerMoved(to)]);
        s.frame(vec![click(to, false)]);
        assert!(s.app.pan.x > 40. && s.app.pan.y > 10.);
        assert!(s.app.stroke.is_empty());
    }
}

#[test]
fn editor_pan_at_fit_and_outside_canvas_is_bounded() {
    let mut s = Session::new();
    s.pixels_per_point = 2.;
    s.app.load(RgbaImage::from_pixel(300, 160, image::Rgba([255; 4])));
    s.app.tool = Tool::Text;
    let from = pos2(395., 299.);
    let button = |pos, pressed| Event::PointerButton {
        pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::ALT,
    };
    s.frame(vec![Event::PointerMoved(from)]);
    s.frame(vec![button(from, true)]);
    s.frame(vec![button(from, false)]);
    assert!(s.app.draft.is_none());
    s.frame(vec![button(from, true)]);
    let to = from + vec2(73., 25.);
    s.frame(vec![Event::PointerMoved(to), button(to, false)]);
    s.frame(vec![]);
    assert_eq!(s.app.pan, to - from);
    s.frame(vec![button(to, true)]);
    let outside = pos2(-2000., 1800.);
    s.frame(vec![Event::PointerMoved(outside)]);
    s.frame(vec![button(outside, false)]);
    assert!(s.app.pan.x < 0. && s.app.pan.x.abs() < 395.);
    assert!(s.app.pan.y > 0. && s.app.pan.y < 245.);
    assert!(s.app.pan_pointer.is_none() && s.app.draft.is_none());
    s.click("Fit");
    assert_eq!(s.app.pan, Vec2::ZERO);
}

#[test]
fn editor_pan_keeps_tools_and_pixels_intact() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(600, 360, image::Rgba([255; 4])));
    let d = s.app.doc.as_mut().unwrap();
    d.add_label((280, 170), "Pan", 24, [0, 0, 0, 255]).unwrap();
    let original = d.image.clone();
    let start = pos2(395., 299.);
    let offset = vec2(66., -38.);
    for tool in [Tool::Pen, Tool::Move, Tool::Text, Tool::Arrow, Tool::Crop] {
        s.app.tool = tool;
        s.app.selected_layer = Some(0);
        s.app.zoom = 2.;
        s.app.pan = Vec2::ZERO;
        s.frame(vec![Event::PointerMoved(start)]);
        s.frame(vec![Event::PointerButton {
            pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::ALT,
        }]);
        // Alt may be released before the mouse button.
        s.frame(vec![Event::PointerMoved(start + offset)]);
        assert_eq!(s.app.pan, offset);
        s.frame(vec![Event::PointerButton {
            pos: start + offset, button: PointerButton::Primary, pressed: false,
            modifiers: Modifiers::NONE,
        }]);
        assert_eq!(s.app.pan, offset);
        assert!(s.app.stroke.is_empty() && s.app.moving_layer.is_none() && s.app.draft.is_none());
        assert_eq!(s.app.selected_layer, Some(0));
        assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    }
    s.click("Fit");
    assert_eq!(s.app.pan, Vec2::ZERO);
    assert_eq!(s.app.zoom, 1.);
    s.app.tool = Tool::Pen;
    s.gesture(start, start + offset);
    assert_ne!(s.app.doc.as_ref().unwrap().image, original);
}

#[test]
fn drag_zoomed_and_panned_label_cancel_then_clamp() {
    let mut s = Session::new();
    s.app
        .load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    s.app.tool = Tool::Move;
    let d = s.app.doc.as_mut().unwrap();
    d.add_label((150, 93), "Move", 24, [0, 0, 0, 255]).unwrap();
    let original = d.image.clone();
    s.app.zoom = 2.;
    s.app.pan = vec2(14., 19.);
    s.frame(vec![]);
    // The viewport center at minimum size is (395,299).
    let from = pos2(395., 299.) + s.app.pan + vec2(-42., -7.) * s.app.zoom;
    let pointer = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    s.frame(vec![Event::PointerMoved(from)]);
    s.frame(vec![pointer(from, true)]);
    let target = from + vec2(77., 40.);
    s.frame(vec![Event::PointerMoved(target)]);
    assert!(s.app.moving_layer.is_some());
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    let escape = |pressed| Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    s.frame(vec![escape(true)]);
    s.frame(vec![escape(false), pointer(target, false)]);
    assert!(s.app.moving_layer.is_none());
    assert!(s.app.draft.is_none());
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    s.gesture(from, from + vec2(100., 40.));
    let (_, r) = s
        .app
        .doc
        .as_ref()
        .unwrap()
        .hit_label(pos2(205., 120.))
        .unwrap();
    assert_eq!(r.min, pos2(200., 113.));
    s.gesture(from + vec2(100., 40.), pos2(1200., 880.));
    let (_, r) = s
        .app
        .doc
        .as_ref()
        .unwrap()
        .hit_label(pos2(399., 219.))
        .unwrap();
    assert_eq!(r.max, pos2(400., 220.));
}

#[test]
fn right_click_opens_the_selected_original_and_cleans_up() {
    let mut s = Session::new();
    s.shot(48, true, true);
    s.shot(109, true, false);
    s.click("Edit capture");
    s.app
        .doc
        .as_mut()
        .unwrap()
        .add_label((90, 45), "Keep me", 35, [255; 4])
        .unwrap();
    let edited = s.app.doc.as_ref().unwrap().image.clone();
    s.click("Dashboard (2)");
    s.right_click(pos2(53., 258.));
    assert_eq!(s.app.dashboard.selected, Some(1));
    s.click("Open in default viewer");
    assert!(!Popup::is_any_open(&s.ctx));
    let (mode, path) = s.app.viewer.requests[0].clone();
    assert_eq!(mode, Target::Default);
    assert!(image::open(&path).unwrap().into_rgba8() == *s.app.recent.snapshot()[1].image);
    s.right_click(pos2(495., 225.));
    s.click("Open with...");
    assert!(s.app.dashboard.confirming());
    assert_eq!(s.app.viewer.requests.len(), 1);
    let first = s.app.viewer.apps.first().map(|a| a.0.clone());
    s.click(first.as_deref().unwrap_or("Use default viewer"));
    let (mode, second) = s.app.viewer.requests[1].clone();
    assert_eq!(
        mode,
        if first.is_some() {
            Target::App(0)
        } else {
            Target::Default
        }
    );
    assert!(image::open(&second).unwrap().into_rgba8() == *s.app.recent.snapshot()[1].image);
    assert!(s.app.dashboard.shown);
    assert!(Arc::ptr_eq(&s.app.doc.as_ref().unwrap().image, &edited));
    s.right_click(pos2(53., 258.));
    s.click("Remove from history");
    assert!(!path.exists() && !second.exists());
    assert_eq!(s.app.recent.len(), 1);
    s.click("Open in viewer");
    let (mode, last) = s.app.viewer.requests[2].clone();
    assert_eq!(mode, Target::Default);
    assert!(image::open(&last).unwrap().into_rgba8() == *s.app.recent.snapshot()[0].image);
    s.click("Back to editor");
    assert!(last.exists());
    assert!(Arc::ptr_eq(&s.app.doc.as_ref().unwrap().image, &edited));
    drop(s);
    assert!(!last.exists());
}

#[test]
fn dashboard_resumes_the_same_document_and_view_across_navigation() {
    let mut s = Session::new();
    s.shot(80, true, true);
    s.click("Edit capture");
    s.app
        .doc
        .as_mut()
        .unwrap()
        .add_label((10, 23), "Test", 26, [255; 4])
        .unwrap();
    let edited = s.app.doc.as_ref().unwrap().image.clone();
    s.app.zoom = 2.;
    s.app.pan = vec2(15., 11.);
    s.app.ocr = Some(Recognition {
        language: Default::default(),
        translator: Default::default(),
        text: "Corrected".into(),
        pending: None,
        error: String::new(),
    });
    s.shot(90, false, false);
    s.click("Dashboard (2)");
    assert_eq!(s.app.dashboard.selected, Some(1));
    s.click("Resume editing");
    assert!(!s.app.dashboard.shown);
    assert_eq!(s.app.ocr.as_ref().unwrap().text, "Corrected");
    assert_eq!(s.app.zoom, 2.);
    assert_eq!(s.app.pan, vec2(15., 11.));
    s.click("Dashboard (2)");
    s.key(Key::Enter);
    assert!(!s.app.dashboard.shown && !s.app.dashboard.confirming());
    s.click("Dashboard (2)");
    s.click("Dashboard (2)");
    assert!(!s.app.dashboard.shown);
    assert!(Arc::ptr_eq(&s.app.doc.as_ref().unwrap().image, &edited));
    s.history_icon(false);
    assert!(s.app.doc.as_ref().unwrap().can_redo());
    s.click("Dashboard (2)");
    s.right_click(pos2(495., 225.));
    s.click("Resume editing");
    assert!(!s.app.dashboard.shown);
    s.history_icon(true);
    assert!(s.app.doc.as_ref().unwrap().image == edited);
}

#[test]
fn dismissing_menu_and_arriving_shots_cannot_replace_an_edit() {
    let mut s = Session::new();
    s.shot(55, true, false);
    s.click("Edit capture");
    s.app
        .doc
        .as_mut()
        .unwrap()
        .add_label((25, 20), "Notes", 24, [255; 4])
        .unwrap();
    s.click("Dashboard (1)");
    s.right_click(pos2(495., 225.));
    s.key(Key::Escape);
    assert!(s.app.dashboard.shown && !Popup::is_any_open(&s.ctx));
    s.right_click(pos2(495., 225.));
    s.click("Edit original...");
    assert!(s.app.dashboard.confirming());
    s.click("Cancel");
    s.right_click(pos2(55., 180.));
    s.shot(120, true, true);
    s.frame(vec![]);
    assert!(!Popup::is_any_open(&s.ctx));
    assert_eq!(s.app.dashboard.selected, Some(2));
    assert!(s.app.viewer.requests.is_empty());
    s.key(Key::Escape);
    assert!(!s.app.dashboard.shown);
    assert!(s.app.doc.as_ref().unwrap().can_undo());
    s.app.load(RgbaImage::new(320, 100));
    assert_eq!(s.app.editing_id, None);
}

#[test]
fn cancel_picker_and_clear_history_preserve_the_current_edit() {
    let mut s = Session::new();
    s.shot(73, true, false);
    s.click("Edit capture");
    s.app
        .doc
        .as_mut()
        .unwrap()
        .add_label((30, 30), "Important", 28, [255; 4])
        .unwrap();
    let edited = s.app.doc.as_ref().unwrap().image.clone();
    s.click("Dashboard (1)");
    s.right_click(pos2(455., 211.));
    s.click("Open with...");
    s.click("Cancel");
    assert!(!s.app.dashboard.confirming() && s.app.viewer.requests.is_empty());
    s.click("Open in viewer");
    let path = s.app.viewer.requests[0].1.clone();
    s.click("Clear");
    s.click("Clear captures");
    assert!(!s.app.dashboard.shown && !path.exists());
    assert!(Arc::ptr_eq(&s.app.doc.as_ref().unwrap().image, &edited));
    assert!(s.app.doc.as_ref().unwrap().can_undo());
}

#[test]
fn language_picker_is_scoped_to_the_selected_capture() {
    let mut s = Session::new();
    s.shot(42, true, false);
    s.click("Languages...");
    assert!(s.app.dashboard.confirming());
    assert_eq!(s.app.dashboard.target, 0);
    assert!(!s.app.dashboard.english.busy());
    s.click("Cancel");
    assert!(!s.app.dashboard.confirming());
    s.click("Languages...");
    s.shot(71, true, false);
    assert!(!s.app.dashboard.confirming());
    assert!(!s.app.dashboard.english.busy());
    assert!(s.app.copied_images.is_empty());
}

#[test]
fn dashboard_english_preview_is_opt_in_and_preserves_original() {
    let mut s = Session::new();
    let mut image = RgbaImage::from_pixel(520, 94, image::Rgba([255; 4]));
    crate::native::label(
        &mut image,
        (109, 21),
        "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}",
        24,
        [0, 0, 0, 255],
    )
    .unwrap();
    let source = Arc::new(image);
    let id = s.app.recent.add(source.clone(), Mode::Free, false);
    s.app.dashboard.arrived(id, true);
    s.click("Translate to English");
    assert!(!s.app.dashboard.confirming());
    let start = std::time::Instant::now();
    while s.app.dashboard.english.busy() {
        assert!(start.elapsed().as_secs() < 20);
        std::thread::sleep(std::time::Duration::from_millis(15));
        s.frame(vec![]);
    }
    assert!(s.app.dashboard.english.showing, "{}", s.app.status);
    let translated = s.app.dashboard.english.image.clone().unwrap();
    assert_ne!(source, translated);
    assert_eq!(source.dimensions(), translated.dimensions());
    assert!(s.app.copied_images.is_empty());
    assert!(s.app.doc.is_none() && s.app.ocr.is_none());
    assert_eq!(s.app.recent.len(), 1);
    assert!(Arc::ptr_eq(&s.app.recent.snapshot()[0].image, &source));
    s.click("Original");
    assert!(!s.app.dashboard.english.showing);
    s.click("English");
    assert!(s.app.dashboard.english.showing);
    s.click("Copy image");
    assert!(Arc::ptr_eq(
        &s.app.copied_images.pop().unwrap(),
        &translated
    ));
    s.assert_image_copy(&source, vec![Event::Copy]);
    s.shot(96, true, false);
    assert!(s.app.dashboard.english.image.is_none());
}

#[test]
fn translated_zoom_pan_fit_and_png() {
    let mut s = Session::new();
    s.shot(12, true, false);
    let original = s.app.recent.snapshot()[0].clone();
    let mut pixels = (*original.image).clone();
    pixels.put_pixel(1799, 899, image::Rgba([250, 231, 90, 255]));
    let translated = Arc::new(pixels);
    let dash = &mut s.app.dashboard;
    dash.arrived(original.id, true);
    dash.english.id = Some(original.id);
    dash.english.image = Some(translated.clone());
    dash.english.showing = true;
    s.click("+");
    assert_eq!(s.app.dashboard.image_view.zoom, 1.25);
    s.click("−");
    assert_eq!(s.app.dashboard.image_view.zoom, 1.);
    for _ in 0..4 {
        s.click("+");
    }
    let p = pos2(520., 260.);
    s.frame(vec![Event::PointerMoved(p), Event::PointerButton {
        pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE,
    }]);
    let q = p + vec2(40., 20.);
    s.frame(vec![Event::PointerMoved(q)]);
    s.frame(vec![Event::PointerButton {
        pos: q, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE,
    }]);
    assert!(s.app.dashboard.image_view.pan.x > 0.);
    let zoom = s.app.dashboard.image_view.zoom;
    s.click("Original");
    assert!(!s.app.dashboard.english.showing);
    s.assert_image_copy(&original.image, vec![Event::Copy]);
    s.click("English");
    assert_eq!(s.app.dashboard.image_view.zoom, zoom);
    s.click("Save image"); // cancel
    assert!(s.app.dashboard.english.showing);
    s.app.dashboard.save_destination = Some(std::env::temp_dir());
    s.click("Save image");
    assert!(s.app.status.starts_with("Save failed."));
    assert!(s.app.dashboard.english.showing);
    let path = std::env::temp_dir().join(format!("snapink-translated-{}.png", std::process::id()));
    assert!(!path.exists());
    s.app.dashboard.save_destination = Some(path.clone());
    s.click("Save image");
    assert_eq!(s.app.status, "Image saved");
    let saved = image::open(&path).unwrap().into_rgba8();
    std::fs::remove_file(path).unwrap();
    assert_eq!(&saved, translated.as_ref());
    assert!(s.app.copied_images.is_empty());
    assert!(Arc::ptr_eq(&original.image, &s.app.recent.snapshot()[0].image));
    s.click("Copy image");
    assert!(Arc::ptr_eq(&translated, &s.app.copied_images.pop().unwrap()));
    s.click("Fit");
    assert_eq!(s.app.dashboard.image_view.zoom, 1.);
    assert_eq!(s.app.dashboard.image_view.pan, Vec2::ZERO);
    s.frame(vec![Event::PointerMoved(p)]);
    let wheel = |delta| Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0., delta),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    s.frame(vec![wheel(4.)]);
    assert!(s.app.dashboard.image_view.zoom > 1.);
    s.frame(vec![wheel(-8.)]);
    assert_eq!(s.app.dashboard.image_view.zoom, 1.);
}

#[test]
fn translated_zoom_bounds_and_anchor() {
    let mut view = ImageView::default();
    view.zoom_by(2., vec2(17., 22.));
    assert_eq!(view.pan, vec2(-17., -22.));
    view.zoom_by(100., Vec2::ZERO);
    assert_eq!(view.zoom, 16.);
    view.zoom_by(0.001, Vec2::ZERO);
    assert_eq!(view.zoom, 1.);
}

#[test]
#[ignore = "Requires the staged offline model and CPU worker"]
fn model_dashboard_languages_and_image_copy() {
    let mut s = Session::new();
    let image = Arc::new(crate::native::text_card("Good morning", 42).unwrap());
    let id = s.app.recent.add(image.clone(), Mode::Free, false);
    s.app.dashboard.arrived(id, true);
    s.click("Languages...");
    s.click("English");
    s.click("Simplified Chinese");
    assert_eq!(s.app.dashboard.target, 1);
    assert!(s.app.dashboard.confirming());
    s.click("Translate");
    assert!(s.app.dashboard.english.busy());
    let start = std::time::Instant::now();
    while s.app.dashboard.english.busy() {
        assert!(start.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.frame(vec![]);
    }
    assert!(s.app.dashboard.english.showing, "{}", s.app.status);
    s.click("Original");
    s.click("Simplified Chinese");
    s.click("+");
    assert!(s.app.dashboard.image_view.zoom > 1.);
    s.click("Copy image");
    let translated = s.app.copied_images.pop().unwrap();
    let path = std::env::temp_dir().join(format!("snapink-model-{}.png", std::process::id()));
    assert!(!path.exists());
    s.app.dashboard.save_destination = Some(path.clone());
    s.click("Save image");
    let png = image::open(&path).unwrap().into_rgba8();
    std::fs::remove_file(path).unwrap();
    assert_eq!(&png, translated.as_ref());
    assert_ne!(*translated, *image);
    assert_eq!(*s.app.recent.snapshot()[0].image, *image);
    let result =
        ocr::recognize_in((*translated).clone(), "zh-Hans-local".to_string().into()).unwrap();
    assert!(result.contains('早'), "{result}");
}

#[test]
fn original_zoom_copy_save_and_new_capture_reset() {
    let mut s = Session::new();
    s.shot(12, true, false);
    let original = s.app.recent.snapshot()[0].clone();
    s.app.dashboard.arrived(original.id, true);
    s.click("+");
    s.click("+");
    s.click("−");
    assert_eq!(s.app.dashboard.image_view.zoom, 1.25);
    s.click("Copy image");
    assert!(Arc::ptr_eq(&original.image, &s.app.copied_images.pop().unwrap()));
    let path = std::env::temp_dir().join(format!("snapink-original-{}.png", std::process::id()));
    assert!(!path.exists());
    s.app.dashboard.save_destination = Some(path.clone());
    s.click("Save image");
    let saved = image::open(&path).unwrap().into_rgba8();
    std::fs::remove_file(path).unwrap();
    assert_eq!(&saved, original.image.as_ref());
    s.shot(78, true, false);
    s.frame(vec![]);
    assert_eq!(s.app.dashboard.image_view.zoom, 1.);
    assert_eq!(s.app.dashboard.image_view.pan, Vec2::ZERO);
}

#[test]
fn bottom_actions_are_ordered_and_visible_at_minimum_size() {
    let mut s = Session::new();
    s.shot(12, true, false);
    let id = s.app.recent.snapshot()[0].id;
    s.app.dashboard.arrived(id, true);
    s.assert_bottom_actions();
    s.click("Edit capture");
    s.assert_bottom_actions();
}

#[test]
fn mac_display_layout_sweep() {
    use crate::display_tests::{EXTERNAL, RETINA};
    let mut s = Session::new();
    s.shot(71, true, false);
    for dashboard in [true, false] {
        if !dashboard {
            s.click("Edit capture");
        }
        for (screens, scale) in [(RETINA, 2.), (EXTERNAL, 1.)] {
            s.pixels_per_point = scale;
            for &(w, h) in screens {
                let full = vec2(w as f32, h as f32);
                // Reserve space for the menu, title bar and Dock, then resize the window.
                let available = vec2(full.x, (full.y - 110.).max(490.));
                let minimum = vec2(790., 490.);
                for size in [full, available, (available + minimum) * 0.5] {
                    s.size = size;
                    s.assert_bottom_actions();
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn mac_display_layout_runner_modes() {
    // Additional low-resolution modes reported by the hosted Macs.
    // At 640x480 even a full screen is smaller than the 790x490 minimum.
    // Check the minimum content size there, without claiming desktop fit.
    let mut s = Session::new();
    s.shot(71, true, false);
    for dashboard in [true, false] {
        if !dashboard {
            s.click("Edit capture");
        }
        for (width, height) in [(640, 480), (960, 540), (1024, 576), (1344, 756), (1344, 1008)] {
            for chrome in [0, 110] {
                s.size = vec2(width.max(790) as f32, (height - chrome).max(490) as f32);
                s.assert_bottom_actions();
            }
        }
    }
}

#[test]
fn macbook_neo_retina_drag_zoom_and_png() {
    for &(w, h) in crate::display_tests::NEO {
        let mut s = Session::new();
        s.size = vec2(w as f32, h as f32);
        s.pixels_per_point = 2.;
        let mut pixels = RgbaImage::from_pixel(2 * w, 2 * h, image::Rgba([255; 4]));
        let source = Arc::new(pixels.clone());
        pixels.put_pixel(2 * w - 1, 2 * h - 1, image::Rgba([5, 20, 90, 255]));
        let translated = Arc::new(pixels);
        let id = s.app.recent.add(source.clone(), Mode::Free, false);
        let dash = &mut s.app.dashboard;
        dash.arrived(id, true);
        dash.english.id = Some(id);
        dash.english.image = Some(translated.clone());
        for (label, expected) in [("Original", &source), ("English", &translated)] {
            s.click(label);
            s.assert_bottom_actions();
            s.click("+");
            s.click("+");
            s.click("−");
            assert_eq!(s.app.dashboard.image_view.zoom, 1.25);
            let p = pos2(s.size.x * 0.6, s.size.y * 0.55);
            let q = p + vec2(25., 12.);
            let pointer = |pos, pressed| Event::PointerButton {
                pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
            };
            s.frame(vec![Event::PointerMoved(p), pointer(p, true)]);
            s.frame(vec![Event::PointerMoved(q)]);
            s.frame(vec![pointer(q, false)]);
            assert_ne!(s.app.dashboard.image_view.pan, Vec2::ZERO, "{label} {w}x{h}");
            s.click("Copy image");
            assert!(Arc::ptr_eq(&s.app.copied_images.pop().unwrap(), expected));
            let path = std::env::temp_dir().join(format!(
                "snapink-neo-{}-{w}-{label}.png", std::process::id()
            ));
            assert!(!path.exists());
            s.app.dashboard.save_destination = Some(path.clone());
            s.click("Save image");
            let saved = image::open(&path).unwrap().into_rgba8();
            std::fs::remove_file(path).unwrap();
            assert_eq!(saved.dimensions(), (2 * w, 2 * h));
            assert!(saved == **expected, "{label} {w}x{h} export");
            s.click("Fit");
            assert_eq!(s.app.dashboard.image_view.zoom, 1.);
            assert_eq!(s.app.dashboard.image_view.pan, Vec2::ZERO);
            s.size.y = h as f32 - 110.;
            s.assert_bottom_actions();
        }
        s.click("Edit capture");
        s.assert_bottom_actions();
        let output = s.frame(vec![]);
        let texture = s.app.texture.as_ref().unwrap().id();
        let rect = output.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh.calc_bounds()),
            _ => None,
        }).expect("editor image");
        let scale = rect.width() / (2 * w) as f32;
        let point = rect.center();
        s.key(Key::T);
        s.gesture(point, point);
        s.frame(vec![Event::Text("Retina".into())]);
        s.click("Add text");
        for tool in [Tool::Text, Tool::Box] {
            if tool == Tool::Box {
                s.app.select_tool(tool);
                s.gesture(point - vec2(70., 40.), point + vec2(70., 40.));
            }
            s.key(Key::V);
            let before = s.app.doc.as_ref().unwrap().layer_bounds(0).unwrap();
            let grab = rect.min + before.center().to_vec2() * scale;
            let delta = vec2(72., 36.);
            s.gesture(grab, grab + delta * scale);
            assert_eq!(s.app.doc.as_ref().unwrap().layer_bounds(0), Some(before.translate(delta)));
            s.assert_bottom_actions();
            s.key(Key::Delete);
            assert!(s.app.doc.as_ref().unwrap().image == source);
        }
        s.click("Copy");
        assert!(s.app.copied_images.pop().unwrap() == source);
    }
}

#[test]
fn label_keys_respect_text_focus_escape_and_document_changes() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    s.app.tool = Tool::Pen;
    s.app.type_text(Some((15, 20)));
    s.frame(vec![]);
    s.key(Key::T);
    s.key(Key::V);
    assert_eq!(s.app.tool, Tool::Pen);
    s.click("Cancel");
    s.key(Key::T);
    let d = s.app.doc.as_mut().unwrap();
    d.add_label((160, 90), "Original", 30, [0, 0, 0, 255]).unwrap();
    let original = d.image.clone();
    let at = pos2(365., 290.);
    s.gesture(at, at);
    assert_eq!(s.app.selected_layer, Some(0));
    s.key(Key::Escape);
    s.key(Key::Delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    s.app.selected_layer = Some(0);
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    assert_eq!(s.app.selected_layer, None);
    s.key(Key::Enter);
    assert!(s.app.draft.is_none());
}

#[test]
fn text_shortcut_double_click_apply_cancel_and_delete() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    let d = s.app.doc.as_mut().unwrap();
    d.add_label((15, 20), "First", 24, [255, 0, 0, 255]).unwrap();
    let first = d.image.clone();
    d.add_label((160, 90), "Second", 30, [0, 0, 255, 255]).unwrap();
    let both = d.image.clone();
    s.frame(vec![]);
    s.key(Key::T);
    assert_eq!(s.app.tool, Tool::Text);
    let at = pos2(365., 290.);
    s.gesture(at, at);
    assert_eq!(s.app.selected_layer, Some(1));
    assert!(s.app.draft.is_none());
    s.gesture(at, at);
    let draft = s.app.draft.as_ref().expect("double click should edit");
    assert_eq!(draft.text, "Second");
    assert_eq!(draft.font, 30);
    s.frame(vec![]);
    s.key(Key::Delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, both);
    s.frame(vec![command_key(Key::A)]);
    s.frame(vec![Event::Text("Changed".into())]);
    assert_eq!(s.app.draft.as_ref().unwrap().text, "Changed");
    s.click("Cancel");
    assert_eq!(s.app.doc.as_ref().unwrap().image, both);
    s.key(Key::Enter);
    let draft = s.app.draft.as_mut().unwrap();
    assert_eq!(draft.text, "Second");
    draft.font = 21;
    s.frame(vec![command_key(Key::A)]);
    s.frame(vec![Event::Text("Hello\nWorld".into())]);
    s.click("Apply");
    let d = s.app.doc.as_ref().unwrap();
    assert_eq!(d.label_text(1), Some((Some("Hello\nWorld"), 21)));
    let edited = d.image.clone();
    assert_ne!(edited, both);
    s.click("Edit text");
    assert_eq!(s.app.draft.as_ref().unwrap().text, "Hello\nWorld");
    s.click("Cancel");
    assert_eq!(s.app.selected_layer, Some(1));
    s.key(Key::Delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, first);
    s.key(Key::Delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, first);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, edited);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, both);
    s.history_icon(true);
    assert_eq!(s.app.doc.as_ref().unwrap().image, edited);
    s.history_icon(true);
    assert_eq!(s.app.doc.as_ref().unwrap().image, first);
}

#[test]
fn native_delete_undo_and_redo_respect_text_focus() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    let doc = s.app.doc.as_mut().unwrap();
    let base = doc.image.clone();
    doc.add_label((160, 90), "Keep", 30, [255, 0, 0, 255]).unwrap();
    let annotated = doc.image.clone();
    s.frame(vec![]);
    s.key(Key::T);
    let p = pos2(365., 290.);
    s.gesture(p, p);
    s.key(Key::Enter);
    s.frame(vec![command_key(Key::A)]);
    // The key labelled Delete on Apple keyboards sends Backspace.
    let delete = if cfg!(target_os = "macos") {
        Key::Backspace
    } else {
        Key::Delete
    };
    s.key(delete);
    assert!(s.app.draft.as_ref().unwrap().text.is_empty());
    assert_eq!(s.app.doc.as_ref().unwrap().image, annotated);
    s.click("Cancel");
    s.key(delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, base);
    for (redo, expected) in [(false, annotated), (true, base)] {
        let mut event = command_key(Key::Z);
        let Event::Key { modifiers, .. } = &mut event else {
            unreachable!()
        };
        modifiers.shift = redo;
        s.frame(vec![Event::ModifiersChanged(*modifiers), event]);
        assert_eq!(s.app.doc.as_ref().unwrap().image, expected);
        let mut release = command_key(Key::Z);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        s.frame(vec![release, Event::ModifiersChanged(Modifiers::NONE)]);
    }
}

#[test]
fn delete_while_dragging_only_removes_grabbed_label() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    let d = s.app.doc.as_mut().unwrap();
    d.add_label((20, 30), "Keep", 24, [0, 0, 0, 255]).unwrap();
    let keep = d.image.clone();
    d.add_label((160, 90), "Delete", 24, [255, 0, 0, 255]).unwrap();
    let original = d.image.clone();
    s.frame(vec![]);
    s.key(Key::V);
    let pointer = |pos, pressed| Event::PointerButton {
        pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
    };
    let start = pos2(365., 290.);
    let end = pos2(225., 230.);
    s.frame(vec![Event::PointerMoved(start)]);
    s.frame(vec![pointer(start, true)]);
    s.frame(vec![Event::PointerMoved(end)]);
    assert!(s.app.moving_layer.is_some());
    s.key(Key::Delete);
    s.frame(vec![pointer(end, false)]);
    assert!(s.app.moving_layer.is_none() && s.app.draft.is_none());
    assert_eq!(s.app.doc.as_ref().unwrap().image, keep);
    s.history_icon(false);
    assert_eq!(s.app.doc.as_ref().unwrap().image, original);
    s.gesture(start, end);
    assert_eq!(s.app.selected_layer, Some(1));
    s.key(Key::Delete);
    assert_eq!(s.app.doc.as_ref().unwrap().image, keep);
}

#[test]
fn v_moves_first_annotation_and_never_draws_on_empty_space() {
    for tool in [Tool::Pen, Tool::Arrow, Tool::Box, Tool::Highlight, Tool::Blackout] {
        let mut s = Session::new();
        s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
        s.app.select_tool(tool);
        s.frame(vec![]);
        let a = pos2(245., 230.);
        s.gesture(a, a + vec2(90., 40.));
        let before = s.app.doc.as_ref().unwrap().image.clone();
        let bounds = s.app.doc.as_ref().unwrap().layer_bounds(0).unwrap();
        let mut release = command_key(Key::V);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        s.frame(vec![command_key(Key::V), release]);
        assert_eq!(s.app.tool, tool);
        s.key(Key::V);
        assert_eq!(s.app.tool, Tool::Move);
        s.gesture(pos2(480., 360.), pos2(390., 280.));
        assert_eq!(s.app.doc.as_ref().unwrap().image, before);
        assert!(s.app.draft.is_none());
        let delta = vec2(100., 60.);
        let grab = a + vec2(1., 1.);
        s.gesture(grab, grab + delta);
        let doc = s.app.doc.as_ref().unwrap();
        assert_eq!(doc.layer_bounds(0), Some(bounds.translate(delta)), "{tool:?}");
        assert_ne!(doc.image, before);
        s.history_icon(false);
        assert_eq!(s.app.doc.as_ref().unwrap().image, before);
        s.history_icon(true);
        s.gesture(grab + delta, grab + delta);
        s.key(Key::Delete);
        assert!(s.app.doc.as_ref().unwrap().layer_bounds(0).is_none());
        s.key(Key::T);
        assert_eq!(s.app.tool, Tool::Text);
    }
}

#[test]
fn move_from_empty_space_inside_annotation_bounds() {
    for tool in [Tool::Box, Tool::Arrow, Tool::Pen] {
        let mut s = Session::new();
        s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
        s.app.select_tool(tool);
        s.frame(vec![]);
        let a = pos2(245., 230.);
        s.gesture(a, a + vec2(100., 70.));
        s.key(Key::V);
        let before = s.app.doc.as_ref().unwrap().layer_bounds(0).unwrap();
        let grab = a + vec2(20., 50.);
        let delta = vec2(65., 30.);
        s.gesture(grab, grab + delta);
        assert_eq!(s.app.doc.as_ref().unwrap().layer_bounds(0), Some(before.translate(delta)), "{tool:?}");
        s.gesture(grab + delta, grab);
        assert_eq!(s.app.doc.as_ref().unwrap().layer_bounds(0), Some(before));
    }
}

#[test]
fn selected_box_moves_even_when_grabbed_over_another_stroke() {
    let mut s = Session::new();
    s.app.load(RgbaImage::from_pixel(400, 220, image::Rgba([255; 4])));
    let doc = s.app.doc.as_mut().unwrap();
    doc.draw(Tool::Box, &[pos2(20., 20.), pos2(140., 130.)], 3., Color32::RED);
    doc.draw(Tool::Pen, &[pos2(50., 70.), pos2(120., 70.)], 4., Color32::BLUE);
    let outline = doc.layer_bounds(0).unwrap();
    let stroke = doc.layer_bounds(1);
    s.frame(vec![]);
    s.key(Key::V);
    let edge = pos2(215., 245.);
    s.gesture(edge, edge);
    assert_eq!(s.app.selected_layer, Some(0));
    let grab = pos2(275., 259.);
    let delta = vec2(80., 10.);
    s.gesture(grab, grab + delta);
    let doc = s.app.doc.as_ref().unwrap();
    assert_eq!(doc.layer_bounds(1), stroke);
    assert_eq!(doc.layer_bounds(0), Some(outline.translate(delta)));
}
