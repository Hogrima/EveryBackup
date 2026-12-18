use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(30, 42, 60);
pub const MUTED: Color32 = Color32::from_rgb(117, 131, 150);
pub const ACCENT: Color32 = Color32::from_rgb(0, 148, 126);
pub const NAVY: Color32 = Color32::from_rgb(20, 35, 55);
pub const BACKGROUND: Color32 = Color32::from_rgb(244, 247, 251);
pub const LINE: Color32 = Color32::from_rgb(228, 234, 242);
pub fn title(s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s.into())
        .size(size)
        .family(FontFamily::Name("display".into()))
}
pub fn configure(ctx: &Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = Visuals::light();
    style.visuals.panel_fill = BACKGROUND;
    style.visuals.window_fill = Color32::WHITE;
    style.visuals.override_text_color = Some(INK);
    style.visuals.extreme_bg_color = Color32::from_rgb(248, 250, 253);
    style.visuals.selection.bg_fill = Color32::from_rgb(208, 239, 232);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    for w in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(7);
        w.bg_stroke = Stroke::new(1.0_f32, LINE);
        w.fg_stroke = Stroke::new(1.3_f32, INK);
    }
    style.visuals.widgets.inactive.bg_fill = Color32::WHITE;
    style.visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
    style.visuals.widgets.inactive.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(204, 215, 228));
    style.visuals.widgets.hovered.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(137, 183, 173));
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(236, 246, 243);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(236, 246, 243);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(216, 239, 233);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(216, 239, 233);
    style.visuals.widgets.open = style.visuals.widgets.active;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    style.visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);
    style.wrap_mode = Some(TextWrapMode::Wrap);
    style.spacing.item_spacing = vec2(10., 10.);
    style.spacing.button_padding = vec2(13., 8.);
    style.spacing.interact_size = vec2(44., 36.);
    style.spacing.text_edit_width = 320.;
    style.spacing.combo_width = 220.;
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_width = 7.;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(15.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(25.));
    ctx.set_style(style);
}
pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let width = ui.available_width().max(0.);
    Frame::new()
        .fill(Color32::WHITE)
        .corner_radius(12)
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_width((width - 42.).max(0.));
            body(ui);
        });
}
pub fn heading(ui: &mut Ui, title: &str, description: &str) {
    ui.label(self::title(title, 18.));
    if !description.is_empty() {
        ui.label(RichText::new(description).size(13.).color(MUTED));
    }
    ui.add_space(6.);
}
pub fn primary(label: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(label.into()).color(Color32::WHITE).strong())
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(8)
        .min_size(vec2(0., 38.))
}
pub fn secondary(label: impl Into<String>) -> Button<'static> {
    Button::new(RichText::new(label.into()).color(INK).size(14.))
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(8)
        .min_size(vec2(0., 36.))
}
pub fn danger(label: impl Into<String>) -> Button<'static> {
    Button::new(
        RichText::new(label.into())
            .color(Color32::from_rgb(188, 59, 76))
            .size(14.),
    )
    .fill(Color32::from_rgb(255, 241, 243))
    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(247, 210, 217)))
    .corner_radius(8)
    .min_size(vec2(0., 36.))
}
pub fn choice(label: impl Into<String>, selected: bool) -> Button<'static> {
    Button::new(
        RichText::new(label.into())
            .color(if selected { ACCENT } else { INK })
            .size(14.),
    )
    .fill(if selected {
        Color32::from_rgb(225, 245, 238)
    } else {
        Color32::WHITE
    })
    .stroke(Stroke::new(1.0_f32, if selected { ACCENT } else { LINE }))
    .corner_radius(8)
    .min_size(vec2(100., 36.))
}
pub fn badge(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let fill = Color32::from_rgb(
        ((color.r() as u16 + 255 * 8) / 9) as u8,
        ((color.g() as u16 + 255 * 8) / 9) as u8,
        ((color.b() as u16 + 255 * 8) / 9) as u8,
    );
    Frame::new()
        .fill(fill)
        .corner_radius(5)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(12.).color(color).strong());
        })
        .response
}
pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(RichText::new(label).size(14.).strong());
    ui.add(
        TextEdit::singleline(value)
            .background_color(Color32::from_rgb(247, 250, 253))
            .desired_width(f32::INFINITY)
            .margin(vec2(11., 9.))
            .hint_text(hint),
    );
}
pub fn bytes(value: u64) -> String {
    if value >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", value as f64 / (1024. * 1024. * 1024.))
    } else if value >= 1024 * 1024 {
        format!("{:.1} MB", value as f64 / (1024. * 1024.))
    } else if value >= 1024 {
        format!("{:.1} KB", value as f64 / 1024.)
    } else {
        format!("{value} B")
    }
}
pub fn kind(value: &str) -> &str {
    match value {
        "full" => "Full 전체",
        "incremental" => "Incremental 증분",
        "differential" => "Differential 차등",
        "dummy" => "Dummy 이벤트",
        _ => value,
    }
}
pub fn status(value: &str) -> (&str, Color32) {
    match value {
        "succeeded" => ("완료", ACCENT),
        "failed" => ("실패", Color32::from_rgb(207, 69, 87)),
        "running" => ("진행 중", Color32::from_rgb(65, 115, 214)),
        "cancelled" => ("취소", MUTED),
        "interrupted" => ("중단", Color32::from_rgb(195, 133, 47)),
        "skipped" => ("변경 없음", MUTED),
        "missed" => ("놓침", Color32::from_rgb(195, 133, 47)),
        _ => (value, MUTED),
    }
}
/// Status with the warning count: a success that skipped locked files is not plain "완료".
pub fn run_status(r: &everybackup_native::model::Run) -> (String, Color32) {
    if r.status == "succeeded" && r.warnings > 0 {
        return (
            format!("완료 · 경고 {}", r.warnings),
            Color32::from_rgb(195, 133, 47),
        );
    }
    let (label, color) = status(&r.status);
    (label.to_string(), color)
}
#[derive(Clone, Copy)]
pub enum Icon {
    Grid,
    Folder,
    Restore,
    Archive,
    Search,
    Settings,
    Shield,
    Clock,
}
pub fn icon(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let r = rect.shrink(3.);
    let a = r.min;
    let s = r.size();
    let at = |x: f32, y: f32| a + vec2(s.x * x, s.y * y);
    let stroke = Stroke::new(1.7_f32, color);
    match icon {
        Icon::Grid => {
            for x in [0., 0.58] {
                for y in [0., 0.58] {
                    p.rect_stroke(
                        Rect::from_min_size(at(x, y), s * 0.40),
                        2.,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Folder => {
            p.line_segment([at(0., 0.2), at(0.4, 0.2)], stroke);
            p.line_segment([at(0.4, 0.2), at(0.52, 0.36)], stroke);
            p.rect_stroke(
                Rect::from_min_max(at(0., 0.35), at(1., 0.95)),
                3.,
                stroke,
                StrokeKind::Inside,
            );
        }
        Icon::Restore => {
            p.circle_stroke(r.center(), s.x * 0.43, stroke);
            p.line_segment([at(0.5, 0.2), at(0.5, 0.55)], stroke);
            p.line_segment([at(0.5, 0.55), at(0.73, 0.55)], stroke);
            p.line_segment([at(0.06, 0.15), at(0.06, 0.45)], stroke);
            p.line_segment([at(0.06, 0.45), at(0.33, 0.45)], stroke);
        }
        Icon::Archive => {
            p.rect_stroke(
                Rect::from_min_max(at(0., 0.12), at(1., 0.36)),
                2.,
                stroke,
                StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(at(0.07, 0.36), at(0.93, 0.95)),
                2.,
                stroke,
                StrokeKind::Inside,
            );
            p.line_segment([at(0.35, 0.55), at(0.65, 0.55)], stroke);
        }
        Icon::Search => {
            p.circle_stroke(at(0.43, 0.43), s.x * 0.34, stroke);
            p.line_segment([at(0.69, 0.69), at(1., 1.)], stroke);
        }
        Icon::Settings => {
            p.circle_stroke(r.center(), s.x * 0.28, stroke);
            p.circle_stroke(r.center(), s.x * 0.08, stroke);
            for angle in 0..8 {
                let d = Vec2::angled(angle as f32 * std::f32::consts::TAU / 8.);
                p.line_segment(
                    [r.center() + d * s.x * 0.34, r.center() + d * s.x * 0.46],
                    stroke,
                );
            }
        }
        Icon::Shield => {
            p.add(Shape::closed_line(
                vec![
                    at(0.5, 0.),
                    at(0.94, 0.2),
                    at(0.87, 0.68),
                    at(0.5, 1.),
                    at(0.13, 0.68),
                    at(0.06, 0.2),
                ],
                stroke,
            ));
            p.line_segment([at(0.28, 0.49), at(0.45, 0.65)], stroke);
            p.line_segment([at(0.45, 0.65), at(0.74, 0.34)], stroke);
        }
        Icon::Clock => {
            p.circle_stroke(r.center(), s.x * 0.45, stroke);
            p.line_segment([r.center(), at(0.5, 0.2)], stroke);
            p.line_segment([r.center(), at(0.72, 0.58)], stroke);
        }
    }
}
pub fn icon_box(ui: &mut Ui, icon_kind: Icon, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    ui.painter()
        .rect_filled(rect, 10, Color32::from_rgb(233, 246, 242));
    icon(ui.painter(), rect.shrink(size * 0.20), icon_kind, color);
}
pub fn navigation(ui: &mut Ui, label: &str, icon_kind: Icon, selected: bool) -> bool {
    let height = if ui.ctx().screen_rect().height() < 440. {
        34.
    } else {
        44.
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let color = if selected {
        Color32::WHITE
    } else {
        Color32::from_rgb(156, 177, 199)
    };
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            8,
            if selected {
                Color32::from_rgb(38, 64, 83)
            } else {
                Color32::from_rgb(29, 48, 68)
            },
        );
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min + vec2(0., (height - 20.) / 2.), vec2(3., 20.)),
            2,
            Color32::from_rgb(56, 209, 177),
        );
    }
    icon(
        ui.painter(),
        Rect::from_min_size(rect.min + vec2(15., (height - 24.) / 2.), vec2(24., 24.)),
        icon_kind,
        color,
    );
    if rect.width() >= 100. {
        ui.painter().text(
            rect.min + vec2(52., height / 2.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.),
            color,
        );
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
pub fn toggle(ui: &mut Ui, checked: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(40., 23.), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    ui.painter().rect_filled(
        rect,
        12,
        if *checked {
            ACCENT
        } else {
            Color32::from_rgb(204, 214, 226)
        },
    );
    ui.painter().circle_filled(
        pos2(
            if *checked {
                rect.right() - 11.5
            } else {
                rect.left() + 11.5
            },
            rect.center().y,
        ),
        8.5,
        Color32::WHITE,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn setting(ui: &mut Ui, title: &str, description: &str, value: &mut bool) {
    ui.horizontal(|ui| {
        let text_width = (ui.available_width() - 54.).max(0.);
        ui.allocate_ui_with_layout(vec2(text_width, 54.), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_width);
            ui.label(RichText::new(title).size(15.).strong());
            ui.label(RichText::new(description).size(12.).color(MUTED));
        });
        toggle(ui, value);
    });
}
