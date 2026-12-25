use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Active navigation page in the Windows 11-style sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppPage {
    #[default]
    Processes,
    Performance,
    History,
    Network,
    FileLocks,
    Services,
    Startup,
    Settings,
}

impl AppPage {
    pub const ALL: [Self; 8] = [
        Self::Processes,
        Self::Performance,
        Self::History,
        Self::Network,
        Self::FileLocks,
        Self::Services,
        Self::Startup,
        Self::Settings,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Processes => "Processes",
            Self::Performance => "Performance",
            Self::History => "History",
            Self::Network => "Ports & Network",
            Self::FileLocks => "File Locks",
            Self::Services => "Services",
            Self::Startup => "Startup Apps",
            Self::Settings => "Settings",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Processes => "▤",
            Self::Performance => "∿",
            Self::History => "◷",
            Self::Network => "⇄",
            Self::FileLocks => "🔒",
            Self::Services => "⚙",
            Self::Startup => "▷",
            Self::Settings => "☰",
        }
    }
}

/// Process table display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessViewMode {
    #[default]
    Apps,
    Flat,
    Tree,
}

/// Sort column for the process table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessSort {
    Name,
    Pid,
    #[default]
    Cpu,
    Memory,
    Disk,
    Status,
}

/// Windows-compatible scheduling priority levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PriorityLevel {
    Idle,
    BelowNormal,
    #[default]
    Normal,
    AboveNormal,
    High,
}

impl PriorityLevel {
    pub const ALL: [Self; 5] = [
        Self::Idle,
        Self::BelowNormal,
        Self::Normal,
        Self::AboveNormal,
        Self::High,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Low (Idle)",
            Self::BelowNormal => "Below normal",
            Self::Normal => "Normal",
            Self::AboveNormal => "Above normal",
            Self::High => "High",
        }
    }
}

/// Snapshot of a single running process.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub exe_path: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub status: String,
    pub efficiency_mode: bool,
    pub priority: PriorityLevel,
    pub start_time_secs: u64,
}

impl ProcessEntry {
    pub fn total_disk_bps(&self) -> u64 {
        self.disk_read_bps.saturating_add(self.disk_write_bps)
    }
}

/// Compact process record stored in historical snapshots.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryProcess {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

/// System-wide metrics captured on a single sample tick.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemSnapshot {
    pub timestamp_secs: u64,
    pub total_cpu_percent: f32,
    pub per_core_cpu: Vec<f32>,
    pub cpu_freq_mhz: u64,
    pub cpu_brand: String,
    pub cpu_temp_c: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub gpu_percent: Option<f32>,
    pub gpu_name: Option<String>,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
    pub uptime_secs: u64,
    pub process_count: usize,
    pub thread_note: String,
    pub disks: Vec<DiskEntry>,
}

impl SystemSnapshot {
    pub fn mem_percent(&self) -> f32 {
        if self.mem_total_bytes == 0 {
            0.0
        } else {
            (self.mem_used_bytes as f64 / self.mem_total_bytes as f64 * 100.0) as f32
        }
    }
}

/// Physical/mounted disk usage summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskEntry {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub is_removable: bool,
}

/// Historical sample record for the History timeline view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySample {
    pub timestamp_secs: u64,
    pub cpu_percent: f32,
    pub mem_percent: f32,
    pub disk_bps: u64,
    pub net_bps: u64,
    pub gpu_percent: Option<f32>,
    pub top_processes: Vec<HistoryProcess>,
}

/// Active TCP or UDP port/connection entry.
#[derive(Debug, Clone)]
pub struct ConnectionEntry {
    pub protocol: String,
    pub local_addr: String,
    pub local_port: u16,
    pub remote_addr: String,
    pub remote_port: u16,
    pub state: String,
    pub pid: Option<u32>,
    pub process_name: String,
}

/// Process holding a lock/handle on a queried file or folder.
#[derive(Debug, Clone)]
pub struct FileLockEntry {
    pub pid: u32,
    pub process_name: String,
    pub app_type: String,
    pub path: String,
}

/// Windows service (or systemd unit on Linux fallback) entry.
#[derive(Debug, Clone)]
pub struct ServiceEntry {
    pub name: String,
    pub display_name: String,
    pub status: String,
    pub startup_type: String,
    pub pid: Option<u32>,
}

/// Startup item entry.
#[derive(Debug, Clone)]
pub struct StartupEntry {
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
}

/// Persistent rule auto-applied whenever a matching process name is observed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRule {
    pub process_name: String,
    pub priority: Option<PriorityLevel>,
    pub efficiency_mode: Option<bool>,
    pub enabled: bool,
}

/// User preferences persisted to disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub refresh_interval_ms: u64,
    pub background_interval_ms: u64,
    pub dark_mode: bool,
    pub max_history_samples: usize,
    pub confirm_end_task: bool,
    pub auto_apply_rules: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            refresh_interval_ms: 1000,
            background_interval_ms: 5000,
            dark_mode: true,
            max_history_samples: 1800, // 30 minutes at 1s active cadence, longer when idle
            confirm_end_task: true,
            auto_apply_rules: true,
        }
    }
}

/// Format bytes cleanly as binary units (B, KB, MB, GB, TB).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Format throughput bytes/second cleanly.
pub fn format_rate(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

/// Format elapsed seconds as `DD:HH:MM:SS` or `HH:MM:SS`.
pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    let rem = secs % 60;
    if days > 0 {
        format!("{days}:{hours:02}:{mins:02}:{rem:02}")
    } else {
        format!("{hours:02}:{mins:02}:{rem:02}")
    }
}

/// Collect a PID and all of its descendant PIDs for "End process tree".
pub fn collect_process_tree_pids(root_pid: u32, processes: &[ProcessEntry]) -> Vec<u32> {
    let mut visited = BTreeSet::new();
    let mut stack = vec![root_pid];
    while let Some(current) = stack.pop() {
        if visited.insert(current) {
            for proc in processes {
                if proc.parent_pid == Some(current) && !visited.contains(&proc.pid) {
                    stack.push(proc.pid);
                }
            }
        }
    }
    // Reverse order so children are terminated before the parent.
    let mut ordered: Vec<u32> = visited.into_iter().collect();
    ordered.sort_unstable_by_key(|&pid| if pid == root_pid { u32::MAX } else { pid });
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_uptime() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_uptime(3661), "01:01:01");
        assert_eq!(format_uptime(90061), "1:01:01:01");
    }

    #[test]
    fn collects_tree_with_root_last() {
        let make = |pid, ppid| ProcessEntry {
            pid,
            parent_pid: ppid,
            name: format!("p{pid}"),
            exe_path: String::new(),
            cpu_percent: 0.0,
            memory_bytes: 0,
            disk_read_bps: 0,
            disk_write_bps: 0,
            status: "Running".into(),
            efficiency_mode: false,
            priority: PriorityLevel::Normal,
            start_time_secs: 0,
        };
        let list = vec![
            make(10, Some(1)),
            make(20, Some(10)),
            make(30, Some(20)),
            make(40, Some(99)),
        ];
        let tree = collect_process_tree_pids(10, &list);
        assert_eq!(tree, vec![20, 30, 10]);
    }
}
