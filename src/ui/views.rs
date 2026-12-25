use crate::model::{
    PriorityLevel, ProcessEntry, ProcessSort, ProcessViewMode, format_bytes, format_rate,
    format_uptime,
};
use crate::platform;
use crate::theme::{self, card_frame};
use crate::ui::ArgusReplicaApp;
use crate::ui::{charts, icons};
use egui::{Align, Color32, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Ui, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;

pub fn render_processes(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    let phase = app.scroll_phase;
    let ctx = ui.ctx().clone();

    // Top live smooth sparkline strip (CPU, Memory, Disk, Network) — unified with Performance cards
    let mut jump_to_perf = false;
    ui.columns(4, |cols| {
        let r0 = card_frame(&app.palette).show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("CPU").strong().size(12.5).color(app.palette.cpu_line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.1}%", app.snapshot.total_cpu_percent)).strong().size(13.5));
                });
            });
            charts::sparkline_smooth(ui, &app.cpu_vals, 100.0, app.palette.cpu_line, 44.0, phase);
            ui.label(
                RichText::new(format!("{:.2} GHz  ·  {} cores", app.snapshot.cpu_freq_mhz as f64 / 1000.0, app.snapshot.per_core_cpu.len()))
                    .size(10.5)
                    .color(app.palette.text_secondary),
            );
        });
        if cols[0].interact(r0.response.rect, egui::Id::new("kpi_cpu"), Sense::click()).clicked() {
            jump_to_perf = true;
        }

        let r1 = card_frame(&app.palette).show(&mut cols[1], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Memory").strong().size(12.5).color(app.palette.mem_line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.0}%", app.snapshot.mem_percent())).strong().size(13.5));
                });
            });
            charts::sparkline_smooth(ui, &app.mem_vals, 100.0, app.palette.mem_line, 44.0, phase);
            ui.label(
                RichText::new(format!("{} / {}", format_bytes(app.snapshot.mem_used_bytes), format_bytes(app.snapshot.mem_total_bytes)))
                    .size(10.5)
                    .color(app.palette.text_secondary),
            );
        });
        if cols[1].interact(r1.response.rect, egui::Id::new("kpi_mem"), Sense::click()).clicked() {
            jump_to_perf = true;
        }

        let r2 = card_frame(&app.palette).show(&mut cols[2], |ui| {
            let total = app.snapshot.disk_read_bps.saturating_add(app.snapshot.disk_write_bps);
            let max_d = app.disk_vals.iter().copied().fold(64.0f32, f32::max);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Disk").strong().size(12.5).color(app.palette.disk_line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format_rate(total)).strong().size(12.5));
                });
            });
            charts::sparkline_smooth(ui, &app.disk_vals, max_d, app.palette.disk_line, 44.0, phase);
            ui.label(
                RichText::new(format!("R {}  ·  W {}", format_rate(app.snapshot.disk_read_bps), format_rate(app.snapshot.disk_write_bps)))
                    .size(10.5)
                    .color(app.palette.text_secondary),
            );
        });
        if cols[2].interact(r2.response.rect, egui::Id::new("kpi_disk"), Sense::click()).clicked() {
            jump_to_perf = true;
        }

        let r3 = card_frame(&app.palette).show(&mut cols[3], |ui| {
            let total = app.snapshot.net_rx_bps.saturating_add(app.snapshot.net_tx_bps);
            let max_n = app.net_vals.iter().copied().fold(64.0f32, f32::max);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Network").strong().size(12.5).color(app.palette.net_line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format_rate(total)).strong().size(12.5));
                });
            });
            charts::sparkline_smooth(ui, &app.net_vals, max_n, app.palette.net_line, 44.0, phase);
            ui.label(
                RichText::new(format!("Down {}  ·  Up {}", format_rate(app.snapshot.net_rx_bps), format_rate(app.snapshot.net_tx_bps)))
                    .size(10.5)
                    .color(app.palette.text_secondary),
            );
        });
        if cols[3].interact(r3.response.rect, egui::Id::new("kpi_net"), Sense::click()).clicked() {
            jump_to_perf = true;
        }
    });
    if jump_to_perf {
        app.active_page = crate::model::AppPage::Performance;
        app.page_changed_at = std::time::Instant::now();
    }

    ui.add_space(8.0);

    // Toolbar: view mode, search, and end task actions
    ui.horizontal(|ui| {
        ui.selectable_value(&mut app.process_view_mode, ProcessViewMode::Apps, "Apps");
        ui.selectable_value(&mut app.process_view_mode, ProcessViewMode::Flat, "List");
        ui.selectable_value(&mut app.process_view_mode, ProcessViewMode::Tree, "Process Tree");

        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.process_search)
                .desired_width(220.0)
                .hint_text("Search apps..."),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(pid) = app.selected_pid {
                if ui
                    .button(RichText::new("End tree").color(app.palette.danger))
                    .clicked()
                {
                    match platform::kill_process_tree(pid, &app.processes) {
                        Ok(n) => app.set_status(format!("Ended {n} process(es) in tree")),
                        Err(e) => app.set_status(e),
                    }
                    app.sample_now();
                }
                if ui
                    .button(RichText::new("End task").color(app.palette.danger))
                    .clicked()
                {
                    match platform::kill_process(pid) {
                        Ok(()) => app.set_status("Ended task".to_string()),
                        Err(e) => app.set_status(e),
                    }
                    app.sample_now();
                }
            }
        });
    });

    ui.add_space(4.0);

    // Recompute zero-clone index list ONLY when data, query, sort, or mode changes
    let query = app.process_search.trim().to_lowercase();
    if app.rows_dirty
        || app.last_query != query
        || app.last_sort != app.process_sort
        || app.last_sort_desc != app.sort_desc
        || app.last_view_mode != app.process_view_mode
    {
        app.cached_rows = match app.process_view_mode {
            ProcessViewMode::Apps | ProcessViewMode::Flat => {
                let mut indices: Vec<usize> = app
                    .processes
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        query.is_empty()
                            || p.name.to_lowercase().contains(&query)
                            || p.pid.to_string().contains(&query)
                    })
                    .map(|(i, _)| i)
                    .collect();
                let procs = &app.processes;
                let sort = app.process_sort;
                let desc = app.sort_desc;
                indices.sort_unstable_by(|&ai, &bi| {
                    let a = &procs[ai];
                    let b = &procs[bi];
                    let ord = match sort {
                        ProcessSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                        ProcessSort::Pid => a.pid.cmp(&b.pid),
                        ProcessSort::Cpu => a.cpu_percent.total_cmp(&b.cpu_percent),
                        ProcessSort::Memory => a.memory_bytes.cmp(&b.memory_bytes),
                        ProcessSort::Disk => a.total_disk_bps().cmp(&b.total_disk_bps()),
                        ProcessSort::Status => a.status.cmp(&b.status),
                    };
                    if desc { ord.reverse() } else { ord }
                });
                indices.into_iter().map(|i| (i, 0)).collect()
            }
            ProcessViewMode::Tree => build_tree_indices(&app.processes, &query),
        };
        app.last_query = query;
        app.last_sort = app.process_sort;
        app.last_sort_desc = app.sort_desc;
        app.last_view_mode = app.process_view_mode;
        app.rows_dirty = false;
    }

    // Clean Task Manager column layout (PID removed from main menu!)
    let total_w = ui.available_width().max(600.0);
    let w_cpu = 84.0;
    let w_mem = 104.0;
    let w_disk = 104.0;
    let w_status = 96.0;
    let w_name = (total_w - w_cpu - w_mem - w_disk - w_status - 18.0).max(200.0);

    // Crisp table header with vector sort chevrons
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        sort_header(ui, "Name", w_name, ProcessSort::Name, &mut app.process_sort, &mut app.sort_desc, Align::LEFT, app.palette.accent);
        sort_header(ui, "CPU", w_cpu, ProcessSort::Cpu, &mut app.process_sort, &mut app.sort_desc, Align::RIGHT, app.palette.accent);
        sort_header(ui, "Memory", w_mem, ProcessSort::Memory, &mut app.process_sort, &mut app.sort_desc, Align::RIGHT, app.palette.accent);
        sort_header(ui, "Disk", w_disk, ProcessSort::Disk, &mut app.process_sort, &mut app.sort_desc, Align::RIGHT, app.palette.accent);
        sort_header(ui, "Status", w_status, ProcessSort::Status, &mut app.process_sort, &mut app.sort_desc, Align::RIGHT, app.palette.accent);
    });
    ui.separator();

    let mut pending_action: Option<RowAction> = None;
    let row_h = 28.0;
    let row_count = app.cached_rows.len();

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_h, row_count, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (offset, row_idx) in range.enumerate() {
                let (proc_idx, depth) = app.cached_rows[row_idx];
                let Some(proc) = app.processes.get(proc_idx) else {
                    continue;
                };
                let selected = app.selected_pid == Some(proc.pid);
                let (row_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(total_w - 8.0, row_h),
                    Sense::click(),
                );

                // Smooth hover / selection highlight
                let base_bg = if selected {
                    app.palette.bg_selected
                } else if resp.hovered() {
                    app.palette.bg_card_hover
                } else if offset % 2 == 1 {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 3)
                } else {
                    Color32::TRANSPARENT
                };
                if base_bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(row_rect, 4.0, base_bg);
                }

                // Exact cell rects (no PID column)
                let mut x = row_rect.left();
                let r_name = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w_name, row_h));
                x += w_name;
                let r_cpu = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w_cpu, row_h));
                x += w_cpu;
                let r_mem = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w_mem, row_h));
                x += w_mem;
                let r_disk = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w_disk, row_h));
                x += w_disk;
                let r_status = Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(w_status, row_h));

                // Argus amber heat-map cell shading
                let cpu_heat = ((proc.cpu_percent - 1.0) / 39.0).clamp(0.0, 1.0);
                let mem_heat = ((proc.memory_bytes as f32 - 200_000_000.0) / 1_900_000_000.0).clamp(0.0, 1.0);
                let disk_bps = proc.total_disk_bps();
                let disk_heat = if disk_bps > 1_048_576 {
                    ((disk_bps as f32 / 1_048_576.0).log10() / 2.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if cpu_heat > 0.01 {
                    ui.painter().rect_filled(r_cpu.shrink2(Vec2::new(1.0, 1.0)), 2.0, app.palette.heat_bg(cpu_heat));
                }
                if mem_heat > 0.01 {
                    ui.painter().rect_filled(r_mem.shrink2(Vec2::new(1.0, 1.0)), 2.0, app.palette.heat_bg(mem_heat));
                }
                if disk_heat > 0.01 {
                    ui.painter().rect_filled(r_disk.shrink2(Vec2::new(1.0, 1.0)), 2.0, app.palette.heat_bg(disk_heat));
                }

                // Name cell with REAL native Windows Task Manager icon!
                let mut name_ui = ui.new_child(egui::UiBuilder::new().max_rect(r_name));
                name_ui.horizontal_centered(|ui| {
                    ui.add_space(6.0 + (depth.min(6) as f32) * 14.0);
                    app.icon_cache.draw_icon(&ctx, ui, &proc.name, &proc.exe_path, 16.0);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&proc.name)
                            .size(12.5)
                            .color(app.palette.text_primary),
                    );
                    if proc.efficiency_mode {
                        ui.label(RichText::new("Eco").size(10.0).color(app.palette.success));
                    }
                });

                // Numeric columns (RIGHT-aligned)
                let text_col = app.palette.text_primary;
                let dim_col = app.palette.text_secondary;
                ui.painter().text(
                    Pos2::new(r_cpu.right() - 8.0, r_cpu.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{:.1}%", proc.cpu_percent),
                    egui::FontId::proportional(12.0),
                    text_col,
                );
                ui.painter().text(
                    Pos2::new(r_mem.right() - 8.0, r_mem.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format_bytes(proc.memory_bytes),
                    egui::FontId::proportional(12.0),
                    text_col,
                );
                ui.painter().text(
                    Pos2::new(r_disk.right() - 8.0, r_disk.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format_rate(disk_bps),
                    egui::FontId::proportional(12.0),
                    dim_col,
                );
                ui.painter().text(
                    Pos2::new(r_status.right() - 8.0, r_status.center().y),
                    egui::Align2::RIGHT_CENTER,
                    &proc.status,
                    egui::FontId::proportional(11.5),
                    dim_col,
                );

                let pid = proc.pid;
                let name_owned = proc.name.clone();
                let eff_now = proc.efficiency_mode;
                let prio_now = proc.priority;

                if resp.clicked() {
                    app.selected_pid = Some(pid);
                }

                let resp = resp.on_hover_ui(|ui| {
                    ui.label(RichText::new(&name_owned).strong());
                    ui.label(format!("PID: {pid}"));
                    if !proc.exe_path.is_empty() {
                        ui.label(RichText::new(&proc.exe_path).size(10.5).weak());
                    }
                });

                resp.context_menu(|ui| {
                    ui.label(RichText::new(format!("{name_owned} (PID {pid})")).strong());
                    ui.separator();
                    if ui.button("End task").clicked() {
                        pending_action = Some(RowAction::Kill(pid));
                        ui.close_menu();
                    }
                    if ui.button("End process tree").clicked() {
                        pending_action = Some(RowAction::KillTree(pid));
                        ui.close_menu();
                    }
                    ui.separator();
                    let next_eff = !eff_now;
                    let eff_label = if eff_now {
                        "Disable Efficiency mode"
                    } else {
                        "Enable Efficiency mode"
                    };
                    if ui.button(eff_label).clicked() {
                        pending_action = Some(RowAction::Efficiency(pid, name_owned.clone(), next_eff, false));
                        ui.close_menu();
                    }
                    if ui.button(format!("{eff_label} + Save rule")).clicked() {
                        pending_action = Some(RowAction::Efficiency(pid, name_owned.clone(), next_eff, true));
                        ui.close_menu();
                    }
                    ui.menu_button("Set priority", |ui| {
                        for level in PriorityLevel::ALL {
                            let active = prio_now == level;
                            if ui.selectable_label(active, level.label()).clicked() {
                                pending_action = Some(RowAction::Priority(pid, name_owned.clone(), level, false));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        for level in PriorityLevel::ALL {
                            if ui.button(format!("{} (Save rule)", level.label())).clicked() {
                                pending_action = Some(RowAction::Priority(pid, name_owned.clone(), level, true));
                                ui.close_menu();
                            }
                        }
                    });
                });
            }
        });

    if let Some(action) = pending_action {
        match action {
            RowAction::Kill(pid) => {
                match platform::kill_process(pid) {
                    Ok(()) => app.set_status(format!("Ended PID {pid}")),
                    Err(e) => app.set_status(e),
                }
                app.sample_now();
            }
            RowAction::KillTree(pid) => {
                match platform::kill_process_tree(pid, &app.processes) {
                    Ok(n) => app.set_status(format!("Ended {n} process(es) in tree")),
                    Err(e) => app.set_status(e),
                }
                app.sample_now();
            }
            RowAction::Efficiency(pid, name, enable, save_rule) => {
                match platform::set_efficiency_mode(pid, enable) {
                    Ok(()) => {
                        app.efficiency_flags.insert(pid, enable);
                        if save_rule {
                            app.rules.upsert(name.clone(), None, Some(enable));
                            app.set_status(format!("Efficiency mode={enable} saved for {name}"));
                        } else {
                            app.set_status(format!("Efficiency mode={enable} for PID {pid}"));
                        }
                    }
                    Err(e) => app.set_status(e),
                }
            }
            RowAction::Priority(pid, name, level, save_rule) => {
                match platform::set_priority(pid, level) {
                    Ok(()) => {
                        app.priority_flags.insert(pid, level);
                        if save_rule {
                            app.rules.upsert(name.clone(), Some(level), None);
                            app.set_status(format!("Priority={} saved for {name}", level.label()));
                        } else {
                            app.set_status(format!("Priority={} for PID {pid}", level.label()));
                        }
                    }
                    Err(e) => app.set_status(e),
                }
            }
        }
    }
}

enum RowAction {
    Kill(u32),
    KillTree(u32),
    Efficiency(u32, String, bool, bool),
    Priority(u32, String, PriorityLevel, bool),
}

#[allow(clippy::too_many_arguments)]
fn sort_header(
    ui: &mut Ui,
    label: &str,
    width: f32,
    col: ProcessSort,
    current: &mut ProcessSort,
    desc: &mut bool,
    align: Align,
    accent: Color32,
) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click());
    let active = *current == col;
    let color = if active || resp.hovered() {
        ui.visuals().text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    if align == Align::RIGHT {
        child.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if active {
                icons::draw_sort_arrow(ui, *desc, accent);
            }
            ui.label(RichText::new(label).strong().size(12.0).color(color));
        });
    } else {
        child.horizontal_centered(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new(label).strong().size(12.0).color(color));
            if active {
                icons::draw_sort_arrow(ui, *desc, accent);
            }
        });
    }

    if resp.clicked() {
        if *current == col {
            *desc = !*desc;
        } else {
            *current = col;
            *desc = !matches!(col, ProcessSort::Name | ProcessSort::Pid);
        }
    }
}

