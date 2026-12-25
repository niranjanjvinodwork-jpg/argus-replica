use crate::model::AppPage;
use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2, epaint::PathShape};

/// Draw a crisp vector navigation icon (zero font glyph dependency).
pub fn draw_nav_icon(ui: &mut Ui, page: AppPage, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    let s = Stroke::new(1.4_f32, color);
    let c = rect.center();
    let r = size * 0.38;

    match page {
        AppPage::Processes => {
            // 3 horizontal bars representing process rows
            for dy in [-r * 0.65, 0.0, r * 0.65] {
                p.line_segment([Pos2::new(c.x - r, c.y + dy), Pos2::new(c.x + r, c.y + dy)], s);
            }
        }
        AppPage::Performance => {
            // Smooth pulse waveform
            let pts = vec![
                Pos2::new(c.x - r, c.y + r * 0.2),
                Pos2::new(c.x - r * 0.45, c.y + r * 0.2),
                Pos2::new(c.x - r * 0.15, c.y - r * 0.7),
                Pos2::new(c.x + r * 0.2, c.y + r * 0.65),
                Pos2::new(c.x + r * 0.5, c.y - r * 0.1),
                Pos2::new(c.x + r, c.y - r * 0.1),
            ];
            p.add(PathShape::line(pts, s));
        }
        AppPage::History => {
            // Clock face
            p.circle_stroke(c, r, s);
            p.line_segment([c, Pos2::new(c.x, c.y - r * 0.55)], s);
            p.line_segment([c, Pos2::new(c.x + r * 0.45, c.y + r * 0.15)], s);
        }
        AppPage::Network => {
            // Opposing transfer arrows
            p.line_segment([Pos2::new(c.x - r, c.y - r * 0.35), Pos2::new(c.x + r, c.y - r * 0.35)], s);
            p.line_segment([Pos2::new(c.x + r * 0.55, c.y - r * 0.75), Pos2::new(c.x + r, c.y - r * 0.35)], s);
            p.line_segment([Pos2::new(c.x + r, c.y + r * 0.35), Pos2::new(c.x - r, c.y + r * 0.35)], s);
            p.line_segment([Pos2::new(c.x - r * 0.55, c.y + r * 0.75), Pos2::new(c.x - r, c.y + r * 0.35)], s);
        }
        AppPage::FileLocks => {
            // Padlock
            let body = Rect::from_center_size(
                Pos2::new(c.x, c.y + r * 0.28),
                Vec2::new(r * 1.4, r * 1.05),
            );
            p.rect_stroke(body, 2.0, s, egui::StrokeKind::Inside);
            p.line_segment([Pos2::new(c.x - r * 0.4, c.y - r * 0.2), Pos2::new(c.x - r * 0.4, c.y - r * 0.6)], s);
            p.line_segment([Pos2::new(c.x + r * 0.4, c.y - r * 0.2), Pos2::new(c.x + r * 0.4, c.y - r * 0.6)], s);
            p.line_segment([Pos2::new(c.x - r * 0.4, c.y - r * 0.6), Pos2::new(c.x + r * 0.4, c.y - r * 0.6)], s);
        }
        AppPage::Services => {
            // Gear-like circle with inner dot and 4 spokes
            p.circle_stroke(c, r * 0.68, s);
            p.circle_filled(c, 1.5, color);
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                p.line_segment(
                    [
                        Pos2::new(c.x + dx * r * 0.68, c.y + dy * r * 0.68),
                        Pos2::new(c.x + dx * r, c.y + dy * r),
                    ],
                    s,
                );
            }
        }
        AppPage::Startup => {
            // Rocket/play triangle
            let pts = vec![
                Pos2::new(c.x - r * 0.55, c.y - r * 0.72),
                Pos2::new(c.x + r * 0.8, c.y),
                Pos2::new(c.x - r * 0.55, c.y + r * 0.72),
            ];
            p.add(PathShape::closed_line(pts, s));
        }
        AppPage::Settings => {
            // Sliders
            for (dy, knob_x) in [(-r * 0.5, -r * 0.3), (0.0, r * 0.35), (r * 0.5, -r * 0.1)] {
                p.line_segment([Pos2::new(c.x - r, c.y + dy), Pos2::new(c.x + r, c.y + dy)], s);
                p.circle_filled(Pos2::new(c.x + knob_x, c.y + dy), 2.1, color);
            }
        }
    }
}

