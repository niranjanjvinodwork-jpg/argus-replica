use crate::model::{HistoryProcess, HistorySample, ProcessEntry, SystemSnapshot};
use std::collections::VecDeque;
use std::path::PathBuf;

/// Rolling in-memory history buffer with optional JSON persistence.
pub struct HistoryStore {
    samples: VecDeque<HistorySample>,
    max_samples: usize,
    storage_path: Option<PathBuf>,
    dirty_ticks: usize,
}

impl HistoryStore {
    pub fn new(max_samples: usize, storage_path: Option<PathBuf>) -> Self {
        let mut store = Self {
            samples: VecDeque::with_capacity(max_samples.min(1800)),
            max_samples: max_samples.max(60),
            storage_path,
            dirty_ticks: 0,
        };
        store.load();
        store
    }

    pub fn set_max_samples(&mut self, max_samples: usize) {
        self.max_samples = max_samples.max(60);
        while self.samples.len() > self.max_samples {
            self.samples.pop_front();
        }
    }

    pub fn record(&mut self, snapshot: &SystemSnapshot, processes: &[ProcessEntry]) {
        // Keep top 8 busiest processes by CPU + memory to keep RAM/disk usage tiny.
        let mut top: Vec<&ProcessEntry> = processes.iter().collect();
        top.sort_unstable_by(|a, b| {
            b.cpu_percent
                .total_cmp(&a.cpu_percent)
                .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
        });
        let top_processes = top
            .into_iter()
            .take(8)
            .map(|p| HistoryProcess {
                pid: p.pid,
                name: p.name.clone(),
                cpu_percent: p.cpu_percent,
                memory_bytes: p.memory_bytes,
            })
            .collect();

        let sample = HistorySample {
            timestamp_secs: snapshot.timestamp_secs,
            cpu_percent: snapshot.total_cpu_percent,
            mem_percent: snapshot.mem_percent(),
            disk_bps: snapshot.disk_read_bps.saturating_add(snapshot.disk_write_bps),
            net_bps: snapshot.net_rx_bps.saturating_add(snapshot.net_tx_bps),
            gpu_percent: snapshot.gpu_percent,
            top_processes,
        };

        if self.samples.len() >= self.max_samples {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        self.dirty_ticks += 1;

        // Flush to disk only every 30 samples to minimize disk writes and CPU load.
        if self.dirty_ticks >= 30 {
            self.save();
        }
    }

    #[cfg(test)]
    pub fn samples(&self) -> &VecDeque<HistorySample> {
        &self.samples
    }

    /// Returns samples within the last `window_secs` relative to the newest sample.
    pub fn slice_recent(&self, window_secs: u64) -> Vec<&HistorySample> {
        let Some(latest) = self.samples.back() else {
            return Vec::new();
        };
        let cutoff = latest.timestamp_secs.saturating_sub(window_secs);
        self.samples
            .iter()
            .filter(|s| s.timestamp_secs >= cutoff)
            .collect()
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.dirty_ticks = 0;
        self.save();
    }

    pub fn save(&mut self) {
        self.dirty_ticks = 0;
        let Some(path) = &self.storage_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&self.samples) {
            let _ = std::fs::write(path, json);
        }
    }

    fn load(&mut self) {
        let Some(path) = &self.storage_path else {
            return;
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return;
        };
        if let Ok(loaded) = serde_json::from_str::<Vec<HistorySample>>(&raw) {
            let start = loaded.len().saturating_sub(self.max_samples);
            self.samples = loaded.into_iter().skip(start).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PriorityLevel;

    #[test]
    fn bounds_history_and_tracks_busiest_processes() {
        let mut store = HistoryStore::new(60, None);
        let snap = SystemSnapshot {
            timestamp_secs: 100,
            total_cpu_percent: 42.5,
            mem_used_bytes: 512,
            mem_total_bytes: 1024,
            ..Default::default()
        };
        let procs = vec![
            ProcessEntry {
                pid: 1,
                parent_pid: None,
                name: "idle".into(),
                exe_path: String::new(),
                cpu_percent: 1.0,
                memory_bytes: 100,
                disk_read_bps: 0,
                disk_write_bps: 0,
                status: "Running".into(),
                efficiency_mode: false,
                priority: PriorityLevel::Normal,
                start_time_secs: 0,
            },
            ProcessEntry {
                pid: 2,
                parent_pid: None,
                name: "busy".into(),
                exe_path: String::new(),
                cpu_percent: 38.0,
                memory_bytes: 200,
                disk_read_bps: 0,
                disk_write_bps: 0,
                status: "Running".into(),
                efficiency_mode: false,
                priority: PriorityLevel::Normal,
                start_time_secs: 0,
            },
        ];
        store.record(&snap, &procs);
        assert_eq!(store.samples().len(), 1);
        assert_eq!(store.samples()[0].top_processes[0].name, "busy");
        assert_eq!(store.slice_recent(30).len(), 1);
    }
}