fn build_tree_indices(processes: &[ProcessEntry], query: &str) -> Vec<(usize, usize)> {
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    let by_pid: HashMap<u32, usize> = processes
        .iter()
        .enumerate()
        .map(|(i, p)| (p.pid, i))
        .collect();
    let mut roots = Vec::new();
    for (i, p) in processes.iter().enumerate() {
        if let Some(ppid) = p.parent_pid
            && by_pid.contains_key(&ppid)
            && ppid != p.pid
        {
            children.entry(ppid).or_default().push(i);
            continue;
        }
        roots.push(i);
    }
    roots.sort_by(|&a, &b| processes[b].cpu_percent.total_cmp(&processes[a].cpu_percent));

    let mut out = Vec::with_capacity(processes.len());
    let mut visited = std::collections::HashSet::with_capacity(processes.len());
    fn visit(
        idx: usize,
        depth: usize,
        processes: &[ProcessEntry],
        children: &HashMap<u32, Vec<usize>>,
        visited: &mut std::collections::HashSet<u32>,
        out: &mut Vec<(usize, usize)>,
        query: &str,
    ) {
        let node = &processes[idx];
        if !visited.insert(node.pid) {
            return;
        }
        if query.is_empty()
            || node.name.to_lowercase().contains(query)
            || node.pid.to_string().contains(query)
        {
            out.push((idx, depth));
        }
        if let Some(list) = children.get(&node.pid) {
            for &child_idx in list {
                visit(child_idx, depth + 1, processes, children, visited, out, query);
            }
        }
    }
    for root in roots {
        visit(root, 0, processes, &children, &mut visited, &mut out, query);
    }
    out
}

