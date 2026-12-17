use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Vec2,
};

/// Color palette for the Lumina UI (Obsidian Dark or Frost Light).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub canvas: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub highlight: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub track: Color32,
    pub gemini_blue: Color32,
    pub violet: Color32,
    pub teal: Color32,
    pub amber: Color32,
    pub emerald: Color32,
    pub rose: Color32,
    pub orange: Color32,
    pub cyan: Color32,
}

impl Palette {
    pub fn for_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// Refined Obsidian Glass dark theme.
    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: parse_hex_color("#090D16"),
            card: parse_hex_color("#111827"),
            card_hover: parse_hex_color("#172033"),
            elevated: parse_hex_color("#1E293B"),
            border: parse_hex_color("#23304A"),
            border_subtle: parse_hex_color("#1A2438"),
            highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            text_primary: parse_hex_color("#F8FAFC"),
            text_secondary: parse_hex_color("#CBD5E1"),
            text_muted: parse_hex_color("#8B9BB4"),
            track: parse_hex_color("#1A2438"),
            gemini_blue: parse_hex_color("#4E8DF5"),
            violet: parse_hex_color("#8B5CF6"),
            teal: parse_hex_color("#14B8A6"),
            amber: parse_hex_color("#F59E0B"),
            emerald: parse_hex_color("#10B981"),
            rose: parse_hex_color("#F43F5E"),
            orange: parse_hex_color("#F97316"),
            cyan: parse_hex_color("#06B6D4"),
        }
    }

    /// Balanced Frost Light theme.
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: parse_hex_color("#F3F6FB"),
            card: parse_hex_color("#FFFFFF"),
            card_hover: parse_hex_color("#F8FAFC"),
            elevated: parse_hex_color("#E9EFF7"),
            border: parse_hex_color("#D2DCE8"),
            border_subtle: parse_hex_color("#E2E8F0"),
            highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            text_primary: parse_hex_color("#0F172A"),
            text_secondary: parse_hex_color("#334155"),
            text_muted: parse_hex_color("#64748B"),
            track: parse_hex_color("#E2E8F0"),
            gemini_blue: parse_hex_color("#2563EB"),
            violet: parse_hex_color("#7C3AED"),
            teal: parse_hex_color("#0D9488"),
            amber: parse_hex_color("#D97706"),
            emerald: parse_hex_color("#059669"),
            rose: parse_hex_color("#E11D48"),
            orange: parse_hex_color("#EA580C"),
            cyan: parse_hex_color("#0891B2"),
        }
    }
}

/// Vector icon variants painted with `egui::Painter` (immune to system font glyph gaps).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Refresh,
    Pin,
    Expand,
    Collapse,
    Sun,
    Moon,
    Settings,
    Minimize,
    Close,
    Edit,
    ExternalLink,
    Copy,
    StarFilled,
    StarOutline,
    Trash,
    SignIn,
    SignOut,
    Search,
    Command,
    Terminal,
    Bolt,
    Stop,
    Check,
    Sparkles,
    Cpu,
}

/// Parses a `#RRGGBB` hex string into `Color32`, falling back to Gemini Blue.
pub fn parse_hex_color(hex: &str) -> Color32 {
    let cleaned = hex.trim().trim_start_matches('#');
    if cleaned.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..2], 16),
            u8::from_str_radix(&cleaned[2..4], 16),
            u8::from_str_radix(&cleaned[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    Color32::from_rgb(0x4E, 0x8D, 0xF5)
}

/// Configures `egui::Visuals` and spacing for the active theme.
pub fn apply_theme(ctx: &egui::Context, dark_mode: bool) {
    let p = Palette::for_mode(dark_mode);
    let mut visuals = if dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.window_fill = p.canvas;
    visuals.panel_fill = p.canvas;
    visuals.extreme_bg_color = p.elevated;
    visuals.faint_bg_color = p.card;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.selection.bg_fill = p.gemini_blue.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.gemini_blue);

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.bg_fill = p.elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.gemini_blue);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.gemini_blue.gamma_multiply(0.22);
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.gemini_blue);
    visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, p.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(if dark_mode { 140 } else { 35 }),
    };

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.scroll.bar_width = 4.5;
    style.spacing.scroll.floating = true;
    ctx.set_style(style);
}

