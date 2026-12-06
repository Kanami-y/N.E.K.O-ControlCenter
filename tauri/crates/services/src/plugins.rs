//! 数据插件 API v1。
//!
//! 插件目录只允许包含 `manifest.json` 与 `state.json`。安装时仅复制这两个
//! 数据文件，绝不执行脚本、加载动态库或访问网络。所有路径都从显式注入的
//! 用户数据根目录派生。
use crate::atomic_write_bytes;
use neko_control_center_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_PLUGINS: usize = 32;
pub const MAX_DESKTOP_INSTANCES: usize = 16;
pub const MAX_STATE_BYTES: usize = 128 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;
pub const MAX_BLOCKS_PER_VIEW: usize = 64;
pub const MAX_TOTAL_BLOCKS: usize = 256;
pub const MAX_JSON_DEPTH: usize = 32;
pub const MAX_JSON_NUMBER: f64 = 1.0e15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginManifest {
    pub api_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub views: PluginViews,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginViews {
    #[serde(default)]
    pub island: Vec<PluginBlock>,
    #[serde(default)]
    pub overview: Vec<PluginBlock>,
    #[serde(default)]
    pub desktop: Vec<PluginBlock>,
}

/// 声明式块类型。未知字段与未知类型会被 serde 拒绝。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum PluginBlock {
    Text {
        text: String,
    },
    Metric {
        label: String,
        value: f64,
        #[serde(default)]
        unit: Option<String>,
    },
    Progress {
        label: String,
        value: f64,
        max: f64,
        #[serde(default)]
        unit: Option<String>,
    },
    Divider,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRecord {
    pub manifest: PluginManifest,
    pub enabled: bool,
}

/// `data_root` 是用户数据目录；插件固定位于 `data_root/plugins`。
#[derive(Debug, Clone)]
pub struct PluginStore {
    data_root: PathBuf,
}

impl PluginStore {
    pub fn new(data_root: impl Into<PathBuf>) -> Self {
        Self {
            data_root: data_root.into(),
        }
    }

    pub fn plugins_root(&self) -> PathBuf {
        self.data_root.join("plugins")
    }

    pub fn list(&self) -> AppResult<Vec<PluginRecord>> {
        let root = self.plugins_root();
        match fs::symlink_metadata(&root) {
            Ok(_) => ensure_directory_not_symlink(&root)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        }
        let entries = fs::read_dir(&root)?;
        let mut directories = Vec::new();
        for entry in entries {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if !file_type.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if validate_id(&name).is_err() {
                if entry.path().join("manifest.json").exists() {
                    return Err(AppError::invalid("插件目录 ID 无效"));
                }
                continue;
            }
            if entry.path().join("manifest.json").exists() {
                directories.push(name);
            }
        }
        directories.sort();
        if directories.len() > MAX_PLUGINS {
            return Err(AppError::invalid(format!(
                "插件数量不能超过 {MAX_PLUGINS} 个"
            )));
        }
        let records: Vec<PluginRecord> = directories
            .into_iter()
            .map(|id| self.read_record(&id))
            .collect::<AppResult<_>>()?;
        let desktop_instances = records
            .iter()
            .map(|record| record.manifest.views.desktop.len())
            .sum::<usize>();
        if desktop_instances > MAX_DESKTOP_INSTANCES {
            return Err(AppError::invalid(format!(
                "桌面插件实例总数不能超过 {MAX_DESKTOP_INSTANCES} 个"
            )));
        }
        Ok(records)
    }

    pub fn state(&self, id: &str) -> AppResult<Value> {
        validate_id(id)?;
        let record = self.read_record(id)?;
        let _ = record;
        let path = self.plugins_root().join(id).join("state.json");
        let bytes = read_regular_file(&path, MAX_STATE_BYTES, "插件状态")?;
        let state = serde_json::from_slice(&bytes)?;
        validate_state(&state)?;
        Ok(state)
    }

    /// 安装源目录中的声明式数据。源目录里的其他文件会被忽略。
    pub fn install_from_dir(&self, source: impl AsRef<Path>) -> AppResult<PluginRecord> {
        let source = source.as_ref();
        let source_meta = fs::symlink_metadata(source)?;
        if !source_meta.file_type().is_dir() || source_meta.file_type().is_symlink() {
            return Err(AppError::invalid("插件安装源必须是普通目录"));
        }
        let manifest_path = source.join("manifest.json");
        let state_path = source.join("state.json");
        let manifest_bytes = read_regular_file(&manifest_path, MAX_MANIFEST_BYTES, "插件清单")?;
        let state_bytes = read_regular_file(&state_path, MAX_STATE_BYTES, "插件状态")?;
        let manifest: PluginManifest = serde_json::from_slice(&manifest_bytes)?;
        manifest.validate()?;
        let state: Value = serde_json::from_slice(&state_bytes)?;
        validate_state(&state)?;

        let installed = self.list()?;
        if installed.len() >= MAX_PLUGINS {
            return Err(AppError::invalid(format!(
                "插件数量不能超过 {MAX_PLUGINS} 个"
            )));
        }
        let desktop_instances = installed
            .iter()
            .map(|record| record.manifest.views.desktop.len())
            .sum::<usize>()
            + manifest.views.desktop.len();
        if desktop_instances > MAX_DESKTOP_INSTANCES {
            return Err(AppError::invalid(format!(
                "桌面插件实例总数不能超过 {MAX_DESKTOP_INSTANCES} 个"
            )));
        }
        let root = self.plugins_root();
        fs::create_dir_all(&root)?;
        ensure_directory_not_symlink(&root)?;
        let destination = root.join(&manifest.id);
        fs::create_dir(&destination)?;
        let result = (|| {
            atomic_write_bytes(&destination.join("manifest.json"), &manifest_bytes, 0o600)?;
            atomic_write_bytes(&destination.join("state.json"), &state_bytes, 0o600)?;
            atomic_write_bytes(&destination.join("enabled.json"), b"true\n", 0o600)?;
            self.read_record(&manifest.id)
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&destination);
        }
        result
    }

    pub fn enable(&self, id: &str) -> AppResult<PluginRecord> {
        self.set_enabled(id, true)
    }

    pub fn disable(&self, id: &str) -> AppResult<PluginRecord> {
        self.set_enabled(id, false)
    }

    fn set_enabled(&self, id: &str, enabled: bool) -> AppResult<PluginRecord> {
        validate_id(id)?;
        let _ = self.read_record(id)?;
        let bytes = if enabled {
            b"true\n".as_slice()
        } else {
            b"false\n".as_slice()
        };
        atomic_write_bytes(
            &self.plugins_root().join(id).join("enabled.json"),
            bytes,
            0o600,
        )?;
        self.read_record(id)
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        validate_id(id)?;
        let _ = self.read_record(id)?;
        let directory = self.plugins_root().join(id);
        ensure_directory_not_symlink(&directory)?;
        fs::remove_dir_all(directory)?;
        Ok(())
    }

    fn read_record(&self, id: &str) -> AppResult<PluginRecord> {
        validate_id(id)?;
        let root = self.plugins_root();
        ensure_directory_not_symlink(&root)?;
        let directory = root.join(id);
        ensure_directory_not_symlink(&directory)?;
        let manifest_path = directory.join("manifest.json");
        let bytes = read_regular_file(&manifest_path, MAX_MANIFEST_BYTES, "插件清单")?;
        let manifest: PluginManifest = serde_json::from_slice(&bytes)?;
        manifest.validate()?;
        if manifest.id != id {
            return Err(AppError::invalid("插件清单 ID 必须与目录名一致"));
        }
        let enabled_path = directory.join("enabled.json");
        let enabled = match fs::symlink_metadata(&enabled_path) {
            Ok(_) => {
                let bytes = read_regular_file(&enabled_path, 16, "插件启用状态")?;
                serde_json::from_slice::<bool>(&bytes)?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(error) => return Err(error.into()),
        };
        Ok(PluginRecord { manifest, enabled })
    }
}

impl PluginManifest {
    pub fn validate(&self) -> AppResult<()> {
        if self.api_version != 1 {
            return Err(AppError::invalid("仅支持数据插件 API v1"));
        }
        validate_id(&self.id)?;
        validate_text(&self.name, "插件名称", 1, 128)?;
        validate_text(&self.description, "插件描述", 0, 4096)?;
        if self.version.is_empty()
            || self.version.len() > 64
            || !self.version.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
            })
        {
            return Err(AppError::invalid("插件版本格式无效"));
        }
        validate_blocks(&self.views.island)?;
        validate_blocks(&self.views.overview)?;
        validate_blocks(&self.views.desktop)?;
        if self.views.desktop.len() > MAX_DESKTOP_INSTANCES {
            return Err(AppError::invalid(format!(
                "桌面插件实例不能超过 {MAX_DESKTOP_INSTANCES} 个"
            )));
        }
        let total = self.views.island.len() + self.views.overview.len() + self.views.desktop.len();
        if total > MAX_TOTAL_BLOCKS {
            return Err(AppError::invalid(format!(
                "插件块总数不能超过 {MAX_TOTAL_BLOCKS} 个"
            )));
        }
        Ok(())
    }
}

