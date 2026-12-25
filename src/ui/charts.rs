use egui::{Color32, Mesh, Pos2, Rect, Sense, Stroke, Ui, Vec2, epaint::PathShape};

/// Renders a smooth flowing sparkline curve with subtle 4x6 grid and gradient fill.
/// `scroll_phase` in `[0.0, 1.0]` smoothly slides the curve between sample ticks.
pub fn sparkline_smooth(
    ui: &mut Ui,
    values: &[f32],
    max_value: f32,
    color: Color32,
    height: f32,
    scroll_phase: f32,
) {
    let width = ui.available_width().max(80.0);
    let (rect, _response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint_sparkline(ui, rect, values, max_value, color, None, scroll_phase);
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
    paint_sparkline(ui, rect, values, max_value, color, selected_index, 0.0);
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
    scroll_phase: f32,
) {
    let painter = ui.painter_at(rect);
    let bg = color.gamma_multiply(0.035);
    painter.rect_filled(rect, 8.0, bg);
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0_f32, color.gamma_multiply(0.16)),
        egui::StrokeKind::Inside,
    );

    // Subtle Argus-style 4x6 grid
    let grid_stroke = Stroke::new(0.5_f32, color.gamma_multiply(0.10));
    for r in 1..4 {
        let y = rect.bottom() - rect.height() * (r as f32 / 4.0);
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], grid_stroke);
    }
    for c in 1..6 {
        let x = rect.left() + rect.width() * (c as f32 / 6.0);
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], grid_stroke);
    }

    if values.len() < 2 {
        return;
    }

    let safe_max = max_value.max(1.0);
    let n = values.len();
    let step_x = rect.width() / (n - 1).max(1) as f32;
    let phase_px = scroll_phase.clamp(0.0, 1.0) * step_x;

    // Raw sample positions
    let mut raw: Vec<Pos2> = Vec::with_capacity(n);
    for (i, &val) in values.iter().enumerate() {
        let x = rect.left() + i as f32 * step_x - phase_px;
        let norm = (val / safe_max).clamp(0.0, 1.0);
        let y = rect.bottom() - norm * (rect.height() - 6.0) - 3.0;
        raw.push(Pos2::new(x, y));
    }

    // Smooth Catmull-Rom subdivision for fluid curves (4 subdivisions per segment)
    let mut smooth = Vec::with_capacity(raw.len() * 4);
    for i in 0..raw.len() - 1 {
        let p0 = if i == 0 { raw[0] } else { raw[i - 1] };
        let p1 = raw[i];
        let p2 = raw[i + 1];
        let p3 = if i + 2 < raw.len() { raw[i + 2] } else { raw[i + 1] };
        for sub in 0..4 {
            let t = sub as f32 / 4.0;
            let pt = catmull_rom(p0, p1, p2, p3, t);
            smooth.push(Pos2::new(pt.x, pt.y.clamp(rect.top() + 2.0, rect.bottom() - 1.0)));
        }
    }
    if let Some(&last) = raw.last() {
        smooth.push(Pos2::new(last.x.max(rect.right()), last.y));
    }

    // Vertical gradient area fill under the smooth curve
    let mut mesh = Mesh::default();
    let top_color = color.gamma_multiply(0.24);
    let bot_color = color.gamma_multiply(0.01);
    for (i, pt) in smooth.iter().copied().enumerate() {
        let idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(pt, top_color);
        mesh.colored_vertex(Pos2::new(pt.x, rect.bottom()), bot_color);
        if i > 0 {
            mesh.add_triangle(idx - 2, idx - 1, idx);
            mesh.add_triangle(idx - 1, idx + 1, idx);
        }
    }
    painter.add(mesh);

    // Crisp 1.5px Argus-style stroke
    painter.add(PathShape::line(smooth, Stroke::new(1.5_f32, color)));

    if let Some(idx) = selected_index
        && let Some(&pt) = raw.get(idx)
    {
        painter.line_segment(
            [Pos2::new(pt.x, rect.top()), Pos2::new(pt.x, rect.bottom())],
            Stroke::new(1.2_f32, Color32::WHITE.gamma_multiply(0.8)),
        );
        painter.circle_filled(pt, 4.0, color);
        painter.circle_stroke(pt, 5.5, Stroke::new(1.2_f32, Color32::WHITE.gamma_multiply(0.85)));
    }
}

fn catmull_rom(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let t2 = t * t;
    let t3 = t2 * t;
    let x = 0.5
        * ((2.0 * p1.x)
            + (-p0.x + p2.x) * t
            + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
            + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
    let y = 0.5
        * ((2.0 * p1.y)
            + (-p0.y + p2.y) * t
            + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
            + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
    Pos2::new(x, y)
}