fn metric_bar(ui: &mut Ui, fraction: f32, color: Color32, width: f32, height: f32) {
    let frac = fraction.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let radius = height * 0.5;
    ui.painter().rect_filled(rect, radius, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
    if frac > 0.005 {
        let fill_w = (rect.width() * frac).max(height);
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), rect.height()));
        ui.painter().rect_filled(fill_rect, radius, color.gamma_multiply(0.85));
    }
}

pub fn render_performance(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    let phase = app.scroll_phase;
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
        ui.heading(RichText::new("Performance").size(20.0).color(app.palette.text_primary));
        ui.add_space(6.0);

        card_frame(&app.palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("CPU").strong().size(15.5).color(app.palette.cpu_line));
                ui.label(RichText::new(&app.snapshot.cpu_brand).size(12.0).color(app.palette.text_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.1}%", app.snapshot.total_cpu_percent)).strong().size(18.0));
                });
            });
            charts::sparkline_smooth(ui, &app.cpu_vals, 100.0, app.palette.cpu_line, 118.0, phase);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Speed: {:.2} GHz", app.snapshot.cpu_freq_mhz as f64 / 1000.0));
                ui.separator();
                ui.label(format!("Cores: {}", app.snapshot.per_core_cpu.len()));
                ui.separator();
                ui.label(format!("Processes: {}", app.snapshot.process_count));
                ui.separator();
                ui.label(format!("Uptime: {}", format_uptime(app.snapshot.uptime_secs)));
                if let Some(mw) = app.hw_info.power.charge_rate_mw {
                    ui.separator();
                    let w = (mw.abs() as f32) / 1000.0;
                    let dir = if mw >= 0 { "Charging" } else { "Draw" };
                    ui.label(format!("{dir}: {w:.1} W"));
                }
                let best_temp = app.snapshot.cpu_temp_c.or_else(|| {
                    app.hw_info
                        .thermal_sensors
                        .iter()
                        .map(|(_, t)| *t)
                        .reduce(f32::max)
                });
                ui.separator();
                if let Some(temp) = best_temp {
                    let temp_col = if temp >= 80.0 {
                        app.palette.danger
                    } else if temp >= 65.0 {
                        app.palette.warning
                    } else {
                        app.palette.success
                    };
                    ui.label(RichText::new(format!("Temp: {temp:.1} °C")).strong().color(temp_col));
                } else {
                    ui.label(RichText::new("Temp: N/A").color(app.palette.text_secondary))
                        .on_hover_text("No thermal sensor exposed. Try Run as Administrator (for ACPI zones) or run LibreHardwareMonitor for AMD Ryzen/Intel die temperatures.");
                }
            });

            if !app.snapshot.per_core_cpu.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Logical cores").size(11.5).color(app.palette.text_secondary));
                ui.horizontal_wrapped(|ui| {
                    for (idx, &pct) in app.snapshot.per_core_cpu.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("C{idx}: {pct:.0}%")).size(11.0).color(app.palette.text_secondary));
                            metric_bar(ui, pct / 100.0, app.palette.cpu_line, 68.0, 6.0);
                        });
                    }
                });
            }
        });

        ui.add_space(10.0);

        ui.columns(2, |cols| {
            card_frame(&app.palette).show(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Memory").strong().size(15.0).color(app.palette.mem_line));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.1}%", app.snapshot.mem_percent()))
                                .strong()
                                .size(14.5),
                        );
                    });
                });
                charts::sparkline_smooth(ui, &app.mem_vals, 100.0, app.palette.mem_line, 86.0, phase);
                ui.label(
                    RichText::new(format!(
                        "{} / {}  ·  Swap: {} / {}",
                        format_bytes(app.snapshot.mem_used_bytes),
                        format_bytes(app.snapshot.mem_total_bytes),
                        format_bytes(app.snapshot.swap_used_bytes),
                        format_bytes(app.snapshot.swap_total_bytes)
                    ))
                    .size(11.5)
                    .color(app.palette.text_secondary),
                );
            });

            card_frame(&app.palette).show(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Network").strong().size(15.0).color(app.palette.net_line));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Down {}   Up {}",
                                format_rate(app.snapshot.net_rx_bps),
                                format_rate(app.snapshot.net_tx_bps)
                            ))
                            .size(12.5),
                        );
                    });
                });
                let max_n = app.net_vals.iter().copied().fold(64.0f32, f32::max);
                charts::sparkline_smooth(ui, &app.net_vals, max_n, app.palette.net_line, 86.0, phase);
                ui.label(
                    RichText::new("Live aggregate receive + transmit rate")
                        .size(11.5)
                        .color(app.palette.text_secondary),
                );
            });
        });

        ui.add_space(10.0);

        card_frame(&app.palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Disks").strong().size(15.0).color(app.palette.disk_line));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Read: {}   Write: {}",
                            format_rate(app.snapshot.disk_read_bps),
                            format_rate(app.snapshot.disk_write_bps)
                        ))
                        .size(12.5),
                    );
                });
            });
            let max_d = app.disk_vals.iter().copied().fold(64.0f32, f32::max);
            charts::sparkline_smooth(ui, &app.disk_vals, max_d, app.palette.disk_line, 74.0, phase);
            ui.add_space(6.0);
            for disk in &app.snapshot.disks {
                let frac = if disk.total_bytes == 0 {
                    0.0
                } else {
                    disk.used_bytes as f32 / disk.total_bytes as f32
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{} ({})", disk.mount_point, disk.file_system));
                    metric_bar(ui, frac, app.palette.disk_line, 180.0, 6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            format_bytes(disk.used_bytes),
                            format_bytes(disk.total_bytes)
                        ))
                        .size(12.0)
                        .color(app.palette.text_secondary),
                    );
                });
            }
        });

        ui.add_space(10.0);

        // Power Supply / Battery + GPU / System Info (original Argus telemetry, ~0% CPU overhead)
        ui.columns(2, |cols| {
            card_frame(&app.palette).show(&mut cols[0], |ui| {
                let pwr = &app.hw_info.power;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Power & Battery").strong().size(14.5).color(app.palette.success));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let source = if pwr.ac_online {
                            if pwr.charging { "Plugged in (Charging)" } else { "AC Power" }
                        } else if pwr.has_battery {
                            "On Battery"
                        } else {
                            "Desktop Power"
                        };
                        ui.label(RichText::new(source).size(11.5).color(app.palette.text_secondary));
                    });
                });
                ui.add_space(4.0);
                if let Some(pct) = pwr.charge_percent {
                    ui.horizontal(|ui| {
                        metric_bar(ui, pct as f32 / 100.0, app.palette.success, 150.0, 6.0);
                        ui.label(RichText::new(format!("{pct}%")).strong().size(13.0));
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(secs) = pwr.remaining_secs {
                        let h = secs / 3600;
                        let m = (secs % 3600) / 60;
                        ui.label(format!("Est. remaining: {h}h {m:02}m"));
                        ui.separator();
                    }
                    if let Some(mw) = pwr.charge_rate_mw {
                        let w = (mw.abs() as f32) / 1000.0;
                        ui.label(format!("Rate: {:.1} W", w));
                        ui.separator();
                    }
                    let card_temp = app.snapshot.cpu_temp_c.or_else(|| {
                        app.hw_info
                            .thermal_sensors
                            .iter()
                            .map(|(_, t)| *t)
                            .reduce(f32::max)
                    });
                    if let Some(temp) = card_temp {
                        let tcol = if temp >= 80.0 {
                            app.palette.danger
                        } else if temp >= 65.0 {
                            app.palette.warning
                        } else {
                            app.palette.success
                        };
                        ui.label(RichText::new(format!("Temp: {temp:.1} °C")).color(tcol));
                        ui.separator();
                    }
                    if let Some(wear) = pwr.wear_percent() {
                        ui.label(format!("Health: {:.0}%", (100.0 - wear).clamp(0.0, 100.0)));
                    }
                });
                if let (Some(full), Some(design)) = (pwr.full_charge_mwh, pwr.design_mwh) {
                    ui.label(
                        RichText::new(format!("Capacity: {full} / {design} mWh"))
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
                }
                if let Some(ref plan) = pwr.power_plan {
                    ui.label(
                        RichText::new(format!("Power plan: {plan}"))
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
                }
            });

            card_frame(&app.palette).show(&mut cols[1], |ui| {
                ui.label(RichText::new("GPU & System").strong().size(15.5).color(app.palette.accent));
                ui.add_space(4.0);
                if let Some(ref gpu) = app.hw_info.gpu_name {
                    ui.label(RichText::new(gpu).strong().size(12.5));
                } else {
                    ui.label(RichText::new("Detecting GPU…").color(app.palette.text_secondary));
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(vram) = app.hw_info.gpu_vram_mb {
                        ui.label(format!("VRAM: {vram} MB"));
                    }
                    if let Some(ref drv) = app.hw_info.gpu_driver {
                        ui.separator();
                        ui.label(format!("Driver: {drv}"));
                    }
                });
                if let Some(ref model) = app.hw_info.system_model {
                    ui.label(
                        RichText::new(format!("Device: {model}"))
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
                }
                if let Some(ref os) = app.hw_info.os_version {
                    ui.label(
                        RichText::new(os)
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
                }
            });
        });

        if !app.hw_info.thermal_sensors.is_empty() || app.snapshot.cpu_temp_c.is_some() {
            ui.add_space(10.0);
            card_frame(&app.palette).show(ui, |ui| {
                ui.label(RichText::new("Temperatures & Thermal Sensors").strong().size(15.5).color(app.palette.warning));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(cpu_t) = app.snapshot.cpu_temp_c {
                        let col = if cpu_t >= 80.0 {
                            app.palette.danger
                        } else if cpu_t >= 65.0 {
                            app.palette.warning
                        } else {
                            app.palette.success
                        };
                        ui.label(RichText::new(format!("CPU: {cpu_t:.1} °C")).strong().color(col));
                        ui.separator();
                    }
                    for (name, temp) in &app.hw_info.thermal_sensors {
                        let col = if *temp >= 80.0 {
                            app.palette.danger
                        } else if *temp >= 65.0 {
                            app.palette.warning
                        } else {
                            app.palette.success
                        };
                        ui.label(RichText::new(format!("{name}: {temp:.1} °C")).color(col));
                        ui.separator();
                    }
                });
            });
        }
            });
            ui.add_space(6.0);
        });
    });
}