impl PluginBlock {
    pub fn validate(&self) -> AppResult<()> {
        match self {
            Self::Text { text } => validate_text(text, "文本块", 1, 4096).map(|_| ()),
            Self::Metric { label, value, unit } => {
                validate_text(label, "指标标签", 1, 128)?;
                validate_unit(unit)?;
                validate_number(*value, "指标值")
            }
            Self::Progress {
                label,
                value,
                max,
                unit,
            } => {
                validate_text(label, "进度标签", 1, 128)?;
                validate_unit(unit)?;
                if !max.is_finite() || *max <= 0.0 || *max > MAX_JSON_NUMBER {
                    return Err(AppError::invalid("进度最大值必须大于 0 且在允许范围内"));
                }
                if !value.is_finite() || *value < 0.0 || *value > *max {
                    return Err(AppError::invalid("进度值必须位于 0 与最大值之间"));
                }
                Ok(())
            }
            Self::Divider => Ok(()),
        }
    }
}

fn validate_blocks(blocks: &[PluginBlock]) -> AppResult<()> {
    if blocks.len() > MAX_BLOCKS_PER_VIEW {
        return Err(AppError::invalid(format!(
            "每个视图的块数量不能超过 {MAX_BLOCKS_PER_VIEW} 个"
        )));
    }
    for block in blocks {
        block.validate()?;
    }
    Ok(())
}