/// Paints a crisp 4-point Gemini/Lumina star mark with layered radial halo.
pub fn draw_brand_star(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    primary: Color32,
    secondary: Color32,
) {
    let inner = radius * 0.34;
    let pts = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + inner, center.y - inner),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x + inner, center.y + inner),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - inner, center.y + inner),
        Pos2::new(center.x - radius, center.y),
        Pos2::new(center.x - inner, center.y - inner),
    ];
    painter.circle_filled(center, radius * 1.35, secondary.gamma_multiply(0.10));
    painter.circle_filled(center, radius * 0.95, primary.gamma_multiply(0.22));
    painter.add(Shape::convex_polygon(
        pts,
        primary,
        Stroke::new(0.9_f32, secondary),
    ));
    painter.circle_filled(center, radius * 0.22, Color32::from_rgba_unmultiplied(255, 255, 255, 190));
}

/// Paints a glowing dot (for status pills and Quick Launch chips).
pub fn draw_color_dot(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_filled(center, radius * 1.8, color.gamma_multiply(0.16));
    painter.circle_filled(center, radius * 1.25, color.gamma_multiply(0.32));
    painter.circle_filled(center, radius, color);
}

/// Paints a subtle 3-line diagonal resize grip in the bottom-right corner.
pub fn draw_resize_grip(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.2_f32, color.gamma_multiply(0.7));
    for offset in [4.0_f32, 8.0_f32, 12.0_f32] {
        let p1 = Pos2::new(rect.max.x - offset, rect.max.y - 1.5);
        let p2 = Pos2::new(rect.max.x - 1.5, rect.max.y - offset);
        painter.line_segment([p1, p2], stroke);
    }
}

