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
use egui::{Pos2, Rect, Sense, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct ArgusReplicaApp {
    collector: TelemetryCollector,
    hw_probe: crate::hardware::HardwareProbe,
    hw_info: crate::hardware::HardwareInfo,
    icon_cache: crate::win_icons::AppIconCache,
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

    // Short 60-sample live sparkline rings + cached contiguous slices (zero per-frame alloc)
    cpu_ring: VecDeque<f32>,
    mem_ring: VecDeque<f32>,
    disk_ring: VecDeque<f32>,
    net_ring: VecDeque<f32>,
    cpu_vals: Vec<f32>,
    mem_vals: Vec<f32>,
    disk_vals: Vec<f32>,
    net_vals: Vec<f32>,

    // Zero-clone cached process row indices: (index into self.processes, tree depth)
    cached_rows: Vec<(usize, usize)>,
    rows_dirty: bool,
    last_query: String,
    last_sort: ProcessSort,
    last_sort_desc: bool,
    last_view_mode: ProcessViewMode,

    // Per-process applied flags (pruned every tick to prevent leaks)
    efficiency_flags: HashMap<u32, bool>,
    priority_flags: HashMap<u32, PriorityLevel>,
    rules_applied_pids: HashSet<(u32, u64)>,

    // Navigation & UI state
    active_page: AppPage,
    page_changed_at: Instant,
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
    last_hw_sync: Instant,
    scroll_phase: f32,
    last_status_msg: Option<(String, Instant)>,
    palette: FluentPalette,
    window_hwnd: Option<isize>,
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
        let window_hwnd = crate::win_mica::hwnd_from_frame(cc);
        if let Some(hwnd) = window_hwnd {
            crate::win_mica::apply_mica(hwnd, settings.dark_mode);
            crate::win_mica::start_global_hotkey(hwnd);
        }

        let hw_probe = crate::hardware::HardwareProbe::spawn();
        let hw_info = hw_probe.snapshot();
        let icon_cache = crate::win_icons::AppIconCache::new();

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

        let cpu_vals = cpu_ring.iter().copied().collect();
        let mem_vals = mem_ring.iter().copied().collect();
        let disk_vals = disk_ring.iter().copied().collect();
        let net_vals = net_ring.iter().copied().collect();

        let mut app = Self {
            collector,
            hw_probe,
            hw_info,
            icon_cache,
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
            cpu_vals,
            mem_vals,
            disk_vals,
            net_vals,
            cached_rows: Vec::new(),
            rows_dirty: true,
            last_query: String::new(),
            last_sort: ProcessSort::Cpu,
            last_sort_desc: true,
            last_view_mode: ProcessViewMode::Apps,
            efficiency_flags,
            priority_flags,
            rules_applied_pids: HashSet::new(),
            active_page: AppPage::Processes,
            page_changed_at: Instant::now(),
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
            last_hw_sync: Instant::now(),
            scroll_phase: 0.0,
            last_status_msg: None,
            palette,
            window_hwnd,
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
        self.cpu_vals.clear();
        self.cpu_vals.extend(self.cpu_ring.iter().copied());
        self.mem_vals.clear();
        self.mem_vals.extend(self.mem_ring.iter().copied());
        self.disk_vals.clear();
        self.disk_vals.extend(self.disk_ring.iter().copied());
        self.net_vals.clear();
        self.net_vals.extend(self.net_ring.iter().copied());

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
        self.rows_dirty = true;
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
        self.icon_cache.begin_frame();
        self.handle_dropped_files(ctx);

        // In-app fallback for Alt+A only when the global RegisterHotKey is unavailable.
        if !crate::win_mica::hotkey_registered()
            && ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::A))
            && let Some(hwnd) = self.window_hwnd
        {
            crate::win_mica::toggle_window(hwnd);
        }

        let focused = ctx.input(|i| i.focused);
        let interval_ms = if self.paused || !focused {
            self.settings.background_interval_ms.max(1500)
        } else {
            self.settings.refresh_interval_ms.max(500)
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
        } else if !self.paused && focused && self.active_page == AppPage::Performance {
            // Smooth fluid curve gliding only on the Performance charts page.
            self.scroll_phase = (elapsed.as_secs_f32() / interval.as_secs_f32()).clamp(0.0, 1.0);
        } else {
            self.scroll_phase = 0.0;
        }

        // Sync background hardware probe every 4 seconds (tiny struct clone, zero I/O).
        if self.last_hw_sync.elapsed() >= Duration::from_secs(4) {
            self.hw_info = self.hw_probe.snapshot();
            self.last_hw_sync = Instant::now();
        }

        // Smooth fluid page transition animation (160ms, zero CPU once settled).
        let page_t = (self.page_changed_at.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0);
        if page_t < 1.0 {
            ctx.request_repaint();
        }

        // Low-overhead repaint cadence: smooth ~15fps only on Performance when focused;
        // calm sample-interval sleep everywhere else (slashes CPU from ~17% to ~1-2%).
        if !self.paused && focused && self.active_page == AppPage::Performance {
            ctx.request_repaint_after(Duration::from_millis(66));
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

                    // Smooth fluid hover & selection animation
                    let sel_anim = ctx.animate_bool_with_time(
                        egui::Id::new(("nav_sel", page as u8)),
                        selected,
                        0.14,
                    );
                    let hov_anim = ctx.animate_bool_with_time(
                        egui::Id::new(("nav_hov", page as u8)),
                        hovered && !selected,
                        0.10,
                    );

                    if sel_anim > 0.01 {
                        ui.painter().rect_filled(
                            rect,
                            8.0,
                            self.palette.bg_selected.gamma_multiply(sel_anim),
                        );
                        ui.painter().rect_stroke(
                            rect,
                            8.0,
                            egui::Stroke::new(
                                1.0_f32,
                                self.palette.border_strong.gamma_multiply(sel_anim),
                            ),
                            egui::StrokeKind::Inside,
                        );
                        // Smooth growing Windows 11 / Argus 3px left indicator pill
                        let pill_h = 16.0 * sel_anim;
                        let pill_rect = Rect::from_center_size(
                            Pos2::new(rect.left() + 4.0, rect.center().y),
                            Vec2::new(3.0, pill_h.max(2.0)),
                        );
                        ui.painter().rect_filled(pill_rect, 2.0, self.palette.accent);
                    } else if hov_anim > 0.01 {
                        ui.painter().rect_filled(
                            rect,
                            8.0,
                            self.palette.bg_card_hover.gamma_multiply(hov_anim),
                        );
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
                        ui.add_space(12.0 + 2.0 * sel_anim);
                        icons::draw_nav_icon(ui, page, icon_color, 16.0);
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(page.label()).size(13.0).color(text_color));
                    });

                    if resp.clicked() && self.active_page != page {
                        self.active_page = page;
                        self.page_changed_at = Instant::now();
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
                            if let Some(hwnd) = self.window_hwnd {
                                crate::win_mica::apply_mica(hwnd, self.settings.dark_mode);
                            }
                            self.save_settings();
                        }
                    });
                    ui.separator();
                    let hk_label = if crate::win_mica::hotkey_registered() {
                        "Alt + A: Toggle (Active)"
                    } else {
                        "Alt + A: In-app / In use"
                    };
                    ui.label(
                        egui::RichText::new(format!("{hk_label}\nDrop any file for locks"))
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
                    let temp_part = self
                        .snapshot
                        .cpu_temp_c
                        .or_else(|| {
                            self.hw_info
                                .thermal_sensors
                                .iter()
                                .map(|(_, t)| *t)
                                .reduce(f32::max)
                        })
                        .map(|t| format!("   |   Temp: {t:.1} °C"))
                        .unwrap_or_default();
                    ui.label(
                        egui::RichText::new(format!(
                            "Processes: {}   |   CPU: {:.1}%   |   Memory: {:.1}%{temp_part}   |   Uptime: {}",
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

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.history.save();
        self.rules.save();
        self.save_settings();
    }
}