fn validate_id(id: &str) -> AppResult<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AppError::invalid(
            "插件 ID 只能以字母或数字开头，并包含字母、数字、连字符或下划线",
        ));
    }
    Ok(())
}

fn validate_text(value: &str, label: &str, min: usize, max: usize) -> AppResult<()> {
    let length = value.chars().count();
    if length < min || length > max || value.chars().any(char::is_control) {
        return Err(AppError::invalid(format!("{label}长度或字符无效")));
    }
    Ok(())
}

fn validate_unit(unit: &Option<String>) -> AppResult<()> {
    if let Some(unit) = unit {
        validate_text(unit, "单位", 1, 16)?;
    }
    Ok(())
}

fn validate_number(value: f64, label: &str) -> AppResult<()> {
    if !value.is_finite() || value.abs() > MAX_JSON_NUMBER {
        return Err(AppError::invalid(format!(
            "{label}必须是有限且范围内的数值"
        )));
    }
    Ok(())
}

/// 状态必须是对象，且整体受 128 KiB 限制；额外限制嵌套与集合规模。
pub fn validate_state(state: &Value) -> AppResult<()> {
    if !state.is_object() {
        return Err(AppError::invalid("插件状态必须是 JSON 对象"));
    }
    validate_json_value(state, 0)
}

fn validate_json_value(value: &Value, depth: usize) -> AppResult<()> {
    if depth > MAX_JSON_DEPTH {
        return Err(AppError::invalid("插件状态嵌套过深"));
    }
    match value {
        Value::Null | Value::Bool(_) => Ok(()),
        Value::Number(number) => {
            let value = number
                .as_f64()
                .ok_or_else(|| AppError::invalid("插件状态数值超出范围"))?;
            validate_number(value, "插件状态数值")
        }
        Value::String(text) => validate_text(text, "插件状态字符串", 0, 65_536).map(|_| ()),
        Value::Array(items) => {
            if items.len() > 4096 {
                return Err(AppError::invalid("插件状态数组过大"));
            }
            for item in items {
                validate_json_value(item, depth + 1)?;
            }
            Ok(())
        }
        Value::Object(entries) => {
            if entries.len() > 4096 {
                return Err(AppError::invalid("插件状态对象过大"));
            }
            for (key, value) in entries {
                validate_text(key, "插件状态键", 1, 256)?;
                validate_json_value(value, depth + 1)?;
            }
            Ok(())
        }
    }
}

