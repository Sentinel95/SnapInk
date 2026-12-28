use crate::edit::Tool;
use eframe::egui::*;

pub const BLUE: Color32 = Color32::from_rgb(46, 97, 225);
pub const SWATCHES: [Color32; 6] = [
    Color32::from_rgb(245, 64, 73),
    Color32::from_rgb(255, 204, 42),
    Color32::from_rgb(26, 185, 129),
    Color32::from_rgb(56, 127, 255),
    Color32::BLACK,
    Color32::WHITE,
];
pub fn surface(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(24, 25, 29)
    } else {
        Color32::from_rgb(245, 246, 249)
    }
}
pub fn edge(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_gray(62)
    } else {
        Color32::from_rgb(221, 224, 231)
    }
}
pub fn tint(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(46, 61, 94)
    } else {
        Color32::from_rgb(225, 235, 255)
    }
}
pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(142, 181, 255)
    } else {
        BLUE
    }
}
pub fn install(ctx: &Context) {
    ctx.set_theme(ThemePreference::System);
    {
        static FONTS: std::sync::OnceLock<FontDefinitions> = std::sync::OnceLock::new();
        ctx.set_fonts(
            FONTS
                .get_or_init(|| {
                    let mut fonts = FontDefinitions::default();
                    #[cfg(windows)]
                    let files = {
                        let folder =
                            std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
                                .join("Fonts");
                        ["segoeui.ttf", "meiryo.ttc", "msyh.ttc", "malgun.ttf",
                            "Nirmala.ttc", "LeelawUI.ttf"].map(|file| folder.join(file))
                    };
                    #[cfg(target_os = "macos")]
                    let files = crate::macos::font_paths();
                    for path in files {
                        let Some(file) = path.file_name().and_then(|n| n.to_str()) else { continue };
                        if let Ok(bytes) = std::fs::read(&path) {
                            fonts
                                .font_data
                                .insert(file.into(), FontData::from_owned(bytes).into());
                            fonts
                                .families
                                .get_mut(&FontFamily::Proportional)
                                .unwrap()
                                .push(file.into());
                        }
                    }
                    fonts
                })
                .clone(),
        );
    }
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = vec2(11., 7.);
        s.spacing.item_spacing = vec2(6., 6.);
        s.spacing.interact_size = vec2(28., 30.);
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        let v = &mut s.visuals;
        let dark = v.dark_mode;
        let fg = if dark {
            Color32::from_gray(238)
        } else {
            Color32::from_rgb(33, 37, 47)
        };
        let bg = if dark {
            Color32::from_rgb(33, 34, 39)
        } else {
            Color32::WHITE
        };
        v.panel_fill = bg;
        v.window_fill = bg;
        v.window_corner_radius = 12.into();
        v.weak_text_color = Some(if dark {
            Color32::from_gray(173)
        } else {
            Color32::from_rgb(99, 107, 124)
        });
        let w = &mut v.widgets;
        for state in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            state.fg_stroke.color = fg;
            state.corner_radius = 7.into();
            state.expansion = 0.;
            state.bg_stroke = Stroke::NONE;
        }
        w.inactive.weak_bg_fill = if dark {
            Color32::from_gray(51)
        } else {
            Color32::from_rgb(241, 243, 247)
        };
        w.hovered.weak_bg_fill = if dark {
            Color32::from_gray(66)
        } else {
            Color32::from_rgb(227, 231, 240)
        };
        w.active.weak_bg_fill = w.hovered.weak_bg_fill;
        w.noninteractive.bg_stroke = Stroke::new(
            1.,
            if dark {
                Color32::from_gray(59)
            } else {
                Color32::from_rgb(225, 227, 234)
            },
        );
    });
}

pub fn primary(ui: &mut Ui, label: &str, size: Vec2) -> Response {
    ui.add(
        Button::new(RichText::new(label).color(Color32::WHITE).size(14.))
            .fill(BLUE)
            .min_size(size)
            .corner_radius(8),
    )
}
pub fn quiet(ui: &mut Ui, label: &str) -> Response {
    ui.add(Button::new(label).frame_when_inactive(false))
}
pub fn mark(p: &Painter, c: Pos2, scale: f32, color: Color32) {
    let stroke = Stroke::new(2. * scale, color);
    for (u, v) in [(-1., 1.), (-1., -1.), (1., 1.), (1., -1.)] {
        let corner = c + vec2(u, v) * 8. * scale;
        p.line_segment([corner, corner - vec2(5. * u, 0.) * scale], stroke);
        p.line_segment([corner, corner - vec2(0., 5. * v) * scale], stroke);
    }
    p.line_segment(
        [c + vec2(-3.5, 3.5) * scale, c + vec2(3.5, -3.5) * scale],
        Stroke::new(2.7 * scale, color),
    );
}
pub fn hero(ui: &mut Ui, center: Pos2) {
    let p = ui.painter();
    let card = Rect::from_center_size(center, vec2(106., 74.));
    let blue = accent(ui);
    for i in -6i32..=6 {
        for j in -3i32..=3 {
            let point = center + vec2(i as f32, j as f32) * 17.;
            if !card.expand(4.).contains(point) {
                p.circle_filled(point, 1.45, edge(ui));
            }
        }
    }
    p.rect_filled(
        card.translate(vec2(0., 5.)),
        15,
        Color32::from_black_alpha(10),
    );
    p.rect(
        card,
        14,
        ui.visuals().panel_fill,
        Stroke::new(1., edge(ui)),
        StrokeKind::Inside,
    );
    mark(p, center, 2.25, blue);
    let pt = |x, y| center + vec2(x, y);
    p.add(Shape::convex_polygon(
        vec![pt(32., 18.), pt(59., 31.), pt(47., 35.), pt(42., 47.)],
        ui.visuals().text_color(),
        Stroke::new(2., ui.visuals().panel_fill),
    ));
}

