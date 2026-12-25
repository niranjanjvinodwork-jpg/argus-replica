use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals};

/// Color palette matching Argus's `resources/theme.json` Windows 11 Fluent tokens.
#[derive(Clone, Copy)]
pub struct FluentPalette {
    pub bg_canvas: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_selected: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub cpu_line: Color32,
    pub mem_line: Color32,
    pub disk_line: Color32,
    pub net_line: Color32,
    pub heat_rgb: (u8, u8, u8),
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
}

impl FluentPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg_canvas: Color32::from_rgb(0x20, 0x20, 0x20),
                bg_sidebar: Color32::from_rgb(0x1b, 0x1c, 0x20),
                bg_card: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                bg_card_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                bg_selected: Color32::from_rgba_unmultiplied(0x4c, 0xc2, 0xff, 34),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                text_primary: Color32::from_rgb(0xf1, 0xf2, 0xf6),
                text_secondary: Color32::from_rgb(0xa9, 0xad, 0xbb),
                accent: Color32::from_rgb(0x4c, 0xc2, 0xff),
                cpu_line: Color32::from_rgb(0x46, 0xcf, 0xf4),
                mem_line: Color32::from_rgb(0x9b, 0x8c, 0xff),
                disk_line: Color32::from_rgb(0xf4, 0xb4, 0x46),
                net_line: Color32::from_rgb(0x4f, 0xd1, 0x8b),
                heat_rgb: (244, 170, 60),
                danger: Color32::from_rgb(0xff, 0x6a, 0x5c),
                success: Color32::from_rgb(0x4f, 0xd1, 0x8b),
                warning: Color32::from_rgb(0xf4, 0xb4, 0x46),
            }
        } else {
            Self {
                bg_canvas: Color32::from_rgb(0xf3, 0xf3, 0xf3),
                bg_sidebar: Color32::from_rgb(0xea, 0xec, 0xf0),
                bg_card: Color32::from_rgba_unmultiplied(255, 255, 255, 210),
                bg_card_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 12),
                bg_selected: Color32::from_rgba_unmultiplied(0x00, 0x67, 0xc0, 28),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
                text_primary: Color32::from_rgb(0x1b, 0x1c, 0x22),
                text_secondary: Color32::from_rgb(0x5b, 0x5f, 0x6d),
                accent: Color32::from_rgb(0x00, 0x67, 0xc0),
                cpu_line: Color32::from_rgb(0x0a, 0x8b, 0xbd),
                mem_line: Color32::from_rgb(0x6a, 0x52, 0xec),
                disk_line: Color32::from_rgb(0xc2, 0x7a, 0x00),
                net_line: Color32::from_rgb(0x1f, 0x9d, 0x55),
                heat_rgb: (240, 160, 30),
                danger: Color32::from_rgb(0xc4, 0x2b, 0x1c),
                success: Color32::from_rgb(0x1f, 0x9d, 0x55),
                warning: Color32::from_rgb(0xc2, 0x7a, 0x00),
            }
        }
    }

    /// Argus-style amber heat-map tint for busy process table cells.
    pub fn heat_bg(&self, intensity: f32) -> Color32 {
        let t = intensity.clamp(0.0, 1.0);
        if t <= 0.01 {
            return Color32::TRANSPARENT;
        }
        let alpha = (t * 0.34 * 255.0).round() as u8;
        Color32::from_rgba_unmultiplied(self.heat_rgb.0, self.heat_rgb.1, self.heat_rgb.2, alpha)
    }
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) -> FluentPalette {
    let p = FluentPalette::for_mode(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.window_fill = p.bg_canvas;
    visuals.panel_fill = p.bg_canvas;
    visuals.extreme_bg_color = p.bg_sidebar;
    visuals.faint_bg_color = p.bg_card;
    visuals.selection.bg_fill = p.bg_selected;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.bg_fill = p.bg_card;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = p.bg_selected;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.window_corner_radius = CornerRadius::same(10);

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 5.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(10);
    ctx.set_style(style);
    p
}

pub fn card_frame(p: &FluentPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}