pub fn render_history(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.heading("History");
        ui.separator();
        ui.selectable_value(&mut app.history_window_secs, 60, "1 min");
        ui.selectable_value(&mut app.history_window_secs, 300, "5 min");
        ui.selectable_value(&mut app.history_window_secs, 1800, "30 min");
        ui.selectable_value(&mut app.history_window_secs, u64::MAX / 2, "All");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Clear history").clicked() {
                app.history.clear();
                app.history_selected_idx = None;
            }
        });
    });
    ui.label(
        RichText::new("Click anywhere on the timeline chart to inspect the busiest processes at that moment.")
            .size(12.0)
            .color(app.palette.text_secondary),
    );
    ui.add_space(8.0);

    let slice = app.history.slice_recent(app.history_window_secs);
    let cpu_values: Vec<f32> = slice.iter().map(|s| s.cpu_percent).collect();
    let mem_values: Vec<f32> = slice.iter().map(|s| s.mem_percent).collect();

    card_frame(&app.palette).show(ui, |ui| {
        ui.label(RichText::new("CPU History (click to inspect)").strong().color(app.palette.cpu_line));
        if let Some(clicked) = charts::interactive_sparkline(
            ui,
            &cpu_values,
            100.0,
            app.palette.cpu_line,
            124.0,
            app.history_selected_idx,
        ) {
            app.history_selected_idx = Some(clicked);
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Memory History").strong().color(app.palette.mem_line));
        charts::sparkline_smooth(ui, &mem_values, 100.0, app.palette.mem_line, 68.0, 0.0);
    });

    ui.add_space(10.0);

    if let Some(idx) = app.history_selected_idx
        && let Some(sample) = slice.get(idx)
    {
        let age_secs = app
            .snapshot
            .timestamp_secs
            .saturating_sub(sample.timestamp_secs);
        let age_label = if age_secs < 60 {
            format!("{age_secs}s ago")
        } else if age_secs < 3600 {
            format!("{}m {}s ago", age_secs / 60, age_secs % 60)
        } else {
            format!("{}h {}m ago", age_secs / 3600, (age_secs % 3600) / 60)
        };
        card_frame(&app.palette).show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "Snapshot ({age_label})  —  CPU {:.1}%  |  Memory {:.1}%  |  Disk {}  |  Net {}",
                    sample.cpu_percent,
                    sample.mem_percent,
                    format_rate(sample.disk_bps),
                    format_rate(sample.net_bps)
                ))
                .strong(),
            );
            ui.separator();
            let ctx = ui.ctx().clone();
            for p in &sample.top_processes {
                ui.horizontal(|ui| {
                    app.icon_cache.draw_icon(&ctx, ui, &p.name, "", 16.0);
                    ui.add_sized([220.0, 20.0], egui::Label::new(&p.name));
                    ui.add_sized([70.0, 20.0], egui::Label::new(format!("PID {}", p.pid)));
                    ui.add_sized([80.0, 20.0], egui::Label::new(format!("{:.1}% CPU", p.cpu_percent)));
                    ui.label(format_bytes(p.memory_bytes));
                });
            }
        });
    }
}

