//! Shared surfaces, controls and vector symbols. No platform icon font needed.
use super::Tab;
use egui::{
    vec2, Align2, Button, Color32 as C, FontId, Frame, Margin, Painter, Pos2, Rect, Response,
    RichText, Rounding, Sense, Stroke, TextStyle, Ui,
};

pub const BRAND: C = C::from_rgb(94, 67, 213);
pub const RAIL: C = C::from_rgb(22, 27, 51);
pub const LILAC: C = C::from_rgb(191, 184, 255);
pub const MINT: C = C::from_rgb(103, 230, 194);

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: C,
    pub card: C,
    pub soft: C,
    pub line: C,
    pub ink: C,
    pub control: C,
    pub muted: C,
    pub accent: C,
    pub ok: C,
    pub warn: C,
    pub error: C,
}
impl Palette {
    fn new(dark: bool) -> Self {
        let rgb = C::from_rgb;
        if dark {
            Self {
                bg: rgb(14, 18, 34),
                card: rgb(30, 36, 60),
                soft: rgb(43, 48, 78),
                line: rgb(63, 72, 102),
                ink: rgb(240, 243, 255),
                control: rgb(128, 138, 174),
                muted: rgb(181, 190, 216),
                accent: LILAC,
                ok: MINT,
                warn: rgb(255, 204, 122),
                error: rgb(255, 156, 168),
            }
        } else {
            Self {
                bg: rgb(245, 246, 252),
                card: C::WHITE,
                soft: rgb(237, 236, 255),
                line: rgb(218, 223, 237),
                ink: rgb(26, 33, 59),
                control: rgb(116, 123, 154),
                muted: rgb(82, 94, 122),
                accent: rgb(81, 54, 192),
                ok: rgb(9, 112, 92),
                warn: rgb(144, 83, 8),
                error: rgb(179, 39, 67),
            }
        }
    }
}
pub fn colors(ui: &Ui) -> Palette {
    Palette::new(ui.visuals().dark_mode)
}
pub fn install(ctx: &egui::Context, dark: bool) {
    let c = Palette::new(dark);
    let mut style = (*ctx.style()).clone();
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = c.bg;
    v.window_fill = c.card;
    v.window_rounding = Rounding::same(14.);
    v.window_stroke = Stroke::new(1.0_f32, c.line);
    v.extreme_bg_color = c.bg;
    v.faint_bg_color = c.soft;
    v.selection.bg_fill = BRAND;
    v.selection.stroke = Stroke::new(1.5_f32, C::WHITE);
    v.hyperlink_color = c.accent;
    v.warn_fg_color = c.warn;
    v.error_fg_color = c.error;
    let w = &mut v.widgets;
    for item in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        item.rounding = Rounding::same(8.);
        item.fg_stroke = Stroke::new(1.5_f32, c.ink);
        item.bg_stroke = Stroke::new(1.0_f32, c.line);
        item.weak_bg_fill = c.soft;
        item.bg_fill = c.soft;
        item.expansion = 0.;
    }
    w.noninteractive.bg_fill = c.card;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, c.control);
    w.inactive.fg_stroke = Stroke::new(1.5_f32, c.accent);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, c.accent);
    w.active.fg_stroke = w.hovered.fg_stroke;
    w.hovered.bg_stroke = Stroke::new(1.5_f32, c.accent);
    w.active.bg_stroke = w.hovered.bg_stroke;
    w.open.bg_stroke = w.hovered.bg_stroke;
    style.visuals = v;
    style.spacing.item_spacing = vec2(10., 9.);
    style.spacing.button_padding = vec2(13., 7.);
    style.spacing.interact_size = vec2(36., 32.);
    style.spacing.window_margin = Margin::same(18.);
    for (key, size) in [
        (TextStyle::Body, 15.),
        (TextStyle::Small, 13.),
        (TextStyle::Button, 15.),
        (TextStyle::Heading, 26.),
    ] {
        style.text_styles.insert(key, FontId::proportional(size));
    }
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(13.));
    ctx.set_style(style);
}