/// Draw a tiny sort chevron (up/down) with zero missing-glyph risk.
pub fn draw_sort_arrow(ui: &mut Ui, desc: bool, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), egui::Sense::hover());
    let c = rect.center();
    let w = 3.5;
    let h = 2.2;
    let pts = if desc {
        vec![
            Pos2::new(c.x - w, c.y - h * 0.5),
            Pos2::new(c.x, c.y + h),
            Pos2::new(c.x + w, c.y - h * 0.5),
        ]
    } else {
        vec![
            Pos2::new(c.x - w, c.y + h * 0.5),
            Pos2::new(c.x, c.y - h),
            Pos2::new(c.x + w, c.y + h * 0.5),
        ]
    };
    ui.painter().add(PathShape::line(pts, Stroke::new(1.4_f32, color)));
}

/// Draw a pause or play vector icon.
pub fn draw_play_pause(ui: &mut Ui, paused: bool, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    let c = rect.center();
    if paused {
        let pts = vec![
            Pos2::new(c.x - 3.0, c.y - 4.0),
            Pos2::new(c.x + 4.0, c.y),
            Pos2::new(c.x - 3.0, c.y + 4.0),
        ];
        ui.painter().add(PathShape::convex_polygon(pts, color, Stroke::NONE));
    } else {
        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(c.x - 2.3, c.y), Vec2::new(2.2, 8.5)), 0.8, color);
        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(c.x + 2.3, c.y), Vec2::new(2.2, 8.5)), 0.8, color);
    }
}

/// Draw a crisp sun or moon icon for the theme toggle.
pub fn draw_theme_icon(ui: &mut Ui, dark: bool, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    let c = rect.center();
    let s = Stroke::new(1.3_f32, color);
    if dark {
        // Sun
        ui.painter().circle_stroke(c, 2.8, s);
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            ui.painter().line_segment(
                [Pos2::new(c.x + dx * 4.2, c.y + dy * 4.2), Pos2::new(c.x + dx * 5.6, c.y + dy * 5.6)],
                s,
            );
        }
    } else {
        // Crescent moon (simple clean stroke)
        ui.painter().circle_stroke(c, 3.8, s);
        ui.painter().circle_filled(Pos2::new(c.x + 2.2, c.y - 1.5), 3.0, ui.visuals().panel_fill);
    }
}

/// Deterministic subtle rounded-square icon badge for each process row.
pub fn draw_process_badge(ui: &mut Ui, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let lower = name.to_lowercase();
    let color = if lower.contains("svchost") || lower.contains("system") || lower.contains("wudf") {
        Color32::from_rgb(92, 110, 130)
    } else if lower.contains("powershell") || lower.contains("cmd") || lower.contains("terminal") {
        Color32::from_rgb(18, 120, 210)
    } else if lower.contains("edge") || lower.contains("chrome") || lower.contains("firefox") {
        Color32::from_rgb(38, 162, 105)
    } else if lower.contains("argus") {
        Color32::from_rgb(76, 194, 255)
    } else {
        // Deterministic pastel hue from name hash
        let hash = name.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
        let palette = [
            Color32::from_rgb(76, 160, 224),
            Color32::from_rgb(142, 116, 220),
            Color32::from_rgb(66, 180, 132),
            Color32::from_rgb(220, 148, 60),
            Color32::from_rgb(214, 98, 138),
            Color32::from_rgb(68, 178, 178),
        ];
        palette[(hash as usize) % palette.len()]
    };

    ui.painter().rect_filled(rect, 4.0, color.gamma_multiply(0.22));
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0_f32, color.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    let ch = name.chars().next().unwrap_or('?').to_ascii_uppercase();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        ch,
        egui::FontId::proportional(size * 0.56),
        color,
    );
}
