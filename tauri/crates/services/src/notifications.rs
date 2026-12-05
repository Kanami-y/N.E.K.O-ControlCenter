//! 通知规则与平台监听接口。本 crate 不实现也不宣称实现操作系统通知捕获。
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationRule {
    pub enabled: bool,
    /// 空列表表示不按应用过滤。
    pub app_whitelist: Vec<String>,
    /// 黑名单优先于白名单。
    pub app_blacklist: Vec<String>,
    pub paused_until: Option<DateTime<Utc>>,
    pub dedupe_window_seconds: u64,
}

impl Default for NotificationRule {
    fn default() -> Self {
        Self {
            enabled: true,
            app_whitelist: vec![],
            app_blacklist: vec![],
            paused_until: None,
            dedupe_window_seconds: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformNotification {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Deliver,
    FilteredApp,
    Paused,
    Disabled,
    Duplicate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDecision {
    pub decision: Decision,
    pub reason: String,
}

/// 由操作系统适配层实现（如 Windows XML 事件订阅）。未接入时不得伪装已捕获。
pub trait PlatformNotificationListener: Send + Sync {
    fn start(&mut self) -> Result<(), String>;
    fn poll(&mut self) -> Result<Vec<PlatformNotification>, String>;
    fn stop(&mut self) -> Result<(), String>;
}

/// 默认未接入实现，明确报告不支持。
pub struct UnsupportedNotificationListener;
impl PlatformNotificationListener for UnsupportedNotificationListener {
    fn start(&mut self) -> Result<(), String> {
        Err("当前平台尚未接入操作系统通知监听".into())
    }
    fn poll(&mut self) -> Result<Vec<PlatformNotification>, String> {
        Err("当前平台尚未接入操作系统通知监听".into())
    }
    fn stop(&mut self) -> Result<(), String> {
        Ok(())
    }
}

pub struct NotificationEngine {
    rule: NotificationRule,
    dedupe: HashMap<String, DateTime<Utc>>,
    order: VecDeque<String>,
    capacity: usize,
}
impl NotificationEngine {
    pub fn new(rule: NotificationRule) -> Self {
        Self {
            rule,
            dedupe: HashMap::new(),
            order: VecDeque::new(),
            capacity: 512,
        }
    }
    pub fn set_rule(&mut self, rule: NotificationRule) {
        self.rule = rule;
    }
    pub fn pause(&mut self, until: DateTime<Utc>) {
        self.rule.paused_until = Some(until);
    }
    pub fn resume(&mut self) {
        self.rule.paused_until = None;
    }
    fn prune(&mut self, now: DateTime<Utc>) {
        let cutoff = now - Duration::seconds(self.rule.dedupe_window_seconds.min(86_400) as i64);
        self.dedupe.retain(|_, at| *at > cutoff);
        self.order.retain(|key| self.dedupe.contains_key(key));
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.dedupe.remove(&old);
            }
        }
    }
    pub fn evaluate(
        &mut self,
        notification: &PlatformNotification,
        now: DateTime<Utc>,
    ) -> NotificationDecision {
        if !self.rule.enabled {
            return NotificationEngine::decision(Decision::Disabled, "通知规则已停用");
        }
        let app = notification.app_id.to_ascii_lowercase();
        let blacklist: HashSet<_> = self
            .rule
            .app_blacklist
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let whitelist: HashSet<_> = self
            .rule
            .app_whitelist
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if blacklist.contains(&app) {
            return NotificationEngine::decision(Decision::FilteredApp, "应用在黑名单中");
        }
        if !whitelist.is_empty() && !whitelist.contains(&app) {
            return NotificationEngine::decision(Decision::FilteredApp, "应用不在白名单中");
        }
        if self.rule.paused_until.is_some_and(|until| until > now) {
            return NotificationEngine::decision(Decision::Paused, "通知处于暂停状态");
        }
        self.prune(now);
        // 不把通知正文用于去重键，避免相同文案的不同应用互相抑制。
        let key = format!(
            "{}\0{}\0{}\0{}",
            notification.app_id,
            notification.title,
            notification.body,
            notification.received_at.timestamp()
        );
        if self.dedupe.contains_key(&key) {
            return NotificationEngine::decision(Decision::Duplicate, "重复通知已抑制");
        }
        self.dedupe.insert(key.clone(), now);
        self.order.push_back(key);
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.dedupe.remove(&old);
            }
        }
        NotificationEngine::decision(Decision::Deliver, "通知通过规则")
    }
    fn decision(decision: Decision, reason: &str) -> NotificationDecision {
        NotificationDecision {
            decision,
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notification(app: &str, title: &str) -> PlatformNotification {
        PlatformNotification {
            id: "1".into(),
            app_id: app.into(),
            app_name: app.into(),
            title: title.into(),
            body: "正文".into(),
            received_at: Utc::now(),
        }
    }
    #[test]
    fn dedupe_is_scoped_and_expires() {
        let now = Utc::now();
        let mut engine = NotificationEngine::new(NotificationRule::default());
        let a = notification("app.a", "同一标题");
        assert_eq!(engine.evaluate(&a, now).decision, Decision::Deliver);
        assert_eq!(engine.evaluate(&a, now).decision, Decision::Duplicate);
        let mut b = a.clone();
        b.app_id = "app.b".into();
        assert_eq!(engine.evaluate(&b, now).decision, Decision::Deliver);
        let later = now + Duration::seconds(31);
        engine.rule.dedupe_window_seconds = 0;
        assert_eq!(engine.evaluate(&a, later).decision, Decision::Deliver);
    }
    #[test]
    fn pause_and_resume() {
        let now = Utc::now();
        let mut engine = NotificationEngine::new(NotificationRule::default());
        engine.pause(now + Duration::minutes(5));
        assert_eq!(
            engine.evaluate(&notification("a", "x"), now).decision,
            Decision::Paused
        );
        engine.resume();
        assert_eq!(
            engine.evaluate(&notification("a", "x"), now).decision,
            Decision::Deliver
        );
    }
    #[test]
    fn blacklist_wins_and_whitelist_filters() {
        let now = Utc::now();
        let rule = NotificationRule {
            app_whitelist: vec!["APP.A".into()],
            app_blacklist: vec!["app.a".into()],
            ..Default::default()
        };
        let mut engine = NotificationEngine::new(rule);
        assert_eq!(
            engine.evaluate(&notification("app.a", "x"), now).decision,
            Decision::FilteredApp
        );
        engine.rule.app_blacklist.clear();
        assert_eq!(
            engine.evaluate(&notification("other", "x"), now).decision,
            Decision::FilteredApp
        );
        assert_eq!(
            engine.evaluate(&notification("APP.A", "x"), now).decision,
            Decision::Deliver
        );
    }
    #[test]
    fn default_listener_does_not_claim_os_capture() {
        let mut listener = UnsupportedNotificationListener;
        assert!(listener.start().unwrap_err().contains("尚未接入"));
        assert!(listener.poll().is_err());
    }
}