pub fn render_network(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.heading("Ports & Network Connections");
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.network_search)
                .desired_width(220.0)
                .hint_text("Search port, IP, process..."),
        );
        if ui.button("Refresh").clicked() {
            app.refresh_connections();
        }
    });
    ui.add_space(6.0);

    let q = app.network_search.trim().to_lowercase();
    let filtered: Vec<_> = app
        .connections
        .iter()
        .filter(|c| {
            q.is_empty()
                || c.local_port.to_string().contains(&q)
                || c.remote_port.to_string().contains(&q)
                || c.local_addr.contains(&q)
                || c.remote_addr.contains(&q)
                || c.process_name.to_lowercase().contains(&q)
                || c.protocol.to_lowercase().contains(&q)
        })
        .collect();

    ui.horizontal(|ui| {
        ui.add_sized([60.0, 20.0], egui::Label::new(RichText::new("Proto").strong()));
        ui.add_sized([180.0, 20.0], egui::Label::new(RichText::new("Local Address").strong()));
        ui.add_sized([180.0, 20.0], egui::Label::new(RichText::new("Remote Address").strong()));
        ui.add_sized([110.0, 20.0], egui::Label::new(RichText::new("State").strong()));
        ui.add_sized([70.0, 20.0], egui::Label::new(RichText::new("PID").strong()));
        ui.label(RichText::new("Process").strong());
    });
    ui.separator();

    ScrollArea::vertical().show_rows(ui, 22.0, filtered.len(), |ui, range| {
        for c in &filtered[range] {
            ui.horizontal(|ui| {
                ui.add_sized([60.0, 20.0], egui::Label::new(&c.protocol));
                ui.add_sized([180.0, 20.0], egui::Label::new(format!("{}:{}", c.local_addr, c.local_port)));
                ui.add_sized([180.0, 20.0], egui::Label::new(format!("{}:{}", c.remote_addr, c.remote_port)));
                ui.add_sized([110.0, 20.0], egui::Label::new(&c.state));
                ui.add_sized(
                    [70.0, 20.0],
                    egui::Label::new(c.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())),
                );
                ui.label(&c.process_name);
            });
        }
    });
}

