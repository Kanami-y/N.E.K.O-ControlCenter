//! 桌面小组件目录。目录只含元数据，不生成演示数据，也不代表平台已实现渲染。
use neko_control_center_core::AppError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_WIDGETS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetSize {
    Small,
    Medium,
    Large,
}
impl WidgetSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "小",
            Self::Medium => "大",
            Self::Large => "特大",
        }
    }
    pub fn grid_span(self) -> (u32, u32) {
        match self {
            Self::Small => (1, 1),
            Self::Medium => (2, 1),
            Self::Large => (2, 2),
        }
    }
    pub fn dimensions(self) -> (f64, f64) {
        let (cols, rows) = self.grid_span();
        (
            cols as f64 * 176.0 + (cols - 1) as f64 * 16.0,
            rows as f64 * 176.0 + (rows - 1) as f64 * 16.0,
        )
    }
}

/// 目前仅发布 Original 风格；解析时拒绝伪造的其他风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WidgetStyle {
    #[default]
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetType {
    Clock,
    Calendar,
    Todos,
    Focus,
    Music,
    System,
    Note,
    Anniversary,
    Weather,
    Today,
    Battery,
    Storage,
    WorldClock,
    Launcher,
    FocusStats,
    Wireless,
    Schedule,
    ScreenTime,
    PhotoFrame,
    Dropzone,
    SystemPro,
    AnalogClock,
    ActivityRings,
    QuickDock,
    Quote,
    AppFolder,
    Plugin,
}
impl WidgetType {
    pub const ALL: [Self; 27] = [
        Self::Clock,
        Self::Calendar,
        Self::Todos,
        Self::Focus,
        Self::Music,
        Self::System,
        Self::Note,
        Self::Anniversary,
        Self::Weather,
        Self::Today,
        Self::Battery,
        Self::Storage,
        Self::WorldClock,
        Self::Launcher,
        Self::FocusStats,
        Self::Wireless,
        Self::Schedule,
        Self::ScreenTime,
        Self::PhotoFrame,
        Self::Dropzone,
        Self::SystemPro,
        Self::AnalogClock,
        Self::ActivityRings,
        Self::QuickDock,
        Self::Quote,
        Self::AppFolder,
        Self::Plugin,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::Calendar => "calendar",
            Self::Todos => "todos",
            Self::Focus => "focus",
            Self::Music => "music",
            Self::System => "system",
            Self::Note => "note",
            Self::Anniversary => "anniversary",
            Self::Weather => "weather",
            Self::Today => "today",
            Self::Battery => "battery",
            Self::Storage => "storage",
            Self::WorldClock => "world-clock",
            Self::Launcher => "launcher",
            Self::FocusStats => "focus-stats",
            Self::Wireless => "wireless",
            Self::Schedule => "schedule",
            Self::ScreenTime => "screen-time",
            Self::PhotoFrame => "photo-frame",
            Self::Dropzone => "dropzone",
            Self::SystemPro => "system-pro",
            Self::AnalogClock => "analog-clock",
            Self::ActivityRings => "activity-rings",
            Self::QuickDock => "quick-dock",
            Self::Quote => "quote",
            Self::AppFolder => "app-folder",
            Self::Plugin => "plugin",
        }
    }
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Clock => "时钟",
            Self::Calendar => "日历",
            Self::Todos => "待办",
            Self::Focus => "专注计时",
            Self::Music => "音乐",
            Self::System => "系统状态",
            Self::Note => "便签",
            Self::Anniversary => "纪念日倒数",
            Self::Weather => "天气",
            Self::Today => "今日概览",
            Self::Battery => "电量",
            Self::Storage => "存储空间",
            Self::WorldClock => "世界时钟",
            Self::Launcher => "快捷启动",
            Self::FocusStats => "专注统计",
            Self::Wireless => "无线设备电量",
            Self::Schedule => "日程倒计时",
            Self::ScreenTime => "用机时长",
            Self::PhotoFrame => "拍立得相框",
            Self::Dropzone => "文件暂存台",
            Self::SystemPro => "性能探针 Pro",
            Self::AnalogClock => "模拟表盘",
            Self::ActivityRings => "效率三环",
            Self::QuickDock => "快捷控制",
            Self::Quote => "杂志日签",
            Self::AppFolder => "应用文件夹",
            Self::Plugin => "数据插件",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Clock => "让时间，慢慢走",
            Self::Calendar => "今天，也值得期待",
            Self::Todos => "给重要的小事一个位置",
            Self::Focus => "留一段时间给自己",
            Self::Music => "让喜欢的歌近一点",
            Self::System => "电脑的状态，一眼知晓",
            Self::Note => "随手记下，不必打开另一个窗口",
            Self::Anniversary => "让重要的日子一直在眼前",
            Self::Weather => "抬眼看看城市的天气",
            Self::Today => "今天的安排与正在进行的事",
            Self::Battery => "电量与供电状态，清楚可见",
            Self::Storage => "为文件留出一点余地",
            Self::WorldClock => "把远方的时间放在身边",
            Self::Launcher => "常用程序、文件夹和网页，一点即达",
            Self::FocusStats => "把投入的时间，慢慢积累起来",
            Self::Wireless => "已连接的耳机、鼠标和键盘电量",
            Self::Schedule => "距离下一件重要的事，还有多久",
            Self::ScreenTime => "看看今天与过去一周的用机时间",
            Self::PhotoFrame => "把喜欢的桌搭图或回忆摆在桌面",
            Self::Dropzone => "拖放文件集中暂存，随手取用整理",
            Self::SystemPro => "CPU、内存、磁盘与网络真实指标；不提供 GPU 或吞吐波形",
            Self::AnalogClock => "精工表盘刻度与经典橙色秒针",
            Self::ActivityRings => "专注、待办与活跃度同心进度三环",
            Self::QuickDock => "控制中心风格的专注、播控与待办快捷磁贴",
            Self::Quote => "极简杂志大留白排版，点击切换灵感语录",
            Self::AppFolder => "四宫格或九宫格收纳常用应用，一点即开",
            Self::Plugin => "只读展示本地数据插件的声明式桌面视图，不执行脚本",
        }
    }
    pub fn default_size(self) -> WidgetSize {
        if matches!(
            self,
            Self::Clock
                | Self::Calendar
                | Self::PhotoFrame
                | Self::AnalogClock
                | Self::ActivityRings
                | Self::AppFolder
        ) {
            WidgetSize::Small
        } else {
            WidgetSize::Medium
        }
    }
    pub fn metadata(self) -> WidgetMetadata {
        WidgetMetadata {
            id: self.id(),
            name: self.label(),
            description: self.description(),
            default_size: self.default_size(),
            supported_sizes: WidgetSize::ALL.to_vec(),
            styles: vec![WidgetStyle::Original],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub default_size: WidgetSize,
    pub supported_sizes: Vec<WidgetSize>,
    pub styles: Vec<WidgetStyle>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetPlacement {
    pub id: String,
    #[serde(rename = "type")]
    pub widget_type: WidgetType,
    pub size: WidgetSize,
    #[serde(default)]
    pub style: WidgetStyle,
    /// 调用方提供的配置；没有真实数据时保持 Null，不填演示内容。
    #[serde(default)]
    pub config: Value,
}

impl WidgetPlacement {
    pub fn new(id: impl Into<String>, widget_type: WidgetType) -> Self {
        Self {
            id: id.into(),
            widget_type,
            size: widget_type.default_size(),
            style: WidgetStyle::Original,
            config: Value::Null,
        }
    }
    pub fn validate(&self) -> Result<(), AppError> {
        if self.id.is_empty()
            || self.id.len() > 128
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(AppError::invalid(
                "小组件 ID 只能包含字母、数字、连字符和下划线",
            ));
        }
        if !self
            .widget_type
            .metadata()
            .supported_sizes
            .contains(&self.size)
        {
            return Err(AppError::invalid("小组件不支持该尺寸"));
        }
        Ok(())
    }
}

pub fn catalog() -> Vec<WidgetMetadata> {
    WidgetType::ALL
        .into_iter()
        .map(WidgetType::metadata)
        .collect()
}

pub fn validate_layout(items: &[WidgetPlacement]) -> Result<(), AppError> {
    if items.len() > MAX_WIDGETS {
        return Err(AppError::invalid("小组件数量不能超过 16 个"));
    }
    let mut ids = std::collections::HashSet::new();
    for item in items {
        item.validate()?;
        if !ids.insert(&item.id) {
            return Err(AppError::invalid("小组件 ID 不能重复"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_widget_ids_are_unique_and_round_trip() {
        assert_eq!(WidgetType::ALL.len(), 27);
        let ids: std::collections::HashSet<_> =
            WidgetType::ALL.into_iter().map(|kind| kind.id()).collect();
        assert_eq!(ids.len(), 27);
        for kind in WidgetType::ALL {
            assert_eq!(WidgetType::from_id(kind.id()), Some(kind));
            assert_eq!(kind.metadata().styles, vec![WidgetStyle::Original]);
        }
    }
    #[test]
    fn widget_limit_is_exactly_16() {
        let items: Vec<_> = (0..MAX_WIDGETS)
            .map(|n| WidgetPlacement::new(format!("clock-{n}"), WidgetType::Clock))
            .collect();
        assert!(validate_layout(&items).is_ok());
        let mut too_many = items;
        too_many.push(WidgetPlacement::new("extra", WidgetType::Note));
        assert!(validate_layout(&too_many)
            .unwrap_err()
            .message
            .contains("16"));
    }
    #[test]
    fn unknown_ids_duplicates_and_fake_styles_rejected() {
        assert_eq!(WidgetType::from_id("plugin"), Some(WidgetType::Plugin));
        let item = WidgetPlacement::new("a", WidgetType::Clock);
        assert!(validate_layout(&[item.clone(), item]).is_err());
        let mut value = serde_json::to_value(WidgetPlacement::new("a", WidgetType::Clock)).unwrap();
        value["style"] = serde_json::json!("Miuix");
        assert!(serde_json::from_value::<WidgetPlacement>(value).is_err());
    }
    #[test]
    fn serialization_has_no_fake_demo_data() {
        let value =
            serde_json::to_value(WidgetPlacement::new("weather-1", WidgetType::Weather)).unwrap();
        assert_eq!(value["type"], "weather");
        assert_eq!(value["style"], "Original");
        assert!(value["config"].is_null());
        assert_eq!(WidgetSize::Large.dimensions(), (368.0, 368.0));
    }
}