pub fn tool_button(ui: &mut Ui, tool: Tool, chosen: bool, wide: bool) -> bool {
    let (r, res) = ui.allocate_exact_size(
        vec2(if wide { 72. } else { 40. }, if wide { 51. } else { 38. }),
        Sense::click(),
    );
    let p = ui.painter();
    if chosen || res.hovered() {
        p.rect_filled(r, 8, if chosen { tint(ui) } else { surface(ui) });
    }
    let fg = if chosen {
        accent(ui)
    } else {
        ui.visuals().text_color()
    };
    let c = r.center() - vec2(0., if wide { 8. } else { 0. });
    let pt = |x, y| c + vec2(x, y);
    let s = Stroke::new(1.8, fg);
    let line = |a, b| {
        p.line_segment([a, b], s);
    };
    match tool {
        Tool::Move => {
            for dir in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                let tip = c + dir * 9.;
                line(c, tip);
                line(tip, tip - dir * 3. + dir.rot90() * 3.);
                line(tip, tip - dir * 3. - dir.rot90() * 3.);
            }
        }
        Tool::Arrow => {
            line(pt(-7., 7.), pt(7., -7.));
            line(pt(0., -7.), pt(7., -7.));
            line(pt(7., 0.), pt(7., -7.));
        }
        Tool::Box => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(17., 14.)),
                2,
                s,
                StrokeKind::Middle,
            );
        }
        Tool::Pen => {
            p.add(Shape::closed_line(
                vec![
                    pt(-8., 8.),
                    pt(-6.7, 2.4),
                    pt(4., -8.),
                    pt(8., -4.),
                    pt(-2.5, 6.6),
                ],
                s,
            ));
            line(pt(1., -5.), pt(5., -1.));
        }
        Tool::Text => {
            line(pt(-7., -7.), pt(7., -7.));
            line(pt(0., -7.), pt(0., 7.));
            line(pt(-3., 7.), pt(3., 7.));
        }
        Tool::Crop => {
            line(pt(-5., -9.), pt(-5., 5.));
            line(pt(-5., 5.), pt(9., 5.));
            line(pt(-9., -5.), pt(5., -5.));
            line(pt(5., -5.), pt(5., 9.));
        }
        Tool::Blackout => {
            p.rect_filled(Rect::from_center_size(c, vec2(18., 11.)), 2, fg);
            line(pt(-7., 9.), pt(3., 9.));
        }
        Tool::Highlight => {
            p.add(Shape::closed_line(
                vec![pt(-6., 0.), pt(2., -8.), pt(8., -2.), pt(0., 6.)],
                s,
            ));
            line(pt(-6., 5.), pt(-4., 3.));
            line(pt(-9., 9.), pt(6., 9.));
        }
    }
    if wide {
        p.text(
            r.center_bottom() - vec2(0., 5.),
            Align2::CENTER_BOTTOM,
            tool.title(),
            FontId::proportional(12.),
            fg,
        );
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(if tool == Tool::Text {
            "Text (T) • Double-click to edit, V to move, Delete to remove"
        } else {
            tool.title()
        })
        .clicked()
}

pub fn history_button(ui: &mut Ui, redo: bool, enabled: bool) -> bool {
    let (label, hint) = if redo {
        (
            "Redo",
            if cfg!(windows) {
                "Redo   Ctrl+Y"
            } else {
                "Redo   Cmd+Shift+Z"
            },
        )
    } else {
        (
            "Undo",
            if cfg!(windows) {
                "Undo   Ctrl+Z"
            } else {
                "Undo   Cmd+Z"
            },
        )
    };
    let response = ui.add_enabled(
        enabled,
        Button::new("")
            .min_size(vec2(36., 34.))
            .frame_when_inactive(false),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let c = response.rect.center();
    let sign = if redo { -1. } else { 1. };
    let pt = |x: f32, y| c + vec2(x * sign, y);
    let color = if enabled {
        ui.visuals().text_color()
    } else {
        ui.visuals().text_color().gamma_multiply(0.32)
    };
    let stroke = Stroke::new(1.9, color);
    let painter = ui.painter();
    painter.add(epaint::CubicBezierShape::from_points_stroke(
        [pt(-8., -3.), pt(1., -3.), pt(8., -4.), pt(8., 7.)],
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
    painter.add(Shape::line(
        vec![pt(-2.5, -8.5), pt(-8., -3.), pt(-2.5, 2.5)],
        stroke,
    ));
    response
        .on_hover_text(hint)
        .on_disabled_hover_text(hint)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