pub fn render_file_locks(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ui.heading("File & Folder Locks");
    ui.label(
        RichText::new("Drag and drop any file or folder into the window, or enter a path below.")
            .color(app.palette.text_secondary),
    );
    ui.add_space(8.0);

    card_frame(&app.palette).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.file_lock_path)
                    .desired_width(420.0)
                    .hint_text("C:\\path\\to\\locked-file.docx"),
            );
            if ui.button("Scan locks").clicked() && !app.file_lock_path.trim().is_empty() {
                let p = PathBuf::from(app.file_lock_path.trim());
                app.scan_file_locks(p);
            }
        });
    });

    if let Some(err) = &app.file_lock_error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).color(app.palette.danger));
    }

    ui.add_space(8.0);
    if app.file_locks.is_empty() {
        ui.label(RichText::new("No locking processes reported for the selected path.").color(app.palette.text_secondary));
    } else {
        let mut kill_pid = None;
        let ctx = ui.ctx().clone();
        ScrollArea::vertical().show(ui, |ui| {
            for lock in &app.file_locks {
                card_frame(&app.palette).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        app.icon_cache.draw_icon(&ctx, ui, &lock.process_name, "", 18.0);
                        ui.label(RichText::new(&lock.process_name).strong());
                        ui.label(format!("PID {}", lock.pid));
                        ui.label(RichText::new(&lock.app_type).color(app.palette.text_secondary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(RichText::new("End process").color(app.palette.danger)).clicked() {
                                kill_pid = Some(lock.pid);
                            }
                        });
                    });
                    ui.label(RichText::new(&lock.path).size(11.5).color(app.palette.text_secondary));
                });
            }
        });
        if let Some(pid) = kill_pid {
            match platform::kill_process(pid) {
                Ok(()) => app.set_status(format!("Ended locking PID {pid}")),
                Err(e) => app.set_status(e),
            }
            if !app.file_lock_path.trim().is_empty() {
                app.scan_file_locks(PathBuf::from(app.file_lock_path.trim()));
            }
        }
    }
}