fn ensure_directory_not_symlink(path: &Path) -> AppResult<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("插件路径必须是普通目录"));
    }
    Ok(())
}

fn read_regular_file(path: &Path, maximum: usize, label: &str) -> AppResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid(format!("{label}必须是普通文件")));
    }
    if metadata.len() > maximum as u64 {
        return Err(AppError::invalid(format!("{label}不能超过 {maximum} 字节")));
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    if !opened.file_type().is_file() {
        return Err(AppError::invalid(format!("{label}必须是普通文件")));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.dev() != opened.dev() || metadata.ino() != opened.ino() {
            return Err(AppError::invalid(format!("{label}在读取过程中发生变化")));
        }
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > maximum {
        return Err(AppError::invalid(format!("{label}不能超过 {maximum} 字节")));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn manifest_value(id: &str) -> Value {
        json!({
            "apiVersion": 1,
            "id": id,
            "name": "示例插件",
            "version": "1.0.0",
            "description": "仅数据",
            "views": {
                "island": [{"type": "text", "text": "你好"}],
                "overview": [{"type": "metric", "label": "计数", "value": 3, "unit": "个"}],
                "desktop": [{"type": "progress", "label": "进度", "value": 2, "max": 4}, {"type": "divider"}]
            }
        })
    }

    fn write_source(root: &Path, id: &str, manifest: Value, state: Value) -> PathBuf {
        let source = root.join(format!("source-{id}"));
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        fs::write(
            source.join("state.json"),
            serde_json::to_vec(&state).unwrap(),
        )
        .unwrap();
        source
    }

    fn sample_source(root: &Path) -> PathBuf {
        write_source(
            root,
            "sample",
            manifest_value("sample"),
            json!({"count": 3, "nested": {"ok": true}}),
        )
    }

    #[test]
    fn install_list_state_enable_and_remove_round_trip() {
        let temporary = tempfile::tempdir().unwrap();
        let source = sample_source(temporary.path());
        fs::write(source.join("payload.sh"), b"#!/bin/sh\nexit 99\n").unwrap();
        let store = PluginStore::new(temporary.path().join("data"));
        let installed = store.install_from_dir(&source).unwrap();
        assert_eq!(installed.manifest.id, "sample");
        assert!(installed.enabled);
        assert!(!store.plugins_root().join("sample/payload.sh").exists());
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(store.state("sample").unwrap()["count"], 3);
        assert!(!store.disable("sample").unwrap().enabled);
        assert!(store.enable("sample").unwrap().enabled);
        store.remove("sample").unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn rejects_bad_manifests_and_block_ranges() {
        let temporary = tempfile::tempdir().unwrap();
        let mut cases = Vec::new();
        let mut wrong_api = manifest_value("bad-api");
        wrong_api["apiVersion"] = json!(2);
        cases.push(wrong_api);
        let mut bad_block = manifest_value("bad-block");
        bad_block["views"]["island"] = json!([{"type": "script", "source": "run"}]);
        cases.push(bad_block);
        let mut bad_progress = manifest_value("bad-progress");
        bad_progress["views"]["desktop"] =
            json!([{"type": "progress", "label": "x", "value": 5, "max": 4}]);
        cases.push(bad_progress);
        let mut unknown_field = manifest_value("unknown-field");
        unknown_field["execute"] = json!("payload.sh");
        cases.push(unknown_field);
        for (index, manifest) in cases.into_iter().enumerate() {
            let id = format!("bad-{index}");
            let mut manifest = manifest;
            manifest["id"] = json!(id);
            let source = write_source(temporary.path(), &id, manifest, json!({}));
            let store = PluginStore::new(temporary.path().join(format!("data-{index}")));
            assert!(store.install_from_dir(source).is_err());
        }
        for (index, bad_id) in ["../escape", "bad/id"].into_iter().enumerate() {
            let source_id = format!("bad-path-{index}");
            let source = write_source(
                temporary.path(),
                &source_id,
                manifest_value(bad_id),
                json!({}),
            );
            let store = PluginStore::new(temporary.path().join(format!("data-path-{index}")));
            assert!(store.install_from_dir(source).is_err());
        }
    }

    #[test]
    fn enforces_state_size_plugin_count_and_desktop_instances() {
        let temporary = tempfile::tempdir().unwrap();
        let oversized = write_source(
            temporary.path(),
            "oversized",
            manifest_value("oversized"),
            json!({"data": "x".repeat(MAX_STATE_BYTES)}),
        );
        let store = PluginStore::new(temporary.path().join("data"));
        assert!(store.install_from_dir(oversized).is_err());

        let mut too_many_desktop = manifest_value("desktop-limit");
        too_many_desktop["views"]["desktop"] =
            Value::Array(vec![json!({"type": "divider"}); MAX_DESKTOP_INSTANCES + 1]);
        let source = write_source(
            temporary.path(),
            "desktop-limit",
            too_many_desktop,
            json!({}),
        );
        assert!(store.install_from_dir(source).is_err());

        let root = temporary.path().join("many/plugins");
        fs::create_dir_all(&root).unwrap();
        for index in 0..=MAX_PLUGINS {
            let id = format!("plugin-{index}");
            let directory = root.join(&id);
            fs::create_dir(&directory).unwrap();
            fs::write(
                directory.join("manifest.json"),
                serde_json::to_vec(&manifest_value(&id)).unwrap(),
            )
            .unwrap();
            fs::write(directory.join("state.json"), b"{}").unwrap();
        }
        assert!(PluginStore::new(temporary.path().join("many"))
            .list()
            .unwrap_err()
            .message
            .contains("32"));
    }

    #[test]
    fn desktop_instance_limit_applies_across_the_store() {
        let temporary = tempfile::tempdir().unwrap();
        let store = PluginStore::new(temporary.path().join("data"));
        for id in ["first", "second"] {
            let mut manifest = manifest_value(id);
            manifest["views"]["desktop"] = Value::Array(vec![
                json!({"type": "divider"});
                MAX_DESKTOP_INSTANCES / 2 + 1
            ]);
            let source = write_source(temporary.path(), id, manifest, json!({}));
            if id == "first" {
                store.install_from_dir(source).unwrap();
            } else {
                assert!(store.install_from_dir(&source).is_err());
                let destination = store.plugins_root().join(id);
                fs::create_dir(&destination).unwrap();
                fs::copy(
                    source.join("manifest.json"),
                    destination.join("manifest.json"),
                )
                .unwrap();
                fs::copy(source.join("state.json"), destination.join("state.json")).unwrap();
                assert!(store.list().is_err());
            }
        }
    }

    #[test]
    fn rejects_non_object_state_and_symlinked_sources() {
        let temporary = tempfile::tempdir().unwrap();
        let source = write_source(
            temporary.path(),
            "array-state",
            manifest_value("array-state"),
            json!([]),
        );
        let store = PluginStore::new(temporary.path().join("data"));
        assert!(store.install_from_dir(source).is_err());

        #[cfg(unix)]
        {
            let real = sample_source(temporary.path());
            let link = temporary.path().join("linked-source");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(store.install_from_dir(link).is_err());

            let external = tempfile::tempdir().unwrap();
            fs::create_dir_all(temporary.path().join("data")).unwrap();
            std::os::unix::fs::symlink(external.path(), store.plugins_root()).unwrap();
            assert!(store.list().is_err());
            assert!(store.state("sample").is_err());
        }
    }

    #[test]
    fn installed_files_are_private_on_unix() {
        #[cfg(unix)]
        {
            let temporary = tempfile::tempdir().unwrap();
            let store = PluginStore::new(temporary.path().join("data"));
            store
                .install_from_dir(sample_source(temporary.path()))
                .unwrap();
            let metadata = fs::metadata(store.plugins_root().join("sample/state.json")).unwrap();
            assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn duplicate_ids_are_impossible_and_state_validation_is_bounded() {
        let temporary = tempfile::tempdir().unwrap();
        let store = PluginStore::new(temporary.path().join("data"));
        store
            .install_from_dir(sample_source(temporary.path()))
            .unwrap();
        assert!(store
            .install_from_dir(sample_source(temporary.path()))
            .is_err());
        let mut deep = Value::Null;
        for _ in 0..=MAX_JSON_DEPTH {
            deep = Value::Array(vec![deep]);
        }
        assert!(validate_state(&json!({"deep": deep})).is_err());
    }
}