pub fn surface(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let c = colors(ui);
    Frame::none()
        .fill(c.card)
        .rounding(14.)
        .stroke(Stroke::new(1.0_f32, c.line))
        .inner_margin(17.)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
}
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(18.).color(colors(ui).ink).strong());
}
pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(14.).color(colors(ui).muted));
}
pub fn action(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).color(C::WHITE).strong())
        .fill(BRAND)
        .rounding(9.)
}
pub fn badge(ui: &mut Ui, text: &str, color: C) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let (rect, _) = ui.allocate_exact_size(vec2(10., 12.), Sense::hover());
        ui.painter().circle_filled(rect.center(), 4., color);
        ui.label(RichText::new(text).color(color).size(14.).strong());
    });
}

pub fn mark(p: &Painter, center: Pos2, size: f32) {
    let rect = Rect::from_center_size(center, vec2(size, size));
    p.rect_filled(rect, size * 0.25, BRAND);
    for (x, y, col) in [(0.15, 0.23, LILAC), (0.39, 0.42, C::WHITE)] {
        let a = rect.min + vec2(x, y) * size;
        p.rect_filled(Rect::from_min_size(a, vec2(0.46, 0.31) * size), 2., col);
        let b = a + vec2(0.23, 0.34) * size;
        p.line_segment(
            [b - vec2(size * 0.1, 0.), b + vec2(size * 0.1, 0.)],
            Stroke::new(1.5_f32, col),
        );
    }
}

fn symbol(p: &Painter, o: Pos2, tab: Tab, col: C) {
    let s = Stroke::new(1.7_f32, col);
    let line = |x, y, u, v| {
        p.line_segment([o + vec2(x, y), o + vec2(u, v)], s);
    };
    let rect = |x, y, w, h| {
        p.rect_stroke(Rect::from_min_size(o + vec2(x, y), vec2(w, h)), 2., s);
    };
    match tab {
        Tab::Status => {
            for x in [1., 11.] {
                for y in [1., 11.] {
                    rect(x, y, 7., 7.);
                }
            }
        }
        Tab::Peers => {
            rect(0., 1., 13., 10.);
            rect(7., 7., 13., 10.);
            line(10., 20., 17., 20.);
        }
        Tab::Layout => {
            rect(0., 2., 20., 16.);
            line(8., 2., 8., 18.);
            line(8., 9., 20., 9.);
        }
        Tab::Audio => {
            for (x, h) in [(1., 3.), (5., 6.), (10., 9.), (15., 5.), (19., 2.)] {
                line(x, 10. - h, x, 10. + h);
            }
        }
        Tab::Settings => {
            for (x, y) in [(6., 3.), (14., 10.), (8., 17.)] {
                line(1., y, x - 2., y);
                line(x + 2., y, 19., y);
                p.circle_stroke(o + vec2(x, y), 2., s);
            }
        }
        Tab::Activity => {
            line(0., 11., 5., 11.);
            line(5., 11., 8., 2.);
            line(8., 2., 12., 18.);
            line(12., 18., 15., 11.);
            line(15., 11., 20., 11.);
        }
    }
}
pub fn nav_item(ui: &mut Ui, tab: Tab, label: &str, selected: bool) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, selected, label));
    let p = ui.painter();
    if selected || response.hovered() {
        p.rect_filled(
            r,
            9.,
            if selected {
                BRAND
            } else {
                C::from_rgb(46, 52, 83)
            },
        );
    }
    if response.has_focus() {
        p.rect_stroke(r, 9., Stroke::new(2.0_f32, LILAC));
    }
    let color = if selected {
        C::WHITE
    } else {
        C::from_rgb(208, 214, 235)
    };
    symbol(p, r.left_center() + vec2(13., -10.), tab, color);
    p.text(
        r.left_center() + vec2(46., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(16.),
        color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Small raster variant of the two-screen mark for native window and tray APIs.
pub fn icon() -> egui::IconData {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x.abs_diff(x.clamp(7, 24));
            let dy = y.abs_diff(y.clamp(7, 24));
            let color = if dx * dx + dy * dy > 49 {
                C::TRANSPARENT
            } else if ((13..27).contains(&x) && (14..24).contains(&y))
                || ((17..23).contains(&x) && y == 25)
            {
                C::WHITE
            } else if ((5..19).contains(&x) && (7..17).contains(&y))
                || ((9..15).contains(&x) && y == 18)
            {
                LILAC
            } else {
                BRAND
            };
            rgba.extend_from_slice(&color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}