pub fn render_services(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.heading("Services");
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.services_search)
                .desired_width(220.0)
                .hint_text("Search services..."),
        );
        if ui.button("Refresh").clicked() {
            app.refresh_services();
        }
    });
    ui.add_space(6.0);

    let q = app.services_search.trim().to_lowercase();
    let filtered: Vec<_> = app
        .services
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.display_name.to_lowercase().contains(&q)
        })
        .collect();

    ScrollArea::vertical().show_rows(ui, 22.0, filtered.len(), |ui, range| {
        for s in &filtered[range] {
            ui.horizontal(|ui| {
                ui.add_sized([200.0, 20.0], egui::Label::new(RichText::new(&s.name).strong()));
                let st_color = if s.status == "Running" {
                    app.palette.success
                } else {
                    app.palette.text_secondary
                };
                ui.add_sized([80.0, 20.0], egui::Label::new(RichText::new(&s.status).color(st_color)));
                ui.add_sized([72.0, 20.0], egui::Label::new(RichText::new(&s.startup_type).color(app.palette.text_secondary)));
                ui.add_sized(
                    [60.0, 20.0],
                    egui::Label::new(s.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into())),
                );
                ui.label(&s.display_name);
            });
        }
    });
}

pub fn render_startup(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.heading("Startup Apps");
        if ui.button("Refresh").clicked() {
            app.refresh_startup();
        }
    });
    ui.add_space(6.0);
    if app.startup_apps.is_empty() {
        ui.label(RichText::new("No startup entries detected.").color(app.palette.text_secondary));
    } else {
        let ctx = ui.ctx().clone();
        let mut pending_toggle: Option<(usize, bool)> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for (idx, item) in app.startup_apps.iter().enumerate() {
                card_frame(&app.palette).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        app.icon_cache.draw_icon(&ctx, ui, &item.name, &item.command, 18.0);
                        ui.label(RichText::new(&item.name).strong());
                        let status_color = if item.enabled { app.palette.success } else { app.palette.text_secondary };
                        ui.label(RichText::new(if item.enabled { "Enabled" } else { "Disabled" }).color(status_color));
                        ui.label(RichText::new(&item.location).color(app.palette.text_secondary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let btn_label = if item.enabled { "Disable" } else { "Enable" };
                            let btn_color = if item.enabled {
                                app.palette.danger
                            } else {
                                app.palette.success
                            };
                            if ui
                                .button(RichText::new(btn_label).color(btn_color))
                                .clicked()
                            {
                                pending_toggle = Some((idx, !item.enabled));
                            }
                        });
                    });
                    ui.label(RichText::new(&item.command).size(11.5).color(app.palette.text_secondary));
                });
            }
        });
        if let Some((idx, target_state)) = pending_toggle
            && let Some(entry) = app.startup_apps.get(idx).cloned()
        {
            match platform::set_startup_enabled(&entry, target_state) {
                Ok(()) => {
                    if let Some(item) = app.startup_apps.get_mut(idx) {
                        item.enabled = target_state;
                    }
                    let word = if target_state { "Enabled" } else { "Disabled" };
                    app.set_status(format!("{word} startup app: {}", entry.name));
                }
                Err(err) => app.set_status(err),
            }
        }
    }
}

