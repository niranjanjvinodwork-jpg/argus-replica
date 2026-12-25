use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2, epaint::PathShape};

/// Renders a crisp filled area sparkline chart with optional grid lines.
pub fn sparkline(ui: &mut Ui, values: &[f32], max_value: f32, color: Color32, height: f32) {
    let width = ui.available_width().max(80.0);
    let (rect, _response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint_sparkline(ui, rect, values, max_value, color, None);
}

/// Renders an interactive sparkline chart and returns the clicked sample index if clicked.
pub fn interactive_sparkline(
    ui: &mut Ui,
    values: &[f32],
    max_value: f32,
    color: Color32,
    height: f32,
    selected_index: Option<usize>,
) -> Option<usize> {
    let width = ui.available_width().max(120.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    paint_sparkline(ui, rect, values, max_value, color, selected_index);
    if response.clicked()
        && !values.is_empty()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let idx = (t * (values.len().saturating_sub(1)) as f32).round() as usize;
        return Some(idx.min(values.len() - 1));
    }
    None
}

fn paint_sparkline(
    ui: &mut Ui,
    rect: Rect,
    values: &[f32],
    max_value: f32,
    color: Color32,
    selected_index: Option<usize>,
) {
    let painter = ui.painter_at(rect);
    let bg = color.gamma_multiply(0.06);
    painter.rect_filled(rect, 6.0, bg);
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0_f32, color.gamma_multiply(0.28)),
        egui::StrokeKind::Inside,
    );

    // Subtle horizontal grid lines (25%, 50%, 75%)
    for frac in [0.25f32, 0.5, 0.75] {
        let y = rect.bottom() - rect.height() * frac;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(0.5_f32, color.gamma_multiply(0.18)),
        );
    }

    if values.len() < 2 {
        return;
    }

    let safe_max = max_value.max(1.0);
    let step_x = rect.width() / (values.len() - 1) as f32;

    let mut line_pts = Vec::with_capacity(values.len());
    for (i, &val) in values.iter().enumerate() {
        let x = rect.left() + i as f32 * step_x;
        let norm = (val / safe_max).clamp(0.0, 1.0);
        let y = rect.bottom() - norm * (rect.height() - 4.0) - 2.0;
        line_pts.push(Pos2::new(x, y));
    }

    // Translucent area fill under the line
    let mut fill_pts = Vec::with_capacity(line_pts.len() + 2);
    fill_pts.push(Pos2::new(rect.left(), rect.bottom()));
    fill_pts.extend_from_slice(&line_pts);
    fill_pts.push(Pos2::new(rect.right(), rect.bottom()));
    painter.add(PathShape::convex_polygon(
        fill_pts,
        color.gamma_multiply(0.16),
        Stroke::NONE,
    ));

    painter.add(PathShape::line(
        line_pts.clone(),
        Stroke::new(1.8_f32, color),
    ));

    if let Some(idx) = selected_index
        && let Some(&pt) = line_pts.get(idx)
    {
        painter.line_segment(
            [Pos2::new(pt.x, rect.top()), Pos2::new(pt.x, rect.bottom())],
            Stroke::new(1.2_f32, Color32::WHITE.gamma_multiply(0.75)),
        );
        painter.circle_filled(pt, 4.0, color);
    }
}
