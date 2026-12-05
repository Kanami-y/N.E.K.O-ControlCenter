use crate::error::{AppError, AppResult};
use crate::settings::Priority;
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

pub const MAX_TODO_ITEMS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub notes: String,
    pub due_at: Option<i64>,
    pub priority: Priority,
    pub completed: bool,
    pub completed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Default for TodoItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            notes: String::new(),
            due_at: None,
            priority: Priority::Normal,
            completed: false,
            completed_at: None,
            created_at: 0,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TodoStore {
    pub schema_version: u32,
    pub items: Vec<TodoItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CreateTodoInput {
    pub title: String,
    pub notes: String,
    pub due_at: Option<i64>,
    pub priority: Priority,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TodoPatch {
    pub title: Option<String>,
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_due_at")]
    pub due_at: Option<Option<i64>>,
    pub priority: Option<Priority>,
    pub completed: Option<bool>,
}

impl TodoStore {
    pub fn create(&mut self, input: CreateTodoInput, now: i64) -> AppResult<TodoItem> {
        validate_title(&input.title)?;
        validate_notes(&input.notes)?;
        validate_due_at(input.due_at)?;
        if self.items.len() >= MAX_TODO_ITEMS {
            return Err(AppError::new(
                "todo_limit_reached",
                "待办数量已达 4096 条上限，请先清理已完成的待办",
            ));
        }
        let item = TodoItem {
            id: uuid::Uuid::new_v4().to_string(),
            title: input.title.trim().into(),
            notes: input.notes.trim().into(),
            due_at: input.due_at,
            priority: input.priority,
            completed: false,
            completed_at: None,
            created_at: now,
            updated_at: now,
        };
        self.items.push(item.clone());
        Ok(item)
    }

    pub fn update(&mut self, id: &str, patch: TodoPatch, now: i64) -> AppResult<TodoItem> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| AppError::not_found("待办不存在"))?;
        if let Some(title) = patch.title {
            validate_title(&title)?;
            item.title = title.trim().into();
        }
        if let Some(notes) = patch.notes {
            validate_notes(&notes)?;
            item.notes = notes.trim().into();
        }
        if let Some(due_at) = patch.due_at {
            validate_due_at(due_at)?;
            item.due_at = due_at;
        }
        if let Some(priority) = patch.priority {
            item.priority = priority;
        }
        if let Some(completed) = patch.completed {
            if item.completed != completed {
                item.completed = completed;
                item.completed_at = completed.then_some(now);
            }
        }
        item.updated_at = now;
        Ok(item.clone())
    }

    pub fn toggle(&mut self, id: &str, now: i64) -> AppResult<TodoItem> {
        let completed = self
            .items
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| AppError::not_found("待办不存在"))?
            .completed;
        self.update(
            id,
            TodoPatch {
                completed: Some(!completed),
                ..TodoPatch::default()
            },
            now,
        )
    }

    pub fn remove(&mut self, id: &str) -> AppResult<TodoItem> {
        let index = self
            .items
            .iter()
            .position(|item| item.id == id)
            .ok_or_else(|| AppError::not_found("待办不存在"))?;
        Ok(self.items.remove(index))
    }

    pub fn due_on_local_date(&self, date: &str) -> Vec<&TodoItem> {
        self.items
            .iter()
            .filter(|item| {
                item.due_at.is_some_and(|timestamp| {
                    Local
                        .timestamp_millis_opt(timestamp)
                        .single()
                        .is_some_and(|date_time| date_time.date_naive().to_string() == date)
                })
            })
            .collect()
    }
}

fn deserialize_due_at<'de, D>(deserializer: D) -> Result<Option<Option<i64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<i64>::deserialize(deserializer).map(Some)
}

pub fn validate_title(title: &str) -> AppResult<()> {
    let length = title.trim().chars().count();
    if !(1..=256).contains(&length) {
        Err(AppError::invalid("待办标题必须为 1 到 256 个字符"))
    } else {
        Ok(())
    }
}

pub fn validate_notes(notes: &str) -> AppResult<()> {
    if notes.chars().count() > 4096 {
        Err(AppError::invalid("待办备注不能超过 4096 个字符"))
    } else {
        Ok(())
    }
}

pub fn validate_due_at(due_at: Option<i64>) -> AppResult<()> {
    if let Some(timestamp) = due_at {
        if !(0..=4_102_444_800_000).contains(&timestamp) {
            return Err(AppError::invalid("到期时间必须在 1970 到 2100 年之间"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_crud_and_toggle_are_typed() {
        let mut store = TodoStore {
            schema_version: 1,
            ..TodoStore::default()
        };
        let item = store
            .create(
                CreateTodoInput {
                    title: "  写跨平台测试  ".into(),
                    ..CreateTodoInput::default()
                },
                1000,
            )
            .unwrap();
        assert_eq!(item.title, "写跨平台测试");
        let done = store.toggle(&item.id, 2000).unwrap();
        assert!(done.completed);
        assert_eq!(done.completed_at, Some(2000));
        store.remove(&item.id).unwrap();
        assert!(store.items.is_empty());
    }

    #[test]
    fn local_midnight_filter_uses_calendar_date() {
        let local = Local::now();
        let yesterday = (local.date_naive() - chrono::Duration::days(1))
            .and_hms_opt(23, 59, 0)
            .unwrap();
        let timestamp = Local
            .from_local_datetime(&yesterday)
            .single()
            .unwrap()
            .timestamp_millis();
        let mut store = TodoStore::default();
        store
            .create(
                CreateTodoInput {
                    title: "昨天".into(),
                    due_at: Some(timestamp),
                    ..CreateTodoInput::default()
                },
                1,
            )
            .unwrap();
        assert_eq!(
            store.due_on_local_date(&yesterday.date().to_string()).len(),
            1
        );
        assert!(store
            .due_on_local_date(&local.date_naive().to_string())
            .is_empty());
    }

    #[test]
    fn rejects_empty_title_and_out_of_range_due_date() {
        let mut store = TodoStore::default();
        assert!(store
            .create(
                CreateTodoInput {
                    title: " ".into(),
                    ..CreateTodoInput::default()
                },
                1,
            )
            .is_err());
        assert!(validate_due_at(Some(-1)).is_err());
    }

    #[test]
    fn todo_count_is_bounded() {
        let mut store = TodoStore::default();
        for index in 0..MAX_TODO_ITEMS {
            store
                .create(
                    CreateTodoInput {
                        title: format!("待办 {index}"),
                        ..CreateTodoInput::default()
                    },
                    1,
                )
                .unwrap();
        }
        assert!(store
            .create(
                CreateTodoInput {
                    title: "超出上限".into(),
                    ..CreateTodoInput::default()
                },
                1,
            )
            .is_err());
    }

    #[test]
    fn due_date_can_be_cleared_without_confusing_missing_patch() {
        let mut store = TodoStore::default();
        let item = store
            .create(
                CreateTodoInput {
                    title: "带到期时间".into(),
                    due_at: Some(1_700_000_000_000),
                    ..CreateTodoInput::default()
                },
                1,
            )
            .unwrap();
        let missing: TodoPatch = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(store.update(&item.id, missing, 2).unwrap().due_at.is_some());
        let clear: TodoPatch = serde_json::from_value(serde_json::json!({"due_at": null})).unwrap();
        assert!(store.update(&item.id, clear, 3).unwrap().due_at.is_none());
    }
}