pub fn render_settings(app: &mut ArgusReplicaApp, ctx: &egui::Context, ui: &mut Ui) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Settings & Rules");
        ui.add_space(8.0);

        card_frame(&app.palette).show(ui, |ui| {
            ui.label(RichText::new("Performance & Appearance").strong().size(15.0));
            ui.add_space(6.0);
            let mut changed = false;

            if ui.checkbox(&mut app.settings.dark_mode, "Dark mode (Windows 11 Fluent)").changed() {
                app.palette = theme::apply_theme(ctx, app.settings.dark_mode);
                changed = true;
            }
            changed |= ui
                .checkbox(&mut app.settings.auto_apply_rules, "Auto-apply saved rules on process start")
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut app.settings.refresh_interval_ms, 500..=5000)
                        .text("Active refresh interval (ms)"),
                )
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut app.settings.background_interval_ms, 2000..=15000)
                        .text("Background / unfocused interval (ms)"),
                )
                .changed();
            if ui
                .add(
                    egui::Slider::new(&mut app.settings.max_history_samples, 300..=7200)
                        .text("Max history samples"),
                )
                .changed()
            {
                app.history.set_max_samples(app.settings.max_history_samples);
                changed = true;
            }

            if changed {
                app.save_settings();
            }
        });

        ui.add_space(10.0);

        card_frame(&app.palette).show(ui, |ui| {
            ui.label(RichText::new("Saved Automatic Rules").strong().size(15.0));
            ui.label(
                RichText::new("Right-click any process in the Processes tab to save Priority or Efficiency Mode rules.")
                    .size(12.0)
                    .color(app.palette.text_secondary),
            );
            ui.add_space(6.0);

            let mut toggle_idx = None;
            let mut remove_idx = None;
            if app.rules.rules().is_empty() {
                ui.label(RichText::new("No rules saved yet.").color(app.palette.text_secondary));
            } else {
                for (i, rule) in app.rules.rules().iter().enumerate() {
                    ui.horizontal(|ui| {
                        let status = if rule.enabled { "ON" } else { "OFF" };
                        if ui.small_button(status).clicked() {
                            toggle_idx = Some(i);
                        }
                        ui.label(RichText::new(&rule.process_name).strong());
                        if let Some(p) = rule.priority {
                            ui.label(format!("Priority: {}", p.label()));
                        }
                        if let Some(eff) = rule.efficiency_mode {
                            ui.label(if eff { "Efficiency: ON" } else { "Efficiency: OFF" });
                        }
                        if ui.small_button(RichText::new("Delete").color(app.palette.danger)).clicked() {
                            remove_idx = Some(i);
                        }
                    });
                }
            }
            if let Some(i) = toggle_idx {
                app.rules.toggle(i);
            }
            if let Some(i) = remove_idx {
                app.rules.remove(i);
            }
        });
    });
}
