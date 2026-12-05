use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};

pub const MAX_HISTORY_ENTRIES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HistoryKind {
    AppStarted,
    TodoCompleted,
    TodoCreated,
    FocusCompleted,
    FocusStarted,
    FocusStopped,
    SettingsChanged,
    ModuleChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub kind: HistoryKind,
    pub at: i64,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HistoryStore {
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn add(
        &mut self,
        kind: HistoryKind,
        at: i64,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.entries.insert(
            0,
            HistoryEntry {
                id: uuid::Uuid::new_v4().to_string(),
                kind,
                at,
                title: title.into(),
                detail: detail.into(),
            },
        );
        self.entries.truncate(MAX_HISTORY_ENTRIES);
    }

    pub fn prune(&mut self, now: i64, retention_days: u32) {
        let cutoff = now.saturating_sub(retention_days.max(1) as i64 * 86_400);
        self.entries.retain(|entry| entry.at >= cutoff);
    }

    pub fn validate_json(value: &serde_json::Value) -> AppResult<()> {
        if !value.is_array() {
            return Err(AppError::invalid("历史记录必须是 JSON array"));
        }
        if value
            .as_array()
            .is_some_and(|items| items.len() > MAX_HISTORY_ENTRIES)
        {
            return Err(AppError::invalid("历史记录超过 1000 条上限"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_newest_first_and_pruned() {
        let now = 2_000_000_000;
        let mut history = HistoryStore::default();
        history.add(HistoryKind::TodoCreated, now - 100, "旧", "");
        history.add(HistoryKind::AppStarted, now, "新", "");
        assert_eq!(history.entries[0].title, "新");
        history.prune(now, 1);
        assert_eq!(history.entries.len(), 2);
        history.prune(now + 86_401, 1);
        assert!(history.entries.is_empty());
    }
}
