use crate::model::{DiskEntry, PriorityLevel, ProcessEntry, SystemSnapshot};
use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{
    Components, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
};

/// Lightweight live system telemetry collector powered by `sysinfo`.
/// Uses targeted `ProcessRefreshKind` so unchanged metadata (exe path, cmd)
/// is never re-allocated or re-read on every tick.
pub struct TelemetryCollector {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    last_tick: Instant,
    tick_count: u64,
    prev_disk_bytes: HashMap<u32, (u64, u64)>,
    refresh_kind: ProcessRefreshKind,
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut sys = System::new();
        let refresh_kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_exe(UpdateKind::OnlyIfNotSet);
        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();
        Self {
            sys,
            disks,
            networks,
            components,
            last_tick: Instant::now(),
            tick_count: 0,
            prev_disk_bytes: HashMap::with_capacity(256),
            refresh_kind,
        }
    }

    /// Collect one fresh system snapshot and process list with minimal allocations.
    pub fn sample(
        &mut self,
        efficiency_flags: &HashMap<u32, bool>,
        priority_flags: &HashMap<u32, PriorityLevel>,
    ) -> (SystemSnapshot, Vec<ProcessEntry>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64().max(0.1);
        self.last_tick = now;
        let refresh_slow = self.tick_count % 3 == 0;
        self.tick_count = self.tick_count.wrapping_add(1);

        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, self.refresh_kind);
        self.networks.refresh(false);
        if refresh_slow {
            self.disks.refresh(false);
            self.components.refresh(false);
        }

        let cpus = self.sys.cpus();
        let per_core_cpu: Vec<f32> = cpus.iter().map(|c| c.cpu_usage()).collect();
        let total_cpu_percent = self.sys.global_cpu_usage();
        let cpu_freq_mhz = cpus.iter().map(|c| c.frequency()).max().unwrap_or(0);
        let cpu_brand = cpus
            .first()
            .map(|c| c.brand().to_string())
            .unwrap_or_else(|| "CPU".to_string());

        let cpu_temp_c = self
            .components
            .iter()
            .filter(|c| {
                let l = c.label().to_lowercase();
                l.contains("cpu")
                    || l.contains("package")
                    || l.contains("tctl")
                    || l.contains("core")
            })
            .filter_map(|c| c.temperature())
            .reduce(f32::max)
            .or_else(|| {
                self.components
                    .iter()
                    .filter_map(|c| c.temperature())
                    .reduce(f32::max)
            });

        let mut net_rx_bps = 0u64;
        let mut net_tx_bps = 0u64;
        for (_, data) in &self.networks {
            net_rx_bps = net_rx_bps.saturating_add((data.received() as f64 / dt) as u64);
            net_tx_bps = net_tx_bps.saturating_add((data.transmitted() as f64 / dt) as u64);
        }

        let mut total_disk_read_bps = 0u64;
        let mut total_disk_write_bps = 0u64;
        let proc_len = self.sys.processes().len();
        let mut processes = Vec::with_capacity(proc_len);
        let sys_procs = self.sys.processes();

        let core_count = cpus.len().max(1) as f32;
        for (pid, proc_info) in sys_procs {
            let raw_pid = pid.as_u32();
            let usage = proc_info.disk_usage();
            let entry = self
                .prev_disk_bytes
                .entry(raw_pid)
                .or_insert((usage.total_read_bytes, usage.total_written_bytes));
            let r_bps = (usage.total_read_bytes.saturating_sub(entry.0) as f64 / dt) as u64;
            let w_bps = (usage.total_written_bytes.saturating_sub(entry.1) as f64 / dt) as u64;
            *entry = (usage.total_read_bytes, usage.total_written_bytes);
            total_disk_read_bps = total_disk_read_bps.saturating_add(r_bps);
            total_disk_write_bps = total_disk_write_bps.saturating_add(w_bps);

            let status = match proc_info.status() {
                sysinfo::ProcessStatus::Run => "Run",
                sysinfo::ProcessStatus::Sleep => "Sleep",
                sysinfo::ProcessStatus::Idle => "Idle",
                sysinfo::ProcessStatus::Zombie => "Zombie",
                sysinfo::ProcessStatus::Stop => "Stop",
                sysinfo::ProcessStatus::Dead => "Dead",
                _ => "Active",
            };

            processes.push(ProcessEntry {
                pid: raw_pid,
                parent_pid: proc_info.parent().map(|p| p.as_u32()),
                name: proc_info.name().to_string_lossy().to_string(),
                exe_path: proc_info
                    .exe()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                cpu_percent: (proc_info.cpu_usage() / core_count).clamp(0.0, 100.0),
                memory_bytes: proc_info.memory(),
                disk_read_bps: r_bps,
                disk_write_bps: w_bps,
                status: status.to_string(),
                efficiency_mode: efficiency_flags.get(&raw_pid).copied().unwrap_or(false),
                priority: priority_flags
                    .get(&raw_pid)
                    .copied()
                    .unwrap_or(PriorityLevel::Normal),
                start_time_secs: proc_info.start_time(),
            });
        }
        // Prune dead PIDs in-place (zero HashMap reallocation per tick).
        if refresh_slow {
            self.prev_disk_bytes
                .retain(|pid, _| sys_procs.contains_key(&sysinfo::Pid::from_u32(*pid)));
        }

        let disks = self
            .disks
            .iter()
            .map(|d| DiskEntry {
                name: d.name().to_string_lossy().to_string(),
                mount_point: d.mount_point().to_string_lossy().to_string(),
                file_system: d.file_system().to_string_lossy().to_string(),
                used_bytes: d.total_space().saturating_sub(d.available_space()),
                total_bytes: d.total_space(),
                is_removable: d.is_removable(),
            })
            .collect();

        let timestamp_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let snapshot = SystemSnapshot {
            timestamp_secs,
            total_cpu_percent,
            per_core_cpu,
            cpu_freq_mhz,
            cpu_brand,
            cpu_temp_c,
            cpu_power_w: None,
            gpu_percent: None,
            gpu_name: None,
            mem_used_bytes: self.sys.used_memory(),
            mem_total_bytes: self.sys.total_memory(),
            swap_used_bytes: self.sys.used_swap(),
            swap_total_bytes: self.sys.total_swap(),
            disk_read_bps: total_disk_read_bps,
            disk_write_bps: total_disk_write_bps,
            net_rx_bps,
            net_tx_bps,
            uptime_secs: System::uptime(),
            process_count: processes.len(),
            thread_note: "Live".to_string(),
            disks,
        };

        (snapshot, processes)
    }
}
