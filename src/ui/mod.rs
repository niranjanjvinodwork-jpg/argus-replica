mod charts;
mod icons;
mod views;

use crate::collector::TelemetryCollector;
use crate::history::HistoryStore;
use crate::model::{
    AppPage, AppSettings, ConnectionEntry, FileLockEntry, PriorityLevel, ProcessEntry,
    ProcessSort, ProcessViewMode, ServiceEntry, StartupEntry, SystemSnapshot,
};
use crate::platform;
use crate::rules::RuleStore;
use crate::theme::{self, FluentPalette};
use egui::{Color32, Pos2, Rect, Sense, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct ArgusReplicaApp {
    collector: TelemetryCollector,
    history: HistoryStore,
    rules: RuleStore,
    settings: AppSettings,
    settings_path: Option<PathBuf>,

    // Embedded Argus brand logo texture
    logo_texture: Option<TextureHandle>,

    // Live state
    snapshot: SystemSnapshot,
    processes: Vec<ProcessEntry>,
    connections: Vec<ConnectionEntry>,
    services: Vec<ServiceEntry>,
    startup_apps: Vec<StartupEntry>,
    file_locks: Vec<FileLockEntry>,

    // Short 60-sample live sparkline rings
    cpu_ring: VecDeque<f32>,
    mem_ring: VecDeque<f32>,
    disk_ring: VecDeque<f32>,
    net_ring: VecDeque<f32>,

    // Per-process applied flags (pruned every tick to prevent leaks)
    efficiency_flags: HashMap<u32, bool>,
    priority_flags: HashMap<u32, PriorityLevel>,
    rules_applied_pids: HashSet<(u32, u64)>,

    // Navigation & UI state
    active_page: AppPage,
    process_view_mode: ProcessViewMode,
    process_search: String,
    process_sort: ProcessSort,
    sort_desc: bool,
    selected_pid: Option<u32>,

    network_search: String,
    services_search: String,
    file_lock_path: String,
    file_lock_error: Option<String>,

    history_window_secs: u64,
    history_selected_idx: Option<usize>,

    paused: bool,
    last_sample: Instant,
    scroll_phase: f32,
    last_status_msg: Option<(String, Instant)>,
    palette: FluentPalette,
}

fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    Some(ctx.load_texture("argus_logo", color_image, egui::TextureOptions::LINEAR))
}