/// Renders a crisp 26x24 vector icon button with hover/active feedback.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    color: Color32,
    active: bool,
    p: &Palette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            color.gamma_multiply(0.20)
        } else if hovered {
            p.card_hover
        } else {
            p.elevated.gamma_multiply(if p.dark { 0.72 } else { 0.85 })
        };
        let border = if active {
            color.gamma_multiply(0.75)
        } else if hovered {
            color.gamma_multiply(0.65)
        } else {
            p.border
        };
        let icon_color = if active || hovered {
            color
        } else {
            color.gamma_multiply(0.9)
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let icon_rect = rect.shrink(6.0);
        paint_icon(painter, icon_rect, icon, icon_color);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

/// Paints a crisp vector icon centered inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.5).max(3.5);
    let stroke = Stroke::new(1.4_f32, color);
    let thin = Stroke::new(1.15_f32, color);

    match icon {
        Icon::Close => {
            let d = r * 0.72;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
        }
        Icon::Minimize => {
            let d = r * 0.78;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y + 1.5), Pos2::new(c.x + d, c.y + 1.5)],
                Stroke::new(1.6_f32, color),
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, r * 0.46, Stroke::new(1.8_f32, color));
            let outer = r * 0.92;
            let inner = r * 0.56;
            for i in 0..6 {
                let a = (i as f32) * (TAU / 6.0);
                let p1 = Pos2::new(c.x + inner * a.cos(), c.y + inner * a.sin());
                let p2 = Pos2::new(c.x + outer * a.cos(), c.y + outer * a.sin());
                painter.line_segment([p1, p2], Stroke::new(2.0_f32, color));
            }
        }
        Icon::Sun => {
            painter.circle_stroke(c, r * 0.44, stroke);
            let inner = r * 0.68;
            let outer = r * 0.96;
            for i in 0..8 {
                let a = (i as f32) * (TAU / 8.0);
                painter.line_segment(
                    [
                        Pos2::new(c.x + inner * a.cos(), c.y + inner * a.sin()),
                        Pos2::new(c.x + outer * a.cos(), c.y + outer * a.sin()),
                    ],
                    thin,
                );
            }
        }
        Icon::Moon => {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = 0.6 + (i as f32 / 16.0) * (TAU * 0.72);
                    Pos2::new(c.x + r * 0.82 * a.cos(), c.y + r * 0.82 * a.sin())
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let inner_pts: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = 0.7 + (i as f32 / 10.0) * (TAU * 0.48);
                    Pos2::new(
                        c.x + r * 0.25 + r * 0.56 * a.cos(),
                        c.y - r * 0.12 + r * 0.56 * a.sin(),
                    )
                })
                .collect();
            painter.add(Shape::line(inner_pts, thin));
        }
        Icon::Refresh => {
            let rad = r * 0.78;
            let pts: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let a = -0.35 + (i as f32 / 18.0) * (TAU * 0.78);
                    Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin())
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let tip = Pos2::new(
                c.x + rad * (-0.35_f32).cos(),
                c.y + rad * (-0.35_f32).sin(),
            );
            painter.line_segment([tip, Pos2::new(tip.x - 3.6, tip.y - 0.5)], stroke);
            painter.line_segment([tip, Pos2::new(tip.x + 0.5, tip.y - 3.6)], stroke);
        }
        Icon::Pin => {
            let top = Pos2::new(c.x - r * 0.35, c.y - r * 0.7);
            let right = Pos2::new(c.x + r * 0.7, c.y + r * 0.35);
            let head1 = Pos2::new(c.x - r * 0.05, c.y - r * 0.82);
            let head2 = Pos2::new(c.x + r * 0.82, c.y + r * 0.05);
            painter.line_segment([head1, head2], stroke);
            painter.line_segment([top, Pos2::new(c.x + r * 0.15, c.y - r * 0.15)], stroke);
            painter.line_segment([right, Pos2::new(c.x + r * 0.15, c.y - r * 0.15)], stroke);
            painter.line_segment(
                [
                    Pos2::new(c.x + r * 0.15, c.y + r * 0.15),
                    Pos2::new(c.x - r * 0.72, c.y + r * 0.72),
                ],
                stroke,
            );
        }
        Icon::Expand => {
            let d = r * 0.78;
            painter.line_segment(
                [Pos2::new(c.x + 1.0, c.y - 1.0), Pos2::new(c.x + d, c.y - d)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y - d),
                    Pos2::new(c.x + d - 3.8, c.y - d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y - d),
                    Pos2::new(c.x + d, c.y - d + 3.8),
                ],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y + 1.0), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - d, c.y + d),
                    Pos2::new(c.x - d + 3.8, c.y + d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - d, c.y + d),
                    Pos2::new(c.x - d, c.y + d - 3.8),
                ],
                stroke,
            );
        }
        Icon::Collapse => {
            let d = r * 0.85;
            let mid = r * 0.22;
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y - d),
                    Pos2::new(c.x + mid, c.y - mid),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + mid, c.y - mid),
                    Pos2::new(c.x + mid + 3.5, c.y - mid),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + mid, c.y - mid),
                    Pos2::new(c.x + mid, c.y - mid - 3.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - d, c.y + d),
                    Pos2::new(c.x - mid, c.y + mid),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - mid, c.y + mid),
                    Pos2::new(c.x - mid - 3.5, c.y + mid),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - mid, c.y + mid),
                    Pos2::new(c.x - mid, c.y + mid + 3.5),
                ],
                stroke,
            );
        }
        Icon::ExternalLink => {
            let d = r * 0.72;
            painter.line_segment(
                [
                    Pos2::new(c.x - d * 0.3, c.y + d * 0.3),
                    Pos2::new(c.x + d, c.y - d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y - d),
                    Pos2::new(c.x + d * 0.15, c.y - d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y - d),
                    Pos2::new(c.x + d, c.y - d * 0.15),
                ],
                stroke,
            );
            let b = Rect::from_center_size(Pos2::new(c.x - 1.0, c.y + 1.0), Vec2::splat(r * 1.15));
            painter.line_segment(
                [Pos2::new(b.left(), b.top()), Pos2::new(b.left(), b.bottom())],
                thin,
            );
            painter.line_segment(
                [
                    Pos2::new(b.left(), b.bottom()),
                    Pos2::new(b.right(), b.bottom()),
                ],
                thin,
            );
        }
        Icon::Edit => {
            let d = r * 0.72;
            painter.line_segment(
                [
                    Pos2::new(c.x - d, c.y + d),
                    Pos2::new(c.x + d * 0.6, c.y - d * 0.6),
                ],
                Stroke::new(1.8_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d * 0.55, c.y - d * 0.95),
                    Pos2::new(c.x + d * 0.95, c.y - d * 0.55),
                ],
                stroke,
            );
        }
        Icon::Copy => {
            let s = r * 1.05;
            let front = Rect::from_center_size(Pos2::new(c.x - 1.5, c.y + 1.5), Vec2::splat(s));
            let back = Rect::from_center_size(Pos2::new(c.x + 1.5, c.y - 1.5), Vec2::splat(s));
            painter.rect_stroke(back, CornerRadius::same(2), thin, StrokeKind::Inside);
            painter.rect_stroke(front, CornerRadius::same(2), stroke, StrokeKind::Inside);
        }
        Icon::StarFilled | Icon::StarOutline => {
            let outer = r * 0.95;
            let inner = r * 0.42;
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let rad = if i % 2 == 0 { outer } else { inner };
                let a = -TAU / 4.0 + (i as f32) * (TAU / 10.0);
                pts.push(Pos2::new(c.x + rad * a.cos(), c.y + rad * a.sin()));
            }
            if icon == Icon::StarFilled {
                for i in 0..10 {
                    let p1 = pts[i];
                    let p2 = pts[(i + 1) % 10];
                    painter.add(Shape::convex_polygon(vec![c, p1, p2], color, Stroke::NONE));
                }
            } else {
                pts.push(pts[0]);
                painter.add(Shape::line(pts, thin));
            }
        }
        Icon::Trash => {
            let d = r * 0.72;
            painter.line_segment(
                [
                    Pos2::new(c.x - d, c.y - d * 0.55),
                    Pos2::new(c.x + d, c.y - d * 0.55),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - d * 0.35, c.y - d * 0.9),
                    Pos2::new(c.x + d * 0.35, c.y - d * 0.9),
                ],
                stroke,
            );
            let body = Rect::from_min_max(
                Pos2::new(c.x - d * 0.65, c.y - d * 0.45),
                Pos2::new(c.x + d * 0.65, c.y + d * 0.85),
            );
            painter.rect_stroke(body, CornerRadius::same(2), thin, StrokeKind::Inside);
        }
        Icon::SignIn => {
            let d = r * 0.78;
            painter.line_segment(
                [Pos2::new(c.x + 1.0, c.y - d), Pos2::new(c.x + d, c.y - d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + 1.0, c.y + d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - d, c.y), Pos2::new(c.x + d * 0.4, c.y)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d * 0.4, c.y),
                    Pos2::new(c.x + 0.2, c.y - 3.2),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d * 0.4, c.y),
                    Pos2::new(c.x + 0.2, c.y + 3.2),
                ],
                stroke,
            );
        }
        Icon::SignOut => {
            let d = r * 0.78;
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y - d), Pos2::new(c.x - d, c.y - d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - 1.0, c.y + d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x - d * 0.3, c.y), Pos2::new(c.x + d, c.y)],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y),
                    Pos2::new(c.x + d - 3.2, c.y - 3.2),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + d, c.y),
                    Pos2::new(c.x + d - 3.2, c.y + 3.2),
                ],
                stroke,
            );
        }
        Icon::Search => {
            let lens_c = Pos2::new(c.x - r * 0.16, c.y - r * 0.16);
            let lens_r = r * 0.56;
            painter.circle_stroke(lens_c, lens_r, stroke);
            let h_start = Pos2::new(lens_c.x + lens_r * 0.72, lens_c.y + lens_r * 0.72);
            let h_end = Pos2::new(c.x + r * 0.85, c.y + r * 0.85);
            painter.line_segment([h_start, h_end], Stroke::new(1.6_f32, color));
        }
        Icon::Command => {
            // Crisp geometric ⌘ looped-square icon
            let inner = r * 0.34;
            let loop_r = r * 0.32;
            let center_box = Rect::from_center_size(c, Vec2::splat(inner * 2.0));
            painter.rect_stroke(center_box, CornerRadius::ZERO, thin, StrokeKind::Middle);
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let lc = Pos2::new(c.x + sx * (inner + loop_r), c.y + sy * (inner + loop_r));
                painter.circle_stroke(lc, loop_r, thin);
            }
        }
        Icon::Terminal => {
            let frame = Rect::from_center_size(c, Vec2::new(r * 1.85, r * 1.48));
            painter.rect_stroke(frame, CornerRadius::same(2), thin, StrokeKind::Inside);
            // `>` chevron
            let cx = frame.left() + frame.width() * 0.25;
            let cy = c.y;
            let arm = r * 0.32;
            painter.line_segment(
                [Pos2::new(cx, cy - arm), Pos2::new(cx + arm, cy)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(cx + arm, cy), Pos2::new(cx, cy + arm)],
                stroke,
            );
            // `_` prompt bar
            let ux = frame.left() + frame.width() * 0.55;
            painter.line_segment(
                [
                    Pos2::new(ux, cy + arm),
                    Pos2::new(frame.right() - frame.width() * 0.18, cy + arm),
                ],
                stroke,
            );
        }
        Icon::Bolt => {
            let pts = vec![
                Pos2::new(c.x + r * 0.14, c.y - r * 0.92),
                Pos2::new(c.x - r * 0.58, c.y + r * 0.08),
                Pos2::new(c.x + r * 0.04, c.y + r * 0.08),
                Pos2::new(c.x - r * 0.16, c.y + r * 0.92),
                Pos2::new(c.x + r * 0.58, c.y - r * 0.08),
                Pos2::new(c.x - r * 0.04, c.y - r * 0.08),
                Pos2::new(c.x + r * 0.14, c.y - r * 0.92),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Stop => {
            let box_rect = Rect::from_center_size(c, Vec2::splat(r * 1.25));
            painter.rect_filled(box_rect, CornerRadius::same(2), color);
        }
        Icon::Check => {
            let p1 = Pos2::new(c.x - r * 0.72, c.y + r * 0.05);
            let p2 = Pos2::new(c.x - r * 0.18, c.y + r * 0.58);
            let p3 = Pos2::new(c.x + r * 0.78, c.y - r * 0.52);
            painter.line_segment([p1, p2], Stroke::new(1.7_f32, color));
            painter.line_segment([p2, p3], Stroke::new(1.7_f32, color));
        }
        Icon::Sparkles => {
            // Primary 4-point star slightly left-down
            let sc = Pos2::new(c.x - r * 0.14, c.y + r * 0.1);
            let sr = r * 0.76;
            let si = sr * 0.30;
            let pts = vec![
                Pos2::new(sc.x, sc.y - sr),
                Pos2::new(sc.x + si, sc.y - si),
                Pos2::new(sc.x + sr, sc.y),
                Pos2::new(sc.x + si, sc.y + si),
                Pos2::new(sc.x, sc.y + sr),
                Pos2::new(sc.x - si, sc.y + si),
                Pos2::new(sc.x - sr, sc.y),
                Pos2::new(sc.x - si, sc.y - si),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            // Small twinkle top-right
            let tc = Pos2::new(c.x + r * 0.56, c.y - r * 0.54);
            let tr = r * 0.32;
            painter.line_segment(
                [Pos2::new(tc.x, tc.y - tr), Pos2::new(tc.x, tc.y + tr)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(tc.x - tr, tc.y), Pos2::new(tc.x + tr, tc.y)],
                thin,
            );
        }
        Icon::Cpu => {
            let core = Rect::from_center_size(c, Vec2::splat(r * 1.12));
            painter.rect_stroke(core, CornerRadius::same(2), stroke, StrokeKind::Inside);
            let inner = core.shrink(r * 0.28);
            painter.rect_filled(inner, CornerRadius::same(1), color.gamma_multiply(0.55));
            let pin = r * 0.34;
            for offset in [-r * 0.26, r * 0.26] {
                // Top & bottom pins
                painter.line_segment(
                    [
                        Pos2::new(c.x + offset, core.top()),
                        Pos2::new(c.x + offset, core.top() - pin),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(c.x + offset, core.bottom()),
                        Pos2::new(c.x + offset, core.bottom() + pin),
                    ],
                    thin,
                );
                // Left & right pins
                painter.line_segment(
                    [
                        Pos2::new(core.left(), c.y + offset),
                        Pos2::new(core.left() - pin, c.y + offset),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(core.right(), c.y + offset),
                        Pos2::new(core.right() + pin, c.y + offset),
                    ],
                    thin,
                );
            }
        }
    }
}

/// Draws a sleek circular radial arc gauge with glowing arc and crisp center labels.
pub fn draw_radial_gauge(
    ui: &mut egui::Ui,
    size: f32,
    fraction: f32,
    accent: Color32,
    p: &Palette,
    center_text: &str,
    sub_text: &str,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();
    let center = rect.center();
    let stroke_width = (size * 0.10).clamp(5.0, 8.0);
    let radius = (size * 0.5) - stroke_width;

    // Subtle inner depth fill
    painter.circle_filled(
        center,
        radius - stroke_width * 0.45,
        p.elevated.gamma_multiply(if p.dark { 0.35 } else { 0.45 }),
    );
    painter.circle_stroke(center, radius, Stroke::new(stroke_width, p.track));

    let clamped = fraction.clamp(0.0, 1.0);
    if clamped >= 0.999 {
        if p.dark {
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(stroke_width + 5.5, accent.gamma_multiply(0.11)),
            );
        }
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(stroke_width + 2.5, accent.gamma_multiply(0.22)),
        );
        painter.circle_stroke(center, radius, Stroke::new(stroke_width, accent));
    } else if clamped > 0.005 {
        let start_angle = -TAU / 4.0;
        let sweep = TAU * clamped;
        let steps = ((sweep / TAU) * 64.0).ceil().max(10.0) as usize;
        let points: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let angle = start_angle + sweep * t;
                Pos2::new(
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                )
            })
            .collect();

        if p.dark {
            painter.add(Shape::line(
                points.clone(),
                Stroke::new(stroke_width + 5.5, accent.gamma_multiply(0.11)),
            ));
        }
        painter.add(Shape::line(
            points.clone(),
            Stroke::new(stroke_width + 2.5, accent.gamma_multiply(0.22)),
        ));
        painter.add(Shape::line(points, Stroke::new(stroke_width, accent)));

        let first = Pos2::new(
            center.x + radius * start_angle.cos(),
            center.y + radius * start_angle.sin(),
        );
        let last = Pos2::new(
            center.x + radius * (start_angle + sweep).cos(),
            center.y + radius * (start_angle + sweep).sin(),
        );
        painter.circle_filled(first, stroke_width * 0.5, accent);
        painter.circle_filled(last, stroke_width * 0.5, accent);
    }

    painter.text(
        center - Vec2::new(0.0, 6.0),
        Align2::CENTER_CENTER,
        center_text,
        FontId::proportional(size * 0.20),
        p.text_primary,
    );
    painter.text(
        center + Vec2::new(0.0, 11.0),
        Align2::CENTER_CENTER,
        sub_text,
        FontId::proportional(size * 0.135),
        p.text_muted,
    );
}

