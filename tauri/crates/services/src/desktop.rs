//! 桌面宿主的数据契约。
//!
//! 本模块只定义模型与平台 Provider 边界，不在服务层启动系统监听或伪造指标。
//! 未知指标使用 `None`，由 Linux/macOS/Windows 宿主决定如何采集。
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub use crate::notifications::{NotificationRule, PlatformNotification};
pub type DesktopNotification = PlatformNotification;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemMetrics {
    pub cpu_usage_percent: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub battery_percent: Option<f64>,
    pub battery_charging: Option<bool>,
    #[serde(default)]
    pub disks: Vec<DiskMetrics>,
    pub uptime_seconds: Option<u64>,
    pub collected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiskMetrics {
    pub name: String,
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

impl SystemMetrics {
    pub fn validate(&self) -> Result<(), String> {
        validate_percent(self.cpu_usage_percent, "CPU 使用率")?;
        validate_percent(self.battery_percent, "电池百分比")?;
        if let (Some(used), Some(total)) = (self.memory_used_bytes, self.memory_total_bytes) {
            if used > total {
                return Err("已用内存不能超过总内存".into());
            }
        }
        for disk in &self.disks {
            disk.validate()?;
        }
        Ok(())
    }
}

impl DiskMetrics {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.mount_point.trim().is_empty() {
            return Err("磁盘名称与挂载点不能为空".into());
        }
        if self.name.len() > 256
            || self.mount_point.len() > 4096
            || self.name.chars().any(char::is_control)
            || self.mount_point.chars().any(char::is_control)
        {
            return Err("磁盘名称或挂载点无效".into());
        }
        if self.available_bytes > self.total_bytes {
            return Err("磁盘可用空间不能超过总空间".into());
        }
        Ok(())
    }
}

fn validate_percent(value: Option<f64>, name: &str) -> Result<(), String> {
    if let Some(value) = value {
        if !value.is_finite() || !(0.0..=100.0).contains(&value) {
            return Err(format!("{name}必须在 0 到 100 之间"));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BluetoothDevice {
    pub name: String,
    pub address: String,
    pub battery_percent: Option<f64>,
    pub connected: bool,
}

impl BluetoothDevice {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.len() > 256
            || self.name.chars().any(char::is_control)
        {
            return Err("蓝牙设备名称无效".into());
        }
        if self.address.trim().is_empty()
            || self.address.len() > 128
            || self.address.chars().any(char::is_control)
        {
            return Err("蓝牙设备地址无效".into());
        }
        validate_percent(self.battery_percent, "蓝牙设备电量")?;
        Ok(())
    }
}

/// 宿主实现必须返回校验后的真实指标；不支持时保留 `None` 或返回明确错误。
pub trait SystemMetricsProvider: Send + Sync {
    fn collect_system_metrics(&self) -> Result<SystemMetrics, String>;
}

/// 蓝牙枚举必须由宿主导入；服务层不依赖操作系统蓝牙实现。
pub trait BluetoothDeviceProvider: Send + Sync {
    fn list_bluetooth_devices(&self) -> Result<Vec<BluetoothDevice>, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetMaterial {
    Glass,
    Acrylic,
    Solid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WidgetPlacement {
    pub widget_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub hidden: bool,
    pub revision: u64,
    pub material: WidgetMaterial,
    pub opacity: f64,
    pub stack_id: Option<String>,
    pub stack_order: u32,
}

impl WidgetPlacement {
    pub fn validate(&self) -> Result<(), String> {
        validate_identifier(&self.widget_type, "小组件类型")?;
        validate_coordinate(self.x, "小组件 X 坐标")?;
        validate_coordinate(self.y, "小组件 Y 坐标")?;
        if !self.width.is_finite() || self.width <= 0.0 || self.width > 1_000_000_000.0 {
            return Err("小组件宽度必须是大于 0 的有限数值".into());
        }
        if !self.height.is_finite() || self.height <= 0.0 || self.height > 1_000_000_000.0 {
            return Err("小组件高度必须是大于 0 的有限数值".into());
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err("小组件透明度必须在 0 到 1 之间".into());
        }
        if self.stack_order > 1_000_000 {
            return Err("小组件堆叠顺序超出范围".into());
        }
        if let Some(stack_id) = &self.stack_id {
            validate_identifier(stack_id, "小组件堆叠 ID")?;
        }
        Ok(())
    }
}

fn validate_coordinate(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value.abs() > 1_000_000_000.0 {
        return Err(format!("{name}必须是绝对值不超过 1e9 的有限数值"));
    }
    Ok(())
}

fn validate_identifier(value: &str, name: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 64
        || !value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(format!("{name}无效"));
    }
    Ok(())
}

/// 最多 16 个桌面实例；每个实例还必须通过独立的几何与材质校验。
pub fn validate_desktop_layout(placements: &[WidgetPlacement]) -> Result<(), String> {
    if placements.len() > 16 {
        return Err("桌面小组件实例不能超过 16 个".into());
    }
    for placement in placements {
        placement.validate()?;
    }
    Ok(())
}

/// 将 Provider 输出与未知值契约一起校验，便于宿主边界统一拒绝伪造数据。
pub fn validate_system_metrics(metrics: &SystemMetrics) -> Result<(), String> {
    metrics.validate()
}

pub fn validate_bluetooth_devices(devices: &[BluetoothDevice]) -> Result<(), String> {
    let mut addresses = HashSet::with_capacity(devices.len());
    for device in devices {
        device.validate()?;
        let normalized = device.address.trim().to_ascii_lowercase();
        if !addresses.insert(normalized) {
            return Err("蓝牙设备地址重复".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics() -> SystemMetrics {
        SystemMetrics {
            cpu_usage_percent: Some(42.5),
            memory_used_bytes: Some(8),
            memory_total_bytes: Some(16),
            battery_percent: None,
            battery_charging: None,
            disks: vec![DiskMetrics {
                name: "root".into(),
                mount_point: "/".into(),
                total_bytes: 100,
                available_bytes: 25,
            }],
            uptime_seconds: Some(120),
            collected_at: Utc::now(),
        }
    }

    fn placement() -> WidgetPlacement {
        WidgetPlacement {
            widget_type: "system.cpu".into(),
            x: -20.0,
            y: 10.0,
            width: 240.0,
            height: 120.0,
            hidden: false,
            revision: 1,
            material: WidgetMaterial::Acrylic,
            opacity: 0.8,
            stack_id: Some("left".into()),
            stack_order: 2,
        }
    }

    #[test]
    fn metric_contract_allows_unknown_values_and_round_trips_camel_case() {
        let metrics = metrics();
        metrics.validate().unwrap();
        let encoded = serde_json::to_value(&metrics).unwrap();
        assert_eq!(encoded["cpuUsagePercent"], 42.5);
        assert!(encoded.get("memoryUsedBytes").is_some());
        assert!(encoded.get("batteryPercent").is_some());
        let decoded: SystemMetrics = serde_json::from_value(encoded).unwrap();
        decoded.validate().unwrap();
    }

    #[test]
    fn metric_contract_rejects_impossible_and_non_finite_values() {
        let mut value = metrics();
        value.cpu_usage_percent = Some(101.0);
        assert!(value.validate().is_err());
        value.cpu_usage_percent = Some(f64::NAN);
        assert!(value.validate().is_err());
        value.cpu_usage_percent = None;
        value.memory_used_bytes = Some(17);
        assert!(value.validate().is_err());
        value.memory_used_bytes = Some(8);
        value.disks[0].available_bytes = 101;
        assert!(value.validate().is_err());
    }

    #[test]
    fn bluetooth_contract_validates_percentages_addresses_and_duplicates() {
        let device = BluetoothDevice {
            name: "键盘".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            battery_percent: Some(72.0),
            connected: true,
        };
        device.validate().unwrap();
        let mut duplicate = device.clone();
        duplicate.address = "aa:bb:cc:dd:ee:ff".into();
        assert!(validate_bluetooth_devices(&[device.clone(), duplicate]).is_err());
        let mut invalid = device.clone();
        invalid.battery_percent = Some(-1.0);
        assert!(invalid.validate().is_err());
        invalid.battery_percent = None;
        invalid.address = " ".into();
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn widget_layout_serializes_and_enforces_geometry_limits() {
        let placement = placement();
        placement.validate().unwrap();
        let encoded = serde_json::to_value(&placement).unwrap();
        assert_eq!(encoded["widgetType"], "system.cpu");
        assert_eq!(encoded["stackId"], "left");
        assert_eq!(encoded["stackOrder"], 2);
        let decoded: WidgetPlacement = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded, placement);
        assert!(validate_desktop_layout(&vec![placement.clone(); 16]).is_ok());
        assert!(validate_desktop_layout(&vec![placement.clone(); 17]).is_err());
        let mut invalid = placement;
        invalid.opacity = 1.1;
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn notification_alias_preserves_existing_rule_shape() {
        let rule = NotificationRule::default();
        let value = serde_json::to_value(&rule).unwrap();
        assert_eq!(value["dedupeWindowSeconds"], 30);
        let decoded: NotificationRule = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, rule);
        let notification = PlatformNotification {
            id: "notice-1".into(),
            app_id: "mail.app".into(),
            app_name: "邮件".into(),
            title: "新邮件".into(),
            body: "正文".into(),
            received_at: Utc::now(),
        };
        let alias: DesktopNotification = notification.clone();
        assert_eq!(alias, notification);
    }
}
