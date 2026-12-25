use crate::model::{PriorityLevel, ProcessRule};
use std::path::PathBuf;

/// Stores and persists automatic Priority & Efficiency Mode rules.
pub struct RuleStore {
    rules: Vec<ProcessRule>,
    storage_path: Option<PathBuf>,
}

impl RuleStore {
    pub fn new(storage_path: Option<PathBuf>) -> Self {
        let mut store = Self {
            rules: Vec::new(),
            storage_path,
        };
        store.load();
        store
    }

    pub fn rules(&self) -> &[ProcessRule] {
        &self.rules
    }

    /// Inserts or updates a rule for `process_name` (case-insensitive match).
    pub fn upsert(&mut self, process_name: String, priority: Option<PriorityLevel>, efficiency_mode: Option<bool>) {
        if let Some(existing) = self
            .rules
            .iter_mut()
            .find(|r| r.process_name.eq_ignore_ascii_case(&process_name))
        {
            if priority.is_some() {
                existing.priority = priority;
            }
            if efficiency_mode.is_some() {
                existing.efficiency_mode = efficiency_mode;
            }
            existing.enabled = true;
        } else {
            self.rules.push(ProcessRule {
                process_name,
                priority,
                efficiency_mode,
                enabled: true,
            });
        }
        self.save();
    }

    pub fn toggle(&mut self, index: usize) {
        if let Some(rule) = self.rules.get_mut(index) {
            rule.enabled = !rule.enabled;
            self.save();
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.rules.len() {
            self.rules.remove(index);
            self.save();
        }
    }

    pub fn match_for(&self, process_name: &str) -> Option<&ProcessRule> {
        self.rules
            .iter()
            .find(|r| r.enabled && r.process_name.eq_ignore_ascii_case(process_name))
    }

    pub fn save(&self) {
        let Some(path) = &self.storage_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.rules) {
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
        if let Ok(loaded) = serde_json::from_str::<Vec<ProcessRule>>(&raw) {
            self.rules = loaded;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upserts_and_matches_case_insensitively() {
        let mut store = RuleStore::new(None);
        store.upsert("Code.exe".into(), Some(PriorityLevel::BelowNormal), None);
        store.upsert("code.exe".into(), None, Some(true));
        assert_eq!(store.rules().len(), 1);
        let rule = store.match_for("CODE.EXE").unwrap();
        assert_eq!(rule.priority, Some(PriorityLevel::BelowNormal));
        assert_eq!(rule.efficiency_mode, Some(true));
    }
}