/// Draws a sleek rounded horizontal progress bar with soft glow and top sheen.
pub fn draw_progress_bar(
    ui: &mut egui::Ui,
    fraction: f32,
    accent: Color32,
    track_color: Color32,
    height: f32,
) {
    let width = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let radius = CornerRadius::same((height * 0.5).round() as u8);
    painter.rect_filled(rect, radius, track_color);

    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.005 {
        let fill_w = (rect.width() * clamped).max(height).min(rect.width());
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, height));
        painter.rect_filled(
            fill_rect.expand(1.0),
            radius,
            accent.gamma_multiply(0.18),
        );
        painter.rect_filled(fill_rect, radius, accent);
        if height >= 5.0 && fill_w > 8.0 {
            let sheen = Rect::from_min_size(
                Pos2::new(fill_rect.min.x + 2.0, fill_rect.min.y + 1.0),
                Vec2::new((fill_w - 4.0).max(2.0), (height * 0.28).max(1.0)),
            );
            painter.rect_filled(
                sheen,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, 65),
            );
        }
    }
}

/// Draws a sleek card frame container with optional hover highlight.
pub fn card_frame(p: &Palette, hovered: bool) -> egui::Frame {
    egui::Frame::NONE
        .fill(if hovered { p.card_hover } else { p.card })
        .stroke(Stroke::new(
            1.0_f32,
            if hovered {
                p.gemini_blue.gamma_multiply(0.6)
            } else {
                p.border
            },
        ))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
}

/// Draws an obsidian-glass card with a subtle top specular edge or colored top accent hairline.
pub fn card_frame_accent<R>(
    ui: &mut egui::Ui,
    p: &Palette,
    accent: Option<Color32>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let resp = card_frame(p, false).show(ui, add_contents);
    let rect = resp.response.rect;
    if ui.is_rect_visible(rect) {
        let inset = 12.0_f32;
        if rect.width() > inset * 2.0 + 4.0 {
            let line_color = match accent {
                Some(c) => c.gamma_multiply(if p.dark { 0.65 } else { 0.55 }),
                None => p.highlight,
            };
            ui.painter().line_segment(
                [
                    Pos2::new(rect.min.x + inset, rect.min.y + 1.0),
                    Pos2::new(rect.max.x - inset, rect.min.y + 1.0),
                ],
                Stroke::new(1.5_f32, line_color),
            );
        }
    }
    resp
}

/// Draws a small colored pill badge.
pub fn pill_badge(ui: &mut egui::Ui, text: &str, accent: Color32) {
    egui::Frame::NONE
        .fill(accent.gamma_multiply(0.15))
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.42)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(10.0)
                    .strong()
                    .color(accent),
            );
        });
}
