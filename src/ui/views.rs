use crate::model::{
    PriorityLevel, ProcessEntry, ProcessSort, ProcessViewMode, format_bytes, format_rate,
    format_uptime,
};
use crate::platform;
use crate::theme::{self, card_frame};
use crate::ui::ArgusReplicaApp;
use crate::ui::charts;
use egui::{Color32, RichText, ScrollArea, Ui};
use std::collections::HashMap;
use std::path::PathBuf;

pub fn render_processes(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    // Top mini-chart summary strip (CPU, Memory, Disk, Network)
    ui.columns(4, |cols| {
        let cpu_vals: Vec<f32> = app.cpu_ring.iter().copied().collect();
        let mem_vals: Vec<f32> = app.mem_ring.iter().copied().collect();
        let disk_vals: Vec<f32> = app.disk_ring.iter().copied().collect();
        let net_vals: Vec<f32> = app.net_ring.iter().copied().collect();

        card_frame(&app.palette).show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("CPU").strong().color(app.palette.cpu_line));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.1}%", app.snapshot.total_cpu_percent)).strong(),
                    );
                });
            });
            charts::sparkline(ui, &cpu_vals, 100.0, app.palette.cpu_line, 36.0);
        });

        card_frame(&app.palette).show(&mut cols[1], |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Memory").strong().color(app.palette.mem_line));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.0}%", app.snapshot.mem_percent())).strong());
                });
            });
            charts::sparkline(ui, &mem_vals, 100.0, app.palette.mem_line, 36.0);
        });

        card_frame(&app.palette).show(&mut cols[2], |ui| {
            let total = app
                .snapshot
                .disk_read_bps
                .saturating_add(app.snapshot.disk_write_bps);
            let max_d = disk_vals.iter().copied().fold(64.0f32, f32::max);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Disk").strong().color(app.palette.disk_line));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format_rate(total)).size(12.0));
                });
            });
            charts::sparkline(ui, &disk_vals, max_d, app.palette.disk_line, 36.0);
        });

        card_frame(&app.palette).show(&mut cols[3], |ui| {
            let total = app
                .snapshot
                .net_rx_bps
                .saturating_add(app.snapshot.net_tx_bps);
            let max_n = net_vals.iter().copied().fold(64.0f32, f32::max);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Network")
                        .strong()
                        .color(app.palette.net_line),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format_rate(total)).size(12.0));
                });
            });
            charts::sparkline(ui, &net_vals, max_n, app.palette.net_line, 36.0);
        });
    });

    ui.add_space(10.0);

    // Toolbar: view mode, search, and end task actions
    ui.horizontal(|ui| {
        ui.selectable_value(&mut app.process_view_mode, ProcessViewMode::Apps, "Apps");
        ui.selectable_value(&mut app.process_view_mode, ProcessViewMode::Flat, "List");
        ui.selectable_value(
            &mut app.process_view_mode,
            ProcessViewMode::Tree,
            "Process Tree",
        );

        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.process_search)
                .desired_width(220.0)
                .hint_text("Search name or PID..."),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(pid) = app.selected_pid {
                if ui
                    .button(RichText::new("End tree").color(app.palette.danger))
                    .clicked()
                {
                    let res = platform::kill_process_tree(pid, &app.processes);
                    match res {
                        Ok(n) => app.set_status(format!("Ended {n} process(es) in tree of {pid}")),
                        Err(e) => app.set_status(e),
                    }
                    app.sample_now();
                }
                if ui
                    .button(RichText::new("End task").color(app.palette.danger))
                    .clicked()
                {
                    match platform::kill_process(pid) {
                        Ok(()) => app.set_status(format!("Ended PID {pid}")),
                        Err(e) => app.set_status(e),
                    }
                    app.sample_now();
                }
            }
        });
    });

    ui.add_space(6.0);

    // Build filtered + sorted display list
    let query = app.process_search.trim().to_lowercase();
    let mut rows: Vec<(ProcessEntry, usize)> = match app.process_view_mode {
        ProcessViewMode::Apps | ProcessViewMode::Flat => {
            let mut filtered: Vec<ProcessEntry> = app
                .processes
                .iter()
                .filter(|p| {
                    query.is_empty()
                        || p.name.to_lowercase().contains(&query)
                        || p.pid.to_string().contains(&query)
                })
                .cloned()
                .collect();
            if app.process_view_mode == ProcessViewMode::Apps {
                // Keep foreground/active or matching processes near the top with same sorting.
                sort_processes(&mut filtered, app.process_sort, app.sort_desc);
            } else {
                sort_processes(&mut filtered, app.process_sort, app.sort_desc);
            }
            filtered.into_iter().map(|p| (p, 0)).collect()
        }
        ProcessViewMode::Tree => build_tree_rows(&app.processes, &query),
    };

    // Header row
    ui.horizontal(|ui| {
        sort_header(
            ui,
            "Name",
            240.0,
            ProcessSort::Name,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
        sort_header(
            ui,
            "PID",
            66.0,
            ProcessSort::Pid,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
        sort_header(
            ui,
            "CPU",
            74.0,
            ProcessSort::Cpu,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
        sort_header(
            ui,
            "Memory",
            96.0,
            ProcessSort::Memory,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
        sort_header(
            ui,
            "Disk",
            96.0,
            ProcessSort::Disk,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
        sort_header(
            ui,
            "Status",
            120.0,
            ProcessSort::Status,
            &mut app.process_sort,
            &mut app.sort_desc,
        );
    });
    ui.separator();

    let mut pending_action: Option<RowAction> = None;

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, 24.0, rows.len(), |ui, range| {
            for (proc, depth) in rows.drain(range) {
                let selected = app.selected_pid == Some(proc.pid);
                let indent = "  ".repeat(depth.min(8));
                let badge = if proc.efficiency_mode { " 🍃" } else { "" };
                let label_text = format!("{indent}{}{badge}", proc.name);

                let row_resp = ui.horizontal(|ui| {
                    let resp = ui.add_sized(
                        [240.0, 22.0],
                        egui::SelectableLabel::new(selected, label_text),
                    );
                    ui.add_sized([66.0, 22.0], egui::Label::new(proc.pid.to_string()));
                    let cpu_color = if proc.cpu_percent > 25.0 {
                        app.palette.warning
                    } else {
                        app.palette.text_primary
                    };
                    ui.add_sized(
                        [74.0, 22.0],
                        egui::Label::new(
                            RichText::new(format!("{:.1}%", proc.cpu_percent)).color(cpu_color),
                        ),
                    );
                    ui.add_sized(
                        [96.0, 22.0],
                        egui::Label::new(format_bytes(proc.memory_bytes)),
                    );
                    ui.add_sized(
                        [96.0, 22.0],
                        egui::Label::new(format_rate(proc.total_disk_bps())),
                    );
                    ui.add_sized([120.0, 22.0], egui::Label::new(proc.status.clone()));
                    resp
                });

                let resp = row_resp.inner;
                if resp.clicked() {
                    app.selected_pid = Some(proc.pid);
                }

                resp.context_menu(|ui| {
                    ui.label(RichText::new(format!("{} (PID {})", proc.name, proc.pid)).strong());
                    ui.separator();
                    if ui.button("End task").clicked() {
                        pending_action = Some(RowAction::Kill(proc.pid));
                        ui.close_menu();
                    }
                    if ui.button("End process tree").clicked() {
                        pending_action = Some(RowAction::KillTree(proc.pid));
                        ui.close_menu();
                    }
                    ui.separator();
                    let next_eff = !proc.efficiency_mode;
                    let eff_label = if proc.efficiency_mode {
                        "Disable Efficiency mode"
                    } else {
                        "Enable Efficiency mode"
                    };
                    if ui.button(eff_label).clicked() {
                        pending_action = Some(RowAction::Efficiency(
                            proc.pid,
                            proc.name.clone(),
                            next_eff,
                            false,
                        ));
                        ui.close_menu();
                    }
                    if ui.button(format!("{eff_label} + Save rule")).clicked() {
                        pending_action = Some(RowAction::Efficiency(
                            proc.pid,
                            proc.name.clone(),
                            next_eff,
                            true,
                        ));
                        ui.close_menu();
                    }
                    ui.menu_button("Set priority", |ui| {
                        for level in PriorityLevel::ALL {
                            let active = proc.priority == level;
                            if ui.selectable_label(active, level.label()).clicked() {
                                pending_action = Some(RowAction::Priority(
                                    proc.pid,
                                    proc.name.clone(),
                                    level,
                                    false,
                                ));
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        for level in PriorityLevel::ALL {
                            if ui
                                .button(format!("{} (Save rule)", level.label()))
                                .clicked()
                            {
                                pending_action = Some(RowAction::Priority(
                                    proc.pid,
                                    proc.name.clone(),
                                    level,
                                    true,
                                ));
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

fn sort_header(
    ui: &mut Ui,
    label: &str,
    width: f32,
    col: ProcessSort,
    current: &mut ProcessSort,
    desc: &mut bool,
) {
    let arrow = if *current == col {
        if *desc { " ▼" } else { " ▲" }
    } else {
        ""
    };
    if ui
        .add_sized(
            [width, 22.0],
            egui::Button::new(format!("{label}{arrow}")).frame(false),
        )
        .clicked()
    {
        if *current == col {
            *desc = !*desc;
        } else {
            *current = col;
            *desc = !matches!(col, ProcessSort::Name | ProcessSort::Pid);
        }
    }
}

fn sort_processes(list: &mut [ProcessEntry], sort: ProcessSort, desc: bool) {
    list.sort_unstable_by(|a, b| {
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
}

fn build_tree_rows(processes: &[ProcessEntry], query: &str) -> Vec<(ProcessEntry, usize)> {
    let mut children: HashMap<u32, Vec<&ProcessEntry>> = HashMap::new();
    let by_pid: HashMap<u32, &ProcessEntry> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut roots = Vec::new();
    for p in processes {
        if let Some(ppid) = p.parent_pid
            && by_pid.contains_key(&ppid)
            && ppid != p.pid
        {
            children.entry(ppid).or_default().push(p);
            continue;
        }
        roots.push(p);
    }
    roots.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));

    let mut out = Vec::new();
    let mut visited = std::collections::HashSet::with_capacity(processes.len());
    fn visit<'a>(
        node: &'a ProcessEntry,
        depth: usize,
        children: &HashMap<u32, Vec<&'a ProcessEntry>>,
        visited: &mut std::collections::HashSet<u32>,
        out: &mut Vec<(ProcessEntry, usize)>,
        query: &str,
    ) {
        if !visited.insert(node.pid) {
            return;
        }
        if query.is_empty()
            || node.name.to_lowercase().contains(query)
            || node.pid.to_string().contains(query)
        {
            out.push((node.clone(), depth));
        }
        if let Some(list) = children.get(&node.pid) {
            for child in list {
                visit(child, depth + 1, children, visited, out, query);
            }
        }
    }
    for root in roots {
        visit(root, 0, &children, &mut visited, &mut out, query);
    }
    out
}

pub fn render_performance(app: &mut ArgusReplicaApp, ui: &mut Ui) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Performance");
        ui.add_space(6.0);

        // CPU Card
        card_frame(&app.palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("CPU").strong().size(18.0).color(app.palette.cpu_line));
                ui.label(RichText::new(&app.snapshot.cpu_brand).color(app.palette.text_secondary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{:.1}%", app.snapshot.total_cpu_percent)).strong().size(20.0));
                });
            });
            let cpu_vals: Vec<f32> = app.cpu_ring.iter().copied().collect();
            charts::sparkline(ui, &cpu_vals, 100.0, app.palette.cpu_line, 110.0);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Speed: {:.2} GHz", app.snapshot.cpu_freq_mhz as f64 / 1000.0));
                ui.separator();
                ui.label(format!("Cores: {}", app.snapshot.per_core_cpu.len()));
                ui.separator();
                ui.label(format!("Processes: {}", app.snapshot.process_count));
                ui.separator();
                ui.label(format!("Uptime: {}", format_uptime(app.snapshot.uptime_secs)));
                if let Some(temp) = app.snapshot.cpu_temp_c {
                    ui.separator();
                    ui.label(RichText::new(format!("Temp: {temp:.1} °C")).color(app.palette.warning));
                }
                if let Some(power) = app.snapshot.cpu_power_w {
                    ui.separator();
                    ui.label(format!("Power: {power:.1} W"));
                }
            });

            if !app.snapshot.per_core_cpu.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new("Logical cores").size(12.0).color(app.palette.text_secondary));
                ui.horizontal_wrapped(|ui| {
                    for (idx, &pct) in app.snapshot.per_core_cpu.iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("C{idx}: {pct:.0}%")).size(11.0));
                            ui.add(egui::ProgressBar::new((pct / 100.0).clamp(0.0, 1.0)).desired_width(64.0));
                        });
                    }
                });
            }
        });

        ui.add_space(10.0);

        ui.columns(2, |cols| {
            // Memory Card
            card_frame(&app.palette).show(&mut cols[0], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Memory").strong().size(16.0).color(app.palette.mem_line));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} / {} ({:.1}%)",
                                format_bytes(app.snapshot.mem_used_bytes),
                                format_bytes(app.snapshot.mem_total_bytes),
                                app.snapshot.mem_percent()
                            ))
                            .strong(),
                        );
                    });
                });
                let mem_vals: Vec<f32> = app.mem_ring.iter().copied().collect();
                charts::sparkline(ui, &mem_vals, 100.0, app.palette.mem_line, 86.0);
                ui.label(
                    RichText::new(format!(
                        "Swap / Pagefile: {} / {}",
                        format_bytes(app.snapshot.swap_used_bytes),
                        format_bytes(app.snapshot.swap_total_bytes)
                    ))
                    .size(12.0)
                    .color(app.palette.text_secondary),
                );
            });

            // Network Card
            card_frame(&app.palette).show(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Network").strong().size(16.0).color(app.palette.net_line));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            format!(
                                "↓ {}   ↑ {}",
                                format_rate(app.snapshot.net_rx_bps),
                                format_rate(app.snapshot.net_tx_bps)
                            ),
                        );
                    });
                });
                let net_vals: Vec<f32> = app.net_ring.iter().copied().collect();
                let max_n = net_vals.iter().copied().fold(64.0f32, f32::max);
                charts::sparkline(ui, &net_vals, max_n, app.palette.net_line, 86.0);
                ui.label(
                    RichText::new("Live aggregate receive + transmit rate")
                        .size(12.0)
                        .color(app.palette.text_secondary),
                );
            });
        });

        ui.add_space(10.0);

        // Disks Card
        card_frame(&app.palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Disks").strong().size(16.0).color(app.palette.disk_line));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "Read: {}   Write: {}",
                        format_rate(app.snapshot.disk_read_bps),
                        format_rate(app.snapshot.disk_write_bps)
                    ));
                });
            });
            let disk_vals: Vec<f32> = app.disk_ring.iter().copied().collect();
            let max_d = disk_vals.iter().copied().fold(64.0f32, f32::max);
            charts::sparkline(ui, &disk_vals, max_d, app.palette.disk_line, 72.0);
            ui.add_space(6.0);
            for disk in &app.snapshot.disks {
                let frac = if disk.total_bytes == 0 {
                    0.0
                } else {
                    disk.used_bytes as f32 / disk.total_bytes as f32
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{} ({})", disk.mount_point, disk.file_system));
                    ui.add(egui::ProgressBar::new(frac).desired_width(180.0));
                    ui.label(format!(
                        "{} / {}",
                        format_bytes(disk.used_bytes),
                        format_bytes(disk.total_bytes)
                    ));
                });
            }
        });

        ui.add_space(10.0);

        // GPU Card
        card_frame(&app.palette).show(ui, |ui| {
            ui.label(RichText::new("GPU & Hardware Sensors").strong().size(16.0).color(app.palette.gpu_line));
            if let Some(pct) = app.snapshot.gpu_percent {
                ui.label(format!("Utilization: {pct:.1}%"));
            } else {
                ui.label(
                    RichText::new("GPU telemetry activates automatically when vendor DXGI/NVML/ADL counters are available on Windows.")
                        .size(12.0)
                        .color(app.palette.text_secondary),
                );
            }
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Clear history").clicked() {
                app.history.clear();
                app.history_selected_idx = None;
            }
        });
    });
    ui.label(
        RichText::new(
            "Click anywhere on the timeline chart to inspect the busiest processes at that moment.",
        )
        .size(12.0)
        .color(app.palette.text_secondary),
    );
    ui.add_space(8.0);

    let slice = app.history.slice_recent(app.history_window_secs);
    let cpu_values: Vec<f32> = slice.iter().map(|s| s.cpu_percent).collect();
    let mem_values: Vec<f32> = slice.iter().map(|s| s.mem_percent).collect();

    card_frame(&app.palette).show(ui, |ui| {
        ui.label(
            RichText::new("CPU History (click to inspect)")
                .strong()
                .color(app.palette.cpu_line),
        );
        if let Some(clicked) = charts::interactive_sparkline(
            ui,
            &cpu_values,
            100.0,
            app.palette.cpu_line,
            120.0,
            app.history_selected_idx,
        ) {
            app.history_selected_idx = Some(clicked);
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new("Memory History")
                .strong()
                .color(app.palette.mem_line),
        );
        charts::sparkline(ui, &mem_values, 100.0, app.palette.mem_line, 64.0);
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
                for p in &sample.top_processes {
                    ui.horizontal(|ui| {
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
        if ui.button("↻ Refresh").clicked() {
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
        ui.add_sized(
            [60.0, 20.0],
            egui::Label::new(RichText::new("Proto").strong()),
        );
        ui.add_sized(
            [180.0, 20.0],
            egui::Label::new(RichText::new("Local Address").strong()),
        );
        ui.add_sized(
            [180.0, 20.0],
            egui::Label::new(RichText::new("Remote Address").strong()),
        );
        ui.add_sized(
            [110.0, 20.0],
            egui::Label::new(RichText::new("State").strong()),
        );
        ui.add_sized(
            [70.0, 20.0],
            egui::Label::new(RichText::new("PID").strong()),
        );
        ui.label(RichText::new("Process").strong());
    });
    ui.separator();

    ScrollArea::vertical().show_rows(ui, 22.0, filtered.len(), |ui, range| {
        for c in &filtered[range] {
            ui.horizontal(|ui| {
                ui.add_sized([60.0, 20.0], egui::Label::new(&c.protocol));
                ui.add_sized(
                    [180.0, 20.0],
                    egui::Label::new(format!("{}:{}", c.local_addr, c.local_port)),
                );
                ui.add_sized(
                    [180.0, 20.0],
                    egui::Label::new(format!("{}:{}", c.remote_addr, c.remote_port)),
                );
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
        ui.label(
            RichText::new("No locking processes reported for the selected path.")
                .color(app.palette.text_secondary),
        );
    } else {
        let mut kill_pid = None;
        ScrollArea::vertical().show(ui, |ui| {
            for lock in &app.file_locks {
                card_frame(&app.palette).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&lock.process_name).strong());
                        ui.label(format!("PID {}", lock.pid));
                        ui.label(RichText::new(&lock.app_type).color(app.palette.text_secondary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(RichText::new("End process").color(app.palette.danger))
                                .clicked()
                            {
                                kill_pid = Some(lock.pid);
                            }
                        });
                    });
                    ui.label(
                        RichText::new(&lock.path)
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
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
        if ui.button("↻ Refresh").clicked() {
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
                ui.add_sized(
                    [200.0, 20.0],
                    egui::Label::new(RichText::new(&s.name).strong()),
                );
                let st_color = if s.status == "Running" {
                    app.palette.success
                } else {
                    app.palette.text_secondary
                };
                ui.add_sized(
                    [80.0, 20.0],
                    egui::Label::new(RichText::new(&s.status).color(st_color)),
                );
                ui.add_sized(
                    [72.0, 20.0],
                    egui::Label::new(
                        RichText::new(&s.startup_type).color(app.palette.text_secondary),
                    ),
                );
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
        if ui.button("↻ Refresh").clicked() {
            app.refresh_startup();
        }
    });
    ui.add_space(6.0);
    if app.startup_apps.is_empty() {
        ui.label(RichText::new("No startup entries detected.").color(app.palette.text_secondary));
    } else {
        ScrollArea::vertical().show(ui, |ui| {
            for item in &app.startup_apps {
                card_frame(&app.palette).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&item.name).strong());
                        let status_color = if item.enabled {
                            app.palette.success
                        } else {
                            app.palette.text_secondary
                        };
                        ui.label(
                            RichText::new(if item.enabled { "Enabled" } else { "Disabled" })
                                .color(status_color),
                        );
                        ui.label(RichText::new(&item.location).color(app.palette.text_secondary));
                    });
                    ui.label(
                        RichText::new(&item.command)
                            .size(11.5)
                            .color(app.palette.text_secondary),
                    );
                });
            }
        });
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
                        let status = if rule.enabled { "●" } else { "○" };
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

        ui.add_space(10.0);
        ui.label(
            RichText::new("Clean-room Rust implementation — MIT License — zero code copied from Ray-lea/Argus.")
                .size(11.5)
                .color(Color32::GRAY),
        );
    });
}
