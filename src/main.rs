#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::{capture, editor, native, ocr};
macro_rules! platform_hint {
    ($s:literal) => {{
        #[cfg(windows)]
        {
            $s
        }
        #[cfg(target_os = "macos")]
        {
            $s.replace("Ctrl", "Cmd")
        }
    }};
}
#[cfg(windows)]
mod capture;
mod controls;
mod dashboard;
mod edit;
#[cfg(windows)]
mod editor;
#[cfg(windows)]
mod english;
#[cfg(windows)]
mod english_paint;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod ocr;
#[cfg(windows)]
mod offline;
#[cfg(windows)]
mod translation_ocr;
mod output;
mod recent;
mod settings;
mod style;
#[cfg(windows)]
mod translation;
#[cfg(windows)]
mod tray;
mod view;
mod viewer;
#[cfg(windows)]
mod zh_local;
#[cfg(windows)]
mod zh_rules;
use capture::Action;
use settings::{Mode, Output, Prefs, Shortcut};

use edit::{Document, Tool};
use eframe::egui::*;
use image::RgbaImage;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    path::Path,
    sync::mpsc::{self, Receiver},
    thread,
};
use style::*;

fn main() {
    let arg = std::env::args_os().nth(1);
    let quiet = arg.as_deref() == Some(std::ffi::OsStr::new("--tray"));
    #[cfg(windows)]
    if (arg.is_none() || quiet) && tray::restore_existing(quiet) {
        return;
    }
    let icon = IconData {
        rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_active(!quiet)
            .with_inner_size([1060., 710.])
            .with_min_inner_size([790., 490.]),
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "SnapInk",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    ) {
        #[cfg(target_os = "macos")]
        eprintln!("Unable to open SnapInk. {e}");
        #[cfg(windows)]
        {
            use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
            let msg: Vec<_> = format!("Unable to open SnapInk. {e}\0")
                .encode_utf16()
                .collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    msg.as_ptr(),
                    w!("SnapInk"),
                    MB_ICONERROR,
                );
            }
        }
    }
}
struct App {
    hwnd: isize,
    worker: u32,
    join: Option<thread::JoinHandle<()>>,
    prefs: Prefs,
    active: [bool; 2],
    tray: bool,
    start_hidden: bool,
    exit: bool,
    settings_open: bool,
    pending_keys: [Shortcut; 2],
    startup: bool,
    feedback: String,
    events: Receiver<capture::Event>,
    recent: recent::Recent,
    dashboard: dashboard::Dashboard,
    viewer: viewer::Viewer,
    editing_id: Option<u64>,
    direct_copy_id: Option<u64>,
    #[cfg(test)]
    copied_images: Vec<std::sync::Arc<RgbaImage>>,
    doc: Option<Document>,
    texture: Option<TextureHandle>,
    tool: Tool,
    swatch: usize,
    width: i32,
    font: i32,
    stroke: Vec<Pos2>,
    moving_layer: Option<view::LayerDrag>,
    selected_layer: Option<usize>,
    ignore_layer_release: bool,
    zoom: f32,
    pan: Vec2,
    draft: Option<Draft>,
    ocr: Option<Recognition>,
    status: String,
}
struct Draft {
    editing: Option<usize>,
    field_id: Option<Id>,
    font: i32,
    clipped: bool,
    point: Option<(u32, u32)>,
    text: String,
    focus: bool,
    error: String,
}
struct Recognition {
    #[cfg(windows)]
    language: ocr::Tag,
    #[cfg(windows)]
    translator: translation::PanelState,
    text: String,
    pending: Option<Receiver<Result<String, String>>>,
    error: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        install(&ctx);
        #[cfg(target_os = "macos")]
        let hwnd = match cc.window_handle().unwrap().as_raw() {
            RawWindowHandle::AppKit(handle) => handle.ns_view.as_ptr() as isize,
            _ => unreachable!(),
        };
        #[cfg(windows)]
        let hwnd = {
            let RawWindowHandle::Win32(handle) = cc.window_handle().unwrap().as_raw() else {
                unreachable!()
            };
            handle.hwnd.get()
        };
        let arg = std::env::args_os().nth(1);
        let quiet = arg.as_deref() == Some(std::ffi::OsStr::new("--tray"));
        editor::install(hwnd, quiet);
        let prefs = Prefs::load();
        let recent = recent::Recent::default();
        #[cfg(windows)]
        let (events, join) = capture::start(hwnd, ctx, prefs, recent.clone());
        #[cfg(target_os = "macos")]
        let events = capture::start(ctx, prefs, recent.clone());
        let mut app = Self::with_events(hwnd, prefs, recent, events);
        #[cfg(windows)]
        {
            app.join = Some(join);
        }
        if let Some(path) = arg.filter(|p| !p.to_string_lossy().starts_with("-psn_")) {
            if path == "--tray" {
                app.start_hidden = true;
            } else {
                app.open(Path::new(&path));
            }
        }
        app
    }
    fn with_events(
        hwnd: isize,
        prefs: Prefs,
        recent: recent::Recent,
        events: Receiver<capture::Event>,
    ) -> Self {
        Self {
            recent,
            dashboard: dashboard::Dashboard::default(),
            hwnd,
            worker: 0,
            events,
            join: None,
            prefs,
            active: [false; 2],
            tray: false,
            start_hidden: false,
            exit: false,
            settings_open: false,
            pending_keys: prefs.shortcuts,
            startup: false,
            feedback: String::new(),
            viewer: viewer::Viewer::default(),
            editing_id: None,
            direct_copy_id: None,
            #[cfg(test)]
            copied_images: Vec::new(),
            doc: None,
            texture: None,
            tool: Tool::Arrow,
            swatch: 0,
            width: 4,
            font: 32,
            stroke: vec![],
            moving_layer: None,
            selected_layer: None,
            ignore_layer_release: false,
            zoom: 1.,
            pan: Vec2::ZERO,
            draft: None,
            ocr: None,
            status: String::new(),
        }
    }
    fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
    }
    fn invalidate(&mut self) {
        self.direct_copy_id = None;
        self.selected_layer = None;
        self.moving_layer = None;
        self.stroke.clear();
        self.texture = None;
        self.ocr = None;
        self.status.clear();
    }
    fn load(&mut self, mut img: RgbaImage) {
        if img.width() == 0 || img.height() == 0 || img.len() > 320_000_000 {
            self.status = "Image too large or empty.".into();
            return;
        }
        // Composite transparent input on white so OCR and export see the same pixels.
        for p in img.pixels_mut() {
            if p[3] != 255 {
                let a = p[3] as u32;
                for c in &mut p.0[..3] {
                    *c = ((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8
                }
                p[3] = 255;
            }
        }
        self.dashboard.close();
        self.editing_id = None;
        self.doc = Some(Document::new(img));
        self.draft = None;
        self.invalidate();
        self.fit();
    }
    fn open(&mut self, path: &Path) {
        let read = || -> image::ImageResult<RgbaImage> {
            let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(320_000_000);
            limits.max_image_width = Some(32000);
            limits.max_image_height = Some(32000);
            reader.limits(limits);
            let decoding = reader.decode()?;
            if decoding.width() as u64 * decoding.height() as u64 > 80_000_000 {
                return Err(std::io::Error::other("Image too large").into());
            }
            Ok(decoding.into_rgba8())
        };
        match read() {
            Ok(img) => self.load(img),
            Err(e) => self.status = format!("Open failed. {e}"),
        }
    }
    fn choose(&mut self, save: bool) {
        match native::choose(self.hwnd, save) {
            Ok(Some(p)) if save => {
                if let Some(doc) = &self.doc {
                    self.status = match doc.image.save_with_format(&p, image::ImageFormat::Png) {
                        Ok(()) => "PNG saved".into(),
                        Err(e) => format!("Save failed. {e}"),
                    }
                }
            }
            Ok(Some(p)) => self.open(&p),
            Ok(None) => {}
            Err(e) => self.status = e,
        }
    }
    fn paste(&mut self) {
        match arboard::Clipboard::new().and_then(|mut cb| cb.get_image()) {
            Ok(img) => {
                if let Some(img) =
                    RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())
                {
                    self.load(img)
                }
            }
            Err(_) => self.status = "Copy an image first, then paste it here.".into(),
        }
    }
    fn copy_pixels(&mut self, image: std::sync::Arc<RgbaImage>, success: &str) {
        #[cfg(not(test))]
        {
            self.status = match output::copy(output::Content::Image(&image)) {
                Ok(()) => success.into(),
                Err(e) => e,
            };
        }
        #[cfg(test)]
        {
            self.copied_images.push(image);
            self.status = success.into();
        }
    }
    fn copy(&mut self) {
        if let Some(doc) = &self.doc {
            self.copy_pixels(doc.image.clone(), "Image copied");
        }
    }
    fn image_shortcut(&mut self, ctx: &Context) {
        // Consume Copy before egui can forward it to a selected label or OCR
        // field and overwrite our image at the end of the same frame.
        let copy = ctx.input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|event| {
                !matches!(event, Event::Copy)
                    && !matches!(event, Event::Key { key: Key::C, pressed: true, modifiers, .. }
                    if modifiers.command && !modifiers.alt && !modifiers.shift)
            });
            before != i.events.len()
        });
        // Direct capture leaves the previous document open. Repeated Copy
        // targets the new capture until the user interacts with the editor.
        if self.dashboard.shown
            || ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::PointerButton { pressed: true, .. }
                            | Event::Key { pressed: true, .. }
                            | Event::Text(_)
                            | Event::Paste(_)
                            | Event::MouseWheel { .. }
                    )
                })
            })
        {
            self.direct_copy_id = None;
        }
        if !copy {
            return;
        }
        #[cfg(windows)]
        if !self.dashboard.shown
            && self.direct_copy_id.is_none()
            && let Some(ocr) = &self.ocr
            && ocr.pending.is_none()
            && ocr.error.is_empty()
            && ctx.memory(|m| m.has_focus(ocr.translator.field_id()))
            && let Some(state) = TextEdit::load_state(ctx, ocr.translator.field_id())
            && let Some(range) = state.cursor.char_range()
            && !range.is_empty()
        {
            let selected = range.slice_str(ocr.translator.visible().unwrap_or(&ocr.text));
            if !selected.is_empty() {
                self.status = output::copy_text(ctx, selected);
                return;
            }
        }
        if self.dashboard.shown || self.direct_copy_id.is_some() {
            let id = if self.dashboard.shown {
                self.dashboard.selected
            } else {
                self.direct_copy_id
            };
            let shots = self.recent.snapshot();
            if let Some(shot) = shots
                .iter()
                .find(|shot| Some(shot.id) == id)
                .or_else(|| self.dashboard.shown.then(|| shots.first()).flatten())
            {
                self.copy_pixels(shot.image.clone(), "Original image copied");
            }
        } else {
            self.copy();
        }
    }
    fn recognize(&mut self, ctx: &Context) {
        self.recognize_as(
            ctx,
            #[cfg(windows)]
            self.prefs.language,
        );
    }
    fn recognize_as(&mut self, ctx: &Context, #[cfg(windows)] language: ocr::Tag) {
        let Some(doc) = &self.doc else { return };
        if self.ocr.as_ref().is_some_and(|r| r.pending.is_some()) {
            return;
        }
        let img = doc.image.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.ocr = Some(Recognition {
            #[cfg(windows)]
            language,
            #[cfg(windows)]
            translator: Default::default(),
            text: String::new(),
            pending: Some(rx),
            error: String::new(),
        });
        thread::spawn(move || {
            #[cfg(windows)]
            let result = ocr::recognize_in((*img).clone(), language);
            #[cfg(not(windows))]
            let result = ocr::recognize((*img).clone());
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn capture(&mut self, action: Action) {
        if !capture::request(self.worker, action) {
            self.status = "Capture unavailable. Try reopening SnapInk.".into();
        }
    }
    fn history(&mut self, redo: bool) {
        if let Some(doc) = &mut self.doc {
            let size = doc.image.dimensions();
            if redo {
                doc.redo()
            } else {
                doc.undo()
            }
            if size != doc.image.dimensions() {
                self.fit()
            }
            self.invalidate();
        }
    }
    fn type_text(&mut self, point: Option<(u32, u32)>) {
        self.draft = Some(Draft {
            editing: None,
            font: self.font,
            clipped: false,
            field_id: None,
            point,
            text: String::new(),
            focus: true,
            error: String::new(),
        });
    }
    fn edit_selected_text(&mut self) {
        let Some(index) = self.selected_layer else { return };
        let Some((text, font)) = self.doc.as_ref().and_then(|d| d.label_text(index)) else { return };
        self.draft = Some(Draft {
            editing: Some(index),
            font,
            clipped: text.is_none(),
            field_id: None,
            point: None,
            text: text.unwrap_or_default().to_owned(),
            focus: true,
            error: String::new(),
        });
    }
    fn select_tool(&mut self, tool: Tool) {
        self.moving_layer = None;
        if tool != Tool::Move {
            self.selected_layer = None;
        }
        self.tool = tool;
        self.stroke.clear();
        if tool == Tool::Highlight {
            self.swatch = 1
        } else if tool != Tool::Move && self.swatch == 1 {
            self.swatch = 0
        }
    }
    fn process_events(&mut self, ctx: &Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                capture::Event::Ready(tid, active, tray) => {
                    self.worker = tid;
                    self.active = active;
                    self.tray = tray;
                    if !tray {
                        self.status =
                            "Tray unavailable. Closing the window will exit SnapInk.".into();
                    }
                }
                #[cfg(windows)]
                capture::Event::Tray(ok) => {
                    self.tray = ok;
                    if ok && self.status.starts_with("Tray unavailable") {
                        self.status.clear();
                    }
                    if !ok {
                        self.status =
                            "Tray unavailable. Closing the window will exit SnapInk.".into();
                    }
                }
                capture::Event::Config(prefs, active) => {
                    if self.settings_open {
                        self.feedback = "Settings saved.".into();
                        for i in 0..2 {
                            if self.prefs.shortcuts[i] != prefs.shortcuts[i] {
                                self.pending_keys[i] = prefs.shortcuts[i];
                            }
                        }
                    }
                    self.prefs = prefs;
                    self.active = active;
                    self.status.clear();
                }
                capture::Event::Startup(on) => self.startup = on,
                capture::Event::Copied(msg) => self.status = msg.into(),
                #[cfg(target_os = "macos")]
                capture::Event::Show => {
                    if self.recent.len() > 0 {
                        self.dashboard.shown = true;
                    }
                    ctx.request_repaint();
                }
                capture::Event::Quit => {
                    self.exit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                capture::Event::Recent { id, background } => {
                    if self.dashboard.shown {
                        Popup::close_all(ctx);
                    }
                    let shots = self.recent.snapshot();
                    self.viewer.retain(|id| shots.iter().any(|s| s.id == id));
                    self.dashboard.arrived(id, background || self.doc.is_none());
                    self.direct_copy_id = (!self.dashboard.shown
                        && self.prefs.output[0] == Output::Clipboard
                        && shots.iter().any(|s| s.id == id && !s.ocr))
                    .then_some(id);
                    self.status.clear();
                }
                capture::Event::Image(img, read) => {
                    #[cfg(windows)]
                    let suppress = editor::parked_or_minimized(self.hwnd as _)
                        || self.exit
                        || ctx.input(|i| i.viewport().close_requested());
                    #[cfg(target_os = "macos")]
                    let suppress = editor::parked(self.hwnd as _);
                    if suppress {
                        self.dashboard.shown = true;
                        continue;
                    }
                    self.edit_capture(img, read, ctx);
                    #[cfg(windows)]
                    if !editor::foreground_ui(self.hwnd as _) {
                        continue;
                    }
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                capture::Event::Error(err) => {
                    if self.settings_open {
                        self.feedback = err.clone();
                    }
                    self.status = err;
                }
            }
        }
        if self.start_hidden && self.tray && ctx.cumulative_frame_nr() > 0 {
            self.start_hidden = false;
            if editor::parked(self.hwnd as _) {
                editor::park(self.hwnd);
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.exit
            && self.tray
            && capture::hide(self.worker, self.hwnd)
        {
            Popup::close_all(ctx);
            self.moving_layer = None;
            self.settings_open = false;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
    }
    fn input(&mut self, ctx: &Context) {
        let plain = |key| ctx.input(|i| {
            i.focused && i.modifiers.is_none() && i.events.iter().any(|event| {
                matches!(event, Event::Key { key: k, pressed: true, modifiers, repeat: false, .. }
                    if *k == key && modifiers.is_none())
            })
        });
        if !self.dashboard.shown && matches!(self.tool, Tool::Text | Tool::Move) && self.draft.is_none()
            && !self.settings_open && !Popup::is_any_open(ctx)
            && !ctx.egui_wants_keyboard_input() && plain(Key::Delete)
            && let Some(index) = self.selected_layer
            && let Some(doc) = self.doc.as_mut()
            && doc.delete_layer(index)
        {
            self.ignore_layer_release = self.moving_layer.is_some();
            self.invalidate();
            ctx.request_repaint();
            return;
        }
        if self.moving_layer.is_some() {
            if self.dashboard.shown || ctx.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
                self.moving_layer = None;
            }
            return;
        }
        if self.settings_open
            || self.draft.is_some()
            || self.dashboard.confirming()
            || Popup::is_any_open(ctx)
        {
            return;
        }
        if let Some(file) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()))
        {
            self.open(&file)
        }
        if self.dashboard.shown || self.doc.is_some() {
            self.image_shortcut(ctx);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let key = |k| ctx.input(|i| i.modifiers.command && i.key_pressed(k));
        if key(Key::N) {
            self.capture(if ctx.input(|i| i.modifiers.shift) {
                Action::Read
            } else {
                Action::Capture
            })
        }
        if key(Key::O) {
            self.choose(false)
        }
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::PasteImage(_) | Event::Paste(_)))
        }) || key(Key::V)
        {
            self.paste();
            return;
        }
        if self.dashboard.shown || self.doc.is_none() {
            return;
        }
        if plain(Key::V) && self.tool != Tool::Move {
            self.select_tool(Tool::Move);
        }
        if plain(Key::T) && self.tool != Tool::Text {
            self.select_tool(Tool::Text);
        }
        if plain(Key::Enter) && matches!(self.tool, Tool::Text | Tool::Move) && self.selected_layer.is_some() {
            self.edit_selected_text();
            return;
        }
        if key(Key::S) {
            self.choose(true)
        }
        if key(Key::Z) {
            self.history(ctx.input(|i| i.modifiers.shift))
        }
        if key(Key::Y) {
            self.history(true)
        }
        if key(Key::R) {
            self.recognize(ctx)
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.ocr = None;
            self.selected_layer = None;
            self.stroke.clear()
        }
    }
    fn top(&mut self, ui: &mut Ui) {
        Panel::top("actions")
            .exact_size(56.)
            .frame(
                Frame::NONE
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(29., 29.), Sense::hover());
                    ui.painter().rect_filled(r, 8, Color32::from_gray(17));
                    mark(ui.painter(), r.center(), 0.98, Color32::WHITE);
                    if ui.available_width() > 950. || self.doc.is_none() {
                        ui.label(RichText::new("SnapInk").size(18.).strong());
                        ui.add_space(8.);
                    }
                    if primary(ui, "+  Capture", vec2(99., 33.))
                        .on_hover_text(format!(
                            "{}   {}",
                            self.prefs.output[0].label(0),
                            platform_hint!("Ctrl+N")
                        ))
                        .clicked()
                    {
                        self.capture(Action::Capture)
                    }
                    if quiet(ui, "Capture + OCR")
                        .on_hover_text(format!(
                            "{}   {}",
                            self.prefs.output[1].label(1),
                            platform_hint!("Ctrl+Shift+N")
                        ))
                        .clicked()
                    {
                        self.capture(Action::Read)
                    }
                    if quiet(ui, "Open")
                        .on_hover_text(platform_hint!("Open image   Ctrl+O"))
                        .clicked()
                    {
                        self.choose(false)
                    }
                    if quiet(ui, "Paste")
                        .on_hover_text(platform_hint!("Paste image   Ctrl+V"))
                        .clicked()
                    {
                        self.paste()
                    }
                    if quiet(
                        ui,
                        if ui.available_width() > 415. || self.doc.is_none() {
                            "Text to image"
                        } else {
                            "Text image"
                        },
                    )
                    .clicked()
                    {
                        self.type_text(None)
                    }
                    if self.doc.is_some() && self.dashboard.shown {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary(ui, "Back to editor", vec2(130., 33.))
                                .on_hover_text("Resume the current edit   Esc")
                                .clicked()
                            {
                                self.dashboard.close();
                            }
                        });
                    }
                });
            });
    }
    fn tools(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 960.;
        Panel::top("tools")
            .exact_size(if wide { 64. } else { 50. })
            .frame(
                Frame::NONE
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    for tool in Tool::ALL {
                        if tool_button(ui, tool, self.tool == tool, wide) {
                            self.select_tool(tool);
                        }
                    }
                    ui.add_space(12.);
                    if self.tool == Tool::Move {
                        ui.strong("Move (V)");
                    } else if !matches!(self.tool, Tool::Crop | Tool::Blackout) {
                        for (i, color) in SWATCHES.into_iter().enumerate() {
                            let (r, res) = ui.allocate_exact_size(vec2(23., 28.), Sense::click());
                            ui.painter().circle(
                                r.center(),
                                8.,
                                color,
                                Stroke::new(1., Color32::from_black_alpha(32)),
                            );
                            if i == self.swatch {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    10.5,
                                    Stroke::new(1.5, ui.visuals().text_color()),
                                );
                            }
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.swatch = i;
                            }
                        }
                        ui.add_space(9.);
                        if self.tool == Tool::Text {
                            ui.add(DragValue::new(&mut self.font).range(10..=144).suffix(" px"));
                        } else if self.tool != Tool::Highlight {
                            ui.add(DragValue::new(&mut self.width).range(1..=30).suffix(" px"))
                                .on_hover_text("Drag to change stroke width");
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (undo, redo) = self
                            .doc
                            .as_ref()
                            .map(|d| (d.can_undo(), d.can_redo()))
                            .unwrap_or_default();
                        if history_button(ui, true, redo) {
                            self.history(true)
                        }
                        if history_button(ui, false, undo) {
                            self.history(false)
                        }
                    });
                });
            });
    }
    fn bottom(&mut self, ui: &mut Ui) {
        Panel::bottom("bottom")
            .exact_size(40.)
            .frame(
                Frame::NONE
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(Margin::symmetric(16, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if !self.dashboard.shown
                        && let Some(doc) = &self.doc
                    {
                        ui.weak(format!("{} x {} px", doc.image.width(), doc.image.height()));
                        ui.add_space(9.);
                    }
                    if !self.dashboard.shown && self.moving_layer.is_none()
                        && self.selected_layer.and_then(|i| self.doc.as_ref()?.label_text(i)).is_some()
                        && ui.button("Edit text").on_hover_text("Edit the selected label   Enter").clicked()
                    {
                        self.edit_selected_text();
                    }
                    let hints = format!(
                        "{}     /     {} for OCR",
                        self.prefs.shortcuts[0].label(),
                        self.prefs.shortcuts[1].label()
                    );
                    let info = if !self.status.is_empty() {
                        self.status.as_str()
                    } else if self.dashboard.shown {
                        "Right-click a capture or its preview for more options."
                    } else if self.moving_layer.is_some() {
                        "Release to place   /   Delete to remove   /   Esc to cancel"
                    } else if self.doc.is_some() && self.tool == Tool::Move {
                        "Drag anywhere inside the box   /   Esc to deselect"
                    } else if self.doc.is_some() && self.tool == Tool::Text {
                        if self.selected_layer.is_some() {
                            "Enter to edit   /   V to move   /   Delete to remove"
                        } else {
                            "V to move   /   Click to add text   /   Double-click to edit"
                        }
                    } else if self.worker != 0 && self.active.contains(&false) {
                        "Shortcut unavailable. Open Settings to choose another."
                    } else if self.doc.is_some() {
                        "V to move   /   Scroll to zoom   /   Right-drag to pan"
                    } else {
                        &hints
                    };
                    let editing = self.doc.is_some() && !self.dashboard.shown;
                    let width = (ui.available_width() - if editing { 435. } else { 175. }).max(100.);
                    ui.allocate_ui(vec2(width, 28.), |ui| {
                        ui.add(Label::new(RichText::new(info).size(13.).weak()).truncate())
                            .on_hover_text(info);
                    });
                    if self.doc.is_some() && !self.dashboard.shown {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary(ui, "Save PNG", vec2(94., 33.))
                                .on_hover_text(platform_hint!("Save as   Ctrl+S"))
                                .clicked()
                            {
                                self.choose(true)
                            }
                            if ui
                                .button("Copy")
                                .on_hover_text(platform_hint!("Copy image   Ctrl+C"))
                                .clicked()
                            {
                                self.copy()
                            }
                            if ui
                                .button("OCR")
                                .on_hover_text(platform_hint!("Extract text   Ctrl+R"))
                                .clicked()
                            {
                                self.recognize(ui.ctx())
                            }
                            ui.separator();
                            if quiet(ui, "Fit").clicked() {
                                self.fit()
                            }
                            if quiet(ui, "+").clicked() {
                                self.zoom = (self.zoom * 1.25).min(16.)
                            }
                            ui.weak(format!("{:.0}%", self.zoom * 100.));
                            if quiet(ui, "-").clicked() {
                                self.zoom = (self.zoom / 1.25).max(1.)
                            }
                        });
                    }
                });
            });
    }
}
impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);
        if self.start_hidden && self.tray {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.render(ui);
    }
}
impl App {
    fn render(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.input(&ctx);
        self.top(ui);
        self.capture_bar(ui);
        if self.doc.is_some() && !self.dashboard.shown {
            self.tools(ui)
        }
        self.bottom(ui);
        if !self.dashboard.shown {
            self.reader(ui);
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(surface(ui)))
            .show(ui, |ui| {
                if self.dashboard.shown {
                    self.dashboard_ui(ui)
                } else if self.doc.is_none() {
                    self.welcome(ui)
                } else {
                    self.canvas(ui)
                }
            });
        self.dialog(&ctx);
        if self.settings_open {
            self.preferences(&ctx);
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.worker != 0 {
            capture::stop(self.worker);
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }
}

#[cfg(all(test, windows))]
mod isolated_tests;
