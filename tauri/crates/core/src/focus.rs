use crate::error::{AppError, AppResult};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FocusMode {
    #[default]
    Focus,
    ShortBreak,
    LongBreak,
}

impl FocusMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "专注",
            Self::ShortBreak => "短休息",
            Self::LongBreak => "长休息",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FocusStatus {
    #[default]
    Running,
    Paused,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusSession {
    pub id: String,
    pub mode: FocusMode,
    pub status: FocusStatus,
    pub started_at: i64,
    pub last_accounted_at: i64,
    pub planned_seconds: u64,
    pub credited_seconds: u64,
    #[serde(default)]
    pub completion_recorded: bool,
}

impl FocusSession {
    pub fn remaining_seconds(&self, now: i64) -> u64 {
        let live = if self.status == FocusStatus::Running {
            (now - self.last_accounted_at).max(0) as u64
        } else {
            0
        };
        self.planned_seconds
            .saturating_sub(self.credited_seconds.saturating_add(live))
    }

    pub fn progress_percent(&self, now: i64) -> u8 {
        if self.planned_seconds == 0 {
            return 100;
        }
        let elapsed =
            self.credited_seconds
                .saturating_add(if self.status == FocusStatus::Running {
                    (now - self.last_accounted_at).max(0) as u64
                } else {
                    0
                });
        ((elapsed.min(self.planned_seconds) * 100) / self.planned_seconds) as u8
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FocusState {
    pub current: Option<FocusSession>,
    pub completed_focus_sessions: u64,
    pub completed_break_sessions: u64,
    pub focus_seconds_by_day: BTreeMap<String, u64>,
}

impl FocusState {
    pub fn start(&mut self, mode: FocusMode, minutes: u32, now: i64) -> AppResult<FocusSession> {
        if self.current.is_some() {
            return Err(AppError::new(
                "focus_active",
                "已有进行中的计时，请先停止或完成当前计时",
            ));
        }
        if !(1..=180).contains(&minutes) {
            return Err(AppError::invalid("计时时长必须在 1 到 180 分钟之间"));
        }
        let session = FocusSession {
            id: uuid::Uuid::new_v4().to_string(),
            mode,
            status: FocusStatus::Running,
            started_at: now,
            last_accounted_at: now,
            planned_seconds: minutes as u64 * 60,
            credited_seconds: 0,
            completion_recorded: false,
        };
        self.current = Some(session.clone());
        Ok(session)
    }

    /// Account time exactly once.  Running time is split at local midnight so a
    /// session started yesterday contributes to both days correctly.
    pub fn refresh(&mut self, now: i64) -> bool {
        let Some(session) = self.current.as_mut() else {
            return false;
        };
        if session.status != FocusStatus::Running {
            return false;
        }
        let start = session.last_accounted_at;
        let elapsed = now.saturating_sub(start) as u64;
        let seconds = elapsed.min(
            session
                .planned_seconds
                .saturating_sub(session.credited_seconds),
        );
        if seconds > 0 {
            let portions = split_seconds_by_local_day(start, start + seconds as i64);
            for (day, amount) in portions {
                *self.focus_seconds_by_day.entry(day).or_default() += amount;
            }
            session.credited_seconds = session.credited_seconds.saturating_add(seconds);
        }
        session.last_accounted_at = session.last_accounted_at.max(now);
        if session.credited_seconds >= session.planned_seconds {
            session.status = FocusStatus::Completed;
            session.credited_seconds = session.planned_seconds;
            if session.mode == FocusMode::Focus {
                self.completed_focus_sessions = self.completed_focus_sessions.saturating_add(1);
            } else {
                self.completed_break_sessions = self.completed_break_sessions.saturating_add(1);
            }
            return true;
        }
        false
    }

    pub fn pause(&mut self, now: i64) -> AppResult<FocusSession> {
        self.refresh(now);
        let session = self
            .current
            .as_mut()
            .ok_or_else(|| AppError::not_found("没有进行中的计时"))?;
        if session.status == FocusStatus::Paused {
            return Ok(session.clone());
        }
        if session.status == FocusStatus::Completed {
            return Ok(session.clone());
        }
        session.status = FocusStatus::Paused;
        session.last_accounted_at = now;
        Ok(session.clone())
    }

    pub fn resume(&mut self, now: i64) -> AppResult<FocusSession> {
        let session = self
            .current
            .as_mut()
            .ok_or_else(|| AppError::not_found("没有进行中的计时"))?;
        match session.status {
            FocusStatus::Running => return Ok(session.clone()),
            FocusStatus::Completed => {
                return Err(AppError::new("focus_completed", "计时已经完成"));
            }
            FocusStatus::Paused => {}
        }
        session.status = FocusStatus::Running;
        session.last_accounted_at = now;
        Ok(session.clone())
    }

    pub fn stop(&mut self, now: i64) -> AppResult<()> {
        self.refresh(now);
        if self.current.is_none() {
            return Err(AppError::not_found("没有进行中的计时"));
        }
        self.current = None;
        Ok(())
    }

    pub fn dismiss_completed(&mut self) {
        if self
            .current
            .as_ref()
            .is_some_and(|session| session.status == FocusStatus::Completed)
        {
            self.current = None;
        }
    }

    pub fn seconds_for_date(&self, date: &str) -> u64 {
        self.focus_seconds_by_day.get(date).copied().unwrap_or(0)
    }

    pub fn today_seconds(&self, now: i64) -> u64 {
        self.seconds_for_date(
            &Local
                .timestamp_opt(now, 0)
                .single()
                .unwrap()
                .date_naive()
                .to_string(),
        )
    }
}

/// Split a half-open timestamp range at local calendar midnights.  This helper
/// is timezone-generic to make DST/midnight behavior testable without changing
/// the process timezone.
fn split_seconds_by_day<Tz>(start: i64, end: i64, timezone: &Tz) -> BTreeMap<String, u64>
where
    Tz: TimeZone,
    Tz::Offset: std::fmt::Debug,
{
    let mut result = BTreeMap::new();
    let mut cursor = start;
    while cursor < end {
        let local = timezone.from_utc_datetime(
            &chrono::DateTime::<chrono::Utc>::from_timestamp(cursor, 0)
                .unwrap()
                .naive_utc(),
        );
        let date = local.date_naive();
        let next_midnight = date
            .succ_opt()
            .and_then(|next| next.and_hms_opt(0, 0, 0))
            .and_then(|naive| timezone.from_local_datetime(&naive).single())
            .map(|datetime| datetime.timestamp())
            .unwrap_or(end);
        let boundary = next_midnight.min(end);
        if boundary <= cursor {
            // Defensive fallback for a pathological timezone transition.
            *result.entry(date.to_string()).or_default() += (end - cursor) as u64;
            break;
        }
        *result.entry(date.to_string()).or_default() += (boundary - cursor) as u64;
        cursor = boundary;
    }
    result
}

fn split_seconds_by_local_day(start: i64, end: i64) -> BTreeMap<String, u64> {
    split_seconds_by_day(start, end, &Local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};

    #[test]
    fn pause_resume_does_not_double_count() {
        let start = 1_700_000_000;
        let mut state = FocusState::default();
        state.start(FocusMode::Focus, 1, start).unwrap();
        state.refresh(start + 10);
        state.pause(start + 10).unwrap();
        state.pause(start + 10).unwrap();
        state.refresh(start + 100);
        state.resume(start + 100).unwrap();
        state.refresh(start + 115);
        assert_eq!(state.current.as_ref().unwrap().credited_seconds, 25);
    }

    #[test]
    fn completion_is_counted_once() {
        let start = 1_700_000_000;
        let mut state = FocusState::default();
        state.start(FocusMode::Focus, 1, start).unwrap();
        assert!(state.refresh(start + 60));
        assert!(!state.refresh(start + 120));
        assert_eq!(state.completed_focus_sessions, 1);
        assert_eq!(state.current.unwrap().status, FocusStatus::Completed);
    }

    #[test]
    fn midnight_split_assigns_each_second_to_local_day() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let start = Utc
            .with_ymd_and_hms(2026, 1, 2, 23, 59, 30)
            .single()
            .unwrap()
            .timestamp();
        let portions = split_seconds_by_day(start, start + 60, &tz);
        assert_eq!(portions.get("2026-01-02"), Some(&30));
        assert_eq!(portions.get("2026-01-03"), Some(&30));
        assert_eq!(portions.values().sum::<u64>(), 60);
    }

    #[test]
    fn fixed_offset_helpers_compile_for_midnight_test() {
        let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(date.to_string(), "2026-01-01");
    }
}
