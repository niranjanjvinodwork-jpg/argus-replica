use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals};

/// Windows 11 Fluent-inspired palette for dark and light modes.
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
    pub gpu_line: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
}

impl FluentPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg_canvas: Color32::from_rgb(24, 24, 27),
                bg_sidebar: Color32::from_rgb(30, 30, 34),
                bg_card: Color32::from_rgb(38, 38, 43),
                bg_card_hover: Color32::from_rgb(48, 48, 54),
                bg_selected: Color32::from_rgba_unmultiplied(96, 205, 255, 38),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                text_primary: Color32::from_rgb(244, 244, 246),
                text_secondary: Color32::from_rgb(164, 168, 178),
                accent: Color32::from_rgb(96, 205, 255),
                cpu_line: Color32::from_rgb(76, 194, 255),
                mem_line: Color32::from_rgb(180, 128, 255),
                disk_line: Color32::from_rgb(92, 214, 152),
                net_line: Color32::from_rgb(255, 185, 86),
                gpu_line: Color32::from_rgb(255, 124, 168),
                danger: Color32::from_rgb(255, 108, 108),
                success: Color32::from_rgb(92, 214, 152),
                warning: Color32::from_rgb(252, 202, 87),
            }
        } else {
            Self {
                bg_canvas: Color32::from_rgb(243, 245, 249),
                bg_sidebar: Color32::from_rgb(235, 238, 244),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_hover: Color32::from_rgb(242, 245, 250),
                bg_selected: Color32::from_rgba_unmultiplied(0, 103, 192, 26),
                border: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
                text_primary: Color32::from_rgb(24, 26, 30),
                text_secondary: Color32::from_rgb(98, 104, 118),
                accent: Color32::from_rgb(0, 103, 192),
                cpu_line: Color32::from_rgb(0, 120, 212),
                mem_line: Color32::from_rgb(122, 68, 204),
                disk_line: Color32::from_rgb(16, 137, 62),
                net_line: Color32::from_rgb(214, 120, 0),
                gpu_line: Color32::from_rgb(198, 56, 112),
                danger: Color32::from_rgb(196, 43, 28),
                success: Color32::from_rgb(16, 137, 62),
                warning: Color32::from_rgb(176, 118, 0),
            }
        }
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
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(12);
    ctx.set_style(style);
    p
}

pub fn card_frame(p: &FluentPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}