impl ArgusReplicaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let base_dir = dirs::data_local_dir().map(|d| d.join("ArgusReplica"));
        let settings_path = base_dir.as_ref().map(|d| d.join("settings.json"));
        let history_path = base_dir.as_ref().map(|d| d.join("history.json"));
        let rules_path = base_dir.as_ref().map(|d| d.join("rules.json"));

        let settings = settings_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default();

        let palette = theme::apply_theme(&cc.egui_ctx, settings.dark_mode);
        let logo_texture = load_logo_texture(&cc.egui_ctx);

        let mut collector = TelemetryCollector::new();
        let efficiency_flags = HashMap::new();
        let priority_flags = HashMap::new();
        let (snapshot, processes) = collector.sample(&efficiency_flags, &priority_flags);

        let mut history = HistoryStore::new(settings.max_history_samples, history_path);
        history.record(&snapshot, &processes);
        let rules = RuleStore::new(rules_path);

        let mut cpu_ring = VecDeque::with_capacity(60);
        let mut mem_ring = VecDeque::with_capacity(60);
        let mut disk_ring = VecDeque::with_capacity(60);
        let mut net_ring = VecDeque::with_capacity(60);
        cpu_ring.push_back(snapshot.total_cpu_percent);
        mem_ring.push_back(snapshot.mem_percent());
        disk_ring.push_back((snapshot.disk_read_bps + snapshot.disk_write_bps) as f32 / 1024.0);
        net_ring.push_back((snapshot.net_rx_bps + snapshot.net_tx_bps) as f32 / 1024.0);

        let mut app = Self {
            collector,
            history,
            rules,
            settings,
            settings_path,
            logo_texture,
            snapshot,
            processes,
            connections: Vec::new(),
            services: Vec::new(),
            startup_apps: Vec::new(),
            file_locks: Vec::new(),
            cpu_ring,
            mem_ring,
            disk_ring,
            net_ring,
            efficiency_flags,
            priority_flags,
            rules_applied_pids: HashSet::new(),
            active_page: AppPage::Processes,
            process_view_mode: ProcessViewMode::Apps,
            process_search: String::new(),
            process_sort: ProcessSort::Cpu,
            sort_desc: true,
            selected_pid: None,
            network_search: String::new(),
            services_search: String::new(),
            file_lock_path: String::new(),
            file_lock_error: None,
            history_window_secs: 300,
            history_selected_idx: None,
            paused: false,
            last_sample: Instant::now(),
            scroll_phase: 0.0,
            last_status_msg: None,
            palette,
        };
        app.refresh_connections();
        app
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.last_status_msg = Some((msg.into(), Instant::now()));
    }

    fn save_settings(&self) {
        if let Some(path) = &self.settings_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&self.settings) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    fn sample_now(&mut self) {
        let (snap, procs) = self
            .collector
            .sample(&self.efficiency_flags, &self.priority_flags);
        self.history.record(&snap, &procs);

        Self::push_ring(&mut self.cpu_ring, snap.total_cpu_percent);
        Self::push_ring(&mut self.mem_ring, snap.mem_percent());
        Self::push_ring(
            &mut self.disk_ring,
            snap.disk_read_bps.saturating_add(snap.disk_write_bps) as f32 / 1024.0,
        );
        Self::push_ring(
            &mut self.net_ring,
            snap.net_rx_bps.saturating_add(snap.net_tx_bps) as f32 / 1024.0,
        );

        if self.settings.auto_apply_rules {
            for p in &procs {
                let key = (p.pid, p.start_time_secs);
                if self.rules_applied_pids.contains(&key) {
                    continue;
                }
                if let Some(rule) = self.rules.match_for(&p.name) {
                    if let Some(prio) = rule.priority
                        && platform::set_priority(p.pid, prio).is_ok()
                    {
                        self.priority_flags.insert(p.pid, prio);
                    }
                    if let Some(eff) = rule.efficiency_mode
                        && platform::set_efficiency_mode(p.pid, eff).is_ok()
                    {
                        self.efficiency_flags.insert(p.pid, eff);
                    }
                    self.rules_applied_pids.insert(key);
                }
            }
        }

        let live_pids: HashSet<u32> = procs.iter().map(|p| p.pid).collect();
        let live_keys: HashSet<(u32, u64)> =
            procs.iter().map(|p| (p.pid, p.start_time_secs)).collect();
        self.efficiency_flags.retain(|pid, _| live_pids.contains(pid));
        self.priority_flags.retain(|pid, _| live_pids.contains(pid));
        self.rules_applied_pids.retain(|k| live_keys.contains(k));

        self.snapshot = snap;
        self.processes = procs;
        self.last_sample = Instant::now();
    }

    fn push_ring(ring: &mut VecDeque<f32>, val: f32) {
        if ring.len() >= 60 {
            ring.pop_front();
        }
        ring.push_back(val);
    }

    pub fn refresh_connections(&mut self) {
        self.connections = platform::list_connections(&self.processes);
    }

    pub fn refresh_services(&mut self) {
        self.services = platform::list_services();
    }

    pub fn refresh_startup(&mut self) {
        self.startup_apps = platform::list_startup_apps();
    }

    pub fn scan_file_locks(&mut self, path: PathBuf) {
        self.file_lock_path = path.display().to_string();
        match platform::find_file_locks(&path, &self.processes) {
            Ok(list) => {
                self.file_lock_error = None;
                let count = list.len();
                self.file_locks = list;
                self.set_status(format!("Found {count} locking process(es)"));
            }
            Err(err) => {
                self.file_locks.clear();
                self.file_lock_error = Some(err);
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(first) = dropped.into_iter().next() {
            self.active_page = AppPage::FileLocks;
            self.scan_file_locks(first);
        }
    }
}

impl eframe::App for ArgusReplicaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_dropped_files(ctx);

        let focused = ctx.input(|i| i.focused);
        let interval_ms = if self.paused || !focused {
            self.settings.background_interval_ms.max(1000)
        } else {
            self.settings.refresh_interval_ms.max(250)
        };
        let interval = Duration::from_millis(interval_ms);
        let elapsed = self.last_sample.elapsed();
        if elapsed >= interval {
            if !self.paused {
                self.sample_now();
                if self.active_page == AppPage::Network {
                    self.refresh_connections();
                }
            } else {
                self.last_sample = Instant::now();
            }
            self.scroll_phase = 0.0;
        } else if !self.paused && focused && matches!(self.active_page, AppPage::Processes | AppPage::Performance) {
            // Smooth fluid curve gliding between sample ticks (only when focused!).
            self.scroll_phase = (elapsed.as_secs_f32() / interval.as_secs_f32()).clamp(0.0, 1.0);
        }

        // Smooth 30 fps repaint only when focused on live chart pages; deep sleep otherwise.
        if !self.paused && focused && matches!(self.active_page, AppPage::Processes | AppPage::Performance) {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(interval);
        }

        // Left Windows 11-style navigation rail with Argus logo & crisp vector icons
        egui::SidePanel::left("nav_sidebar")
            .exact_width(184.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(self.palette.bg_sidebar).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_texture {
                        ui.image((tex.id(), Vec2::splat(22.0)));
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Argus")
                                .strong()
                                .size(15.5)
                                .color(self.palette.text_primary),
                        );
                        ui.label(
                            egui::RichText::new("Task Manager")
                                .size(10.5)
                                .color(self.palette.text_secondary),
                        );
                    });
                });
                ui.add_space(12.0);

                for page in AppPage::ALL {
                    let selected = self.active_page == page;
                    let width = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
                    let hovered = resp.hovered();

                    // Smooth hover/select background fill
                    let bg = if selected {
                        self.palette.bg_selected
                    } else if hovered {
                        self.palette.bg_card_hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, 6.0, bg);
                    }

                    // Crisp Windows 11 / Argus 3px left indicator pill on active tab
                    if selected {
                        let pill_rect = Rect::from_center_size(
                            Pos2::new(rect.left() + 3.0, rect.center().y),
                            Vec2::new(3.0, 16.0),
                        );
                        ui.painter().rect_filled(pill_rect, 2.0, self.palette.accent);
                    }

                    let icon_color = if selected {
                        self.palette.accent
                    } else {
                        self.palette.text_secondary
                    };
                    let text_color = if selected {
                        self.palette.text_primary
                    } else {
                        self.palette.text_secondary
                    };

                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    child.horizontal_centered(|ui| {
                        ui.add_space(12.0);
                        icons::draw_nav_icon(ui, page, icon_color, 16.0);
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(page.label()).size(13.0).color(text_color));
                    });

                    if resp.clicked() {
                        self.active_page = page;
                        match page {
                            AppPage::Network => self.refresh_connections(),
                            AppPage::Services if self.services.is_empty() => {
                                self.refresh_services()
                            }
                            AppPage::Startup if self.startup_apps.is_empty() => {
                                self.refresh_startup()
                            }
                            _ => {}
                        }
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let (pr, presp) = ui.allocate_exact_size(Vec2::new(78.0, 26.0), Sense::click());
                        ui.painter().rect_filled(
                            pr,
                            5.0,
                            if presp.hovered() {
                                self.palette.bg_card_hover
                            } else {
                                self.palette.bg_card
                            },
                        );
                        let mut pc = ui.new_child(egui::UiBuilder::new().max_rect(pr));
                        pc.centered_and_justified(|ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                icons::draw_play_pause(ui, self.paused, self.palette.text_primary);
                                ui.label(
                                    egui::RichText::new(if self.paused { "Resume" } else { "Pause" })
                                        .size(11.5),
                                );
                            });
                        });
                        if presp.clicked() {
                            self.paused = !self.paused;
                        }

                        let (tr, tresp) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
                        ui.painter().rect_filled(
                            tr,
                            5.0,
                            if tresp.hovered() {
                                self.palette.bg_card_hover
                            } else {
                                self.palette.bg_card
                            },
                        );
                        let mut tc = ui.new_child(egui::UiBuilder::new().max_rect(tr));
                        tc.centered_and_justified(|ui| {
                            icons::draw_theme_icon(ui, self.settings.dark_mode, self.palette.text_primary);
                        });
                        if tresp.clicked() {
                            self.settings.dark_mode = !self.settings.dark_mode;
                            self.palette = theme::apply_theme(ctx, self.settings.dark_mode);
                            self.save_settings();
                        }
                    });
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Drop any file here\nto check locks")
                            .size(11.0)
                            .color(self.palette.text_secondary),
                    );
                });
            });

        // Bottom live status bar
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(26.0)
            .frame(
                egui::Frame::new()
                    .fill(self.palette.bg_sidebar)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Processes: {}   |   CPU: {:.1}%   |   Memory: {:.1}%   |   Uptime: {}",
                            self.snapshot.process_count,
                            self.snapshot.total_cpu_percent,
                            self.snapshot.mem_percent(),
                            crate::model::format_uptime(self.snapshot.uptime_secs)
                        ))
                        .size(11.5)
                        .color(self.palette.text_secondary),
                    );
                    if let Some((msg, at)) = &self.last_status_msg
                        && at.elapsed() < Duration::from_secs(6)
                    {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(msg)
                                    .size(11.5)
                                    .color(self.palette.accent),
                            );
                        });
                    }
                });
            });

        // Main page canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette.bg_canvas).inner_margin(12.0))
            .show(ctx, |ui| match self.active_page {
                AppPage::Processes => views::render_processes(self, ui),
                AppPage::Performance => views::render_performance(self, ui),
                AppPage::History => views::render_history(self, ui),
                AppPage::Network => views::render_network(self, ui),
                AppPage::FileLocks => views::render_file_locks(self, ui),
                AppPage::Services => views::render_services(self, ui),
                AppPage::Startup => views::render_startup(self, ui),
                AppPage::Settings => views::render_settings(self, ctx, ui),
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.history.save();
        self.rules.save();
        self.save_settings();
    }
}
