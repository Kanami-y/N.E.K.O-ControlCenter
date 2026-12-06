//! 本地恢复点与回滚。
//!
//! 恢复点只备份调用方明确提供的设置文件和可选可执行文件，不下载、不执行
//! 任何内容。回滚目标必须与创建恢复点时的目标一致，避免用恢复点 ID 写入
//! 任意路径。
use chrono::{DateTime, Utc};
use neko_control_center_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;
pub const MAX_EXECUTABLE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_RECOVERY_POINTS: usize = 32;
const MAX_METADATA_BYTES: usize = 64 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSnapshot {
    pub target_path: PathBuf,
    pub size_bytes: u64,
    pub sha256: String,
    pub unix_mode: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryPoint {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub settings: FileSnapshot,
    pub executable: Option<FileSnapshot>,
}

#[derive(Debug, Clone)]
pub struct RecoveryStore {
    root: PathBuf,
}

impl RecoveryStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 创建当前设置与可选可执行文件的快照。设置必须是 JSON 对象。
    pub fn create(
        &self,
        settings_path: &Path,
        executable_path: Option<&Path>,
    ) -> AppResult<RecoveryPoint> {
        ensure_root(&self.root)?;
        if self.list()?.len() >= MAX_RECOVERY_POINTS {
            return Err(AppError::invalid(format!(
                "恢复点数量不能超过 {MAX_RECOVERY_POINTS} 个"
            )));
        }
        let id = unique_id("point");
        let directory = self.root.join(&id);
        fs::create_dir(&directory)?;
        let result = (|| {
            let settings = snapshot_file(
                settings_path,
                &directory.join("settings.json"),
                MAX_SETTINGS_BYTES,
                true,
            )?;
            let executable = executable_path
                .map(|path| {
                    snapshot_file(
                        path,
                        &directory.join("executable.bin"),
                        MAX_EXECUTABLE_BYTES,
                        false,
                    )
                })
                .transpose()?;
            let point = RecoveryPoint {
                id: id.clone(),
                created_at: Utc::now(),
                settings,
                executable,
            };
            let metadata = serde_json::to_vec_pretty(&point)?;
            crate::atomic_write_bytes(&directory.join("metadata.json"), &metadata, 0o600)?;
            Ok(point)
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&directory);
        }
        result
    }

    pub fn list(&self) -> AppResult<Vec<RecoveryPoint>> {
        match fs::symlink_metadata(&self.root) {
            Ok(_) => ensure_plain_directory(&self.root)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        }
        let entries = fs::read_dir(&self.root)?;
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            if validate_id(&id).is_ok() && entry.path().join("metadata.json").exists() {
                ids.push(id);
            }
        }
        ids.sort();
        if ids.len() > MAX_RECOVERY_POINTS {
            return Err(AppError::invalid(format!(
                "恢复点数量不能超过 {MAX_RECOVERY_POINTS} 个"
            )));
        }
        ids.into_iter()
            .map(|id| self.load_point(&id, false))
            .collect()
    }

    /// 回滚前先把当前目标备份到恢复点目录；任一写入失败都会尝试恢复设置。
    pub fn rollback(
        &self,
        id: &str,
        settings_path: &Path,
        executable_path: Option<&Path>,
    ) -> AppResult<RecoveryPoint> {
        validate_id(id)?;
        let point = self.load_point(id, true)?;
        if resolve_target(settings_path)? != point.settings.target_path {
            return Err(AppError::invalid("回滚设置目标与恢复点记录不一致"));
        }
        match (&point.executable, executable_path) {
            (Some(snapshot), Some(path)) if resolve_target(path)? == snapshot.target_path => {}
            (None, None) => {}
            _ => return Err(AppError::invalid("回滚可执行文件目标与恢复点记录不一致")),
        }

        let point_directory = self.root.join(id);
        let backup_directory = point_directory.join(unique_id("rollback-backup"));
        fs::create_dir(&backup_directory)?;
        let settings_existed = backup_current_target(
            settings_path,
            &backup_directory.join("settings.json"),
            MAX_SETTINGS_BYTES,
        )?;
        let executable_existed = match (&point.executable, executable_path) {
            (Some(_), Some(path)) => backup_current_target(
                path,
                &backup_directory.join("executable.bin"),
                MAX_EXECUTABLE_BYTES,
            )?,
            _ => false,
        };
        let backup = RollbackBackup {
            created_at: Utc::now(),
            settings_existed,
            executable_existed,
        };
        crate::atomic_write_bytes(
            &backup_directory.join("backup.json"),
            &serde_json::to_vec_pretty(&backup)?,
            0o600,
        )?;

        let settings_snapshot = point_directory.join("settings.json");
        let mut settings_written = false;
        let mut executable_attempted = false;
        let result = (|| {
            copy_verified(
                &settings_snapshot,
                settings_path,
                MAX_SETTINGS_BYTES,
                &point.settings,
            )?;
            settings_written = true;
            if let (Some(snapshot), Some(path)) = (&point.executable, executable_path) {
                executable_attempted = true;
                let executable_snapshot = point_directory.join("executable.bin");
                copy_verified(&executable_snapshot, path, MAX_EXECUTABLE_BYTES, snapshot)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            let mut failures = Vec::new();
            if executable_attempted {
                if let Some(path) = executable_path {
                    if let Err(restore_error) = restore_target(
                        path,
                        &backup_directory.join("executable.bin"),
                        executable_existed,
                        point
                            .executable
                            .as_ref()
                            .and_then(|snapshot| snapshot.unix_mode),
                    ) {
                        failures.push(format!("可执行文件：{restore_error}"));
                    }
                }
            }
            if settings_written {
                if let Err(restore_error) = restore_target(
                    settings_path,
                    &backup_directory.join("settings.json"),
                    settings_existed,
                    point.settings.unix_mode,
                ) {
                    failures.push(format!("设置：{restore_error}"));
                }
            }
            if failures.is_empty() {
                return Err(error);
            }
            return Err(AppError::io(format!(
                "回滚失败：{error}；自动恢复失败：{}",
                failures.join("；")
            )));
        }
        Ok(point)
    }

    fn load_point(&self, id: &str, verify_hashes: bool) -> AppResult<RecoveryPoint> {
        validate_id(id)?;
        ensure_plain_directory(&self.root)?;
        let directory = self.root.join(id);
        ensure_plain_directory(&directory)?;
        let metadata_path = directory.join("metadata.json");
        let bytes = read_bounded(&metadata_path, MAX_METADATA_BYTES as u64)?;
        let point: RecoveryPoint = serde_json::from_slice(&bytes)?;
        if point.id != id {
            return Err(AppError::invalid("恢复点元数据 ID 与目录不一致"));
        }
        validate_snapshot(
            &point.settings,
            &directory.join("settings.json"),
            MAX_SETTINGS_BYTES,
        )?;
        if let Some(snapshot) = &point.executable {
            validate_snapshot(
                snapshot,
                &directory.join("executable.bin"),
                MAX_EXECUTABLE_BYTES,
            )?;
        }
        if verify_hashes {
            verify_hash(
                &directory.join("settings.json"),
                &point.settings,
                MAX_SETTINGS_BYTES,
            )?;
            if let Some(snapshot) = &point.executable {
                verify_hash(
                    &directory.join("executable.bin"),
                    snapshot,
                    MAX_EXECUTABLE_BYTES,
                )?;
            }
        }
        Ok(point)
    }
}

fn copy_verified(
    snapshot_path: &Path,
    target_path: &Path,
    maximum: u64,
    snapshot: &FileSnapshot,
) -> AppResult<()> {
    let (_, hash) = atomic_copy_file(snapshot_path, target_path, maximum, snapshot.unix_mode)?;
    if hash == snapshot.sha256 {
        Ok(())
    } else {
        Err(AppError::invalid("恢复点快照哈希不匹配"))
    }
}

fn restore_target(target: &Path, backup: &Path, existed: bool, mode: Option<u32>) -> AppResult<()> {
    if existed {
        atomic_copy_file(backup, target, MAX_EXECUTABLE_BYTES, mode).map(|_| ())
    } else {
        match fs::remove_file(target) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RollbackBackup {
    created_at: DateTime<Utc>,
    settings_existed: bool,
    executable_existed: bool,
}

fn ensure_root(root: &Path) -> AppResult<()> {
    if !root.is_absolute() {
        return Err(AppError::invalid("恢复点根目录必须是绝对路径"));
    }
    fs::create_dir_all(root)?;
    ensure_plain_directory(root)
}

fn ensure_plain_directory(path: &Path) -> AppResult<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_dir() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("恢复点路径必须是普通目录"));
    }
    Ok(())
}

fn validate_id(id: &str) -> AppResult<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AppError::invalid("恢复点 ID 无效"));
    }
    Ok(())
}

fn unique_id(prefix: &str) -> String {
    let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let nanoseconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}-{nanoseconds:x}-{sequence:x}")
}

fn snapshot_file(
    source: &Path,
    destination: &Path,
    maximum: u64,
    require_json_object: bool,
) -> AppResult<FileSnapshot> {
    let target_path = validate_source_file(source, maximum)?;
    if require_json_object {
        let bytes = read_bounded(source, maximum)?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)?;
        if !value.is_object() {
            return Err(AppError::invalid("设置文件必须是 JSON 对象"));
        }
    }
    let mode = unix_mode(source)?;
    let (size_bytes, sha256) = atomic_copy_file(source, destination, maximum, Some(0o600))?;
    Ok(FileSnapshot {
        target_path,
        size_bytes,
        sha256,
        unix_mode: mode,
    })
}

fn validate_source_file(path: &Path, maximum: u64) -> AppResult<PathBuf> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("恢复点来源必须是普通文件"));
    }
    if metadata.len() > maximum {
        return Err(AppError::invalid("恢复点来源文件过大"));
    }
    let canonical = fs::canonicalize(path)?;
    Ok(canonical)
}

fn validate_snapshot(snapshot: &FileSnapshot, path: &Path, maximum: u64) -> AppResult<()> {
    if !snapshot.target_path.is_absolute()
        || snapshot.size_bytes > maximum
        || snapshot.sha256.len() != 64
        || !snapshot
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(AppError::invalid("恢复点元数据无效"));
    }
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("恢复点快照必须是普通文件"));
    }
    if metadata.len() != snapshot.size_bytes {
        return Err(AppError::invalid("恢复点快照大小不匹配"));
    }
    Ok(())
}

fn verify_hash(path: &Path, snapshot: &FileSnapshot, maximum: u64) -> AppResult<()> {
    let (_, hash) = hash_file(path, maximum)?;
    if hash != snapshot.sha256 {
        return Err(AppError::invalid("恢复点快照哈希不匹配"));
    }
    Ok(())
}

fn read_bounded(path: &Path, maximum: u64) -> AppResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("恢复点元数据必须是普通文件"));
    }
    if metadata.len() > maximum {
        return Err(AppError::invalid("恢复点元数据过大"));
    }
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(AppError::invalid("恢复点元数据过大"));
    }
    Ok(bytes)
}

fn atomic_copy_file(
    source: &Path,
    destination: &Path,
    maximum: u64,
    mode: Option<u32>,
) -> AppResult<(u64, String)> {
    let source_metadata = fs::symlink_metadata(source)?;
    if !source_metadata.file_type().is_file() || source_metadata.file_type().is_symlink() {
        return Err(AppError::invalid("快照来源必须是普通文件"));
    }
    if source_metadata.len() > maximum {
        return Err(AppError::invalid("快照来源文件过大"));
    }
    let parent = destination
        .parent()
        .ok_or_else(|| AppError::invalid("回滚目标缺少父目录"))?;
    fs::create_dir_all(parent)?;
    let mut input = File::open(source)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = mode.unwrap_or(0o600);
        temporary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    let output = temporary.as_file_mut();
    let mut buffer = [0_u8; 64 * 1024];
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > maximum {
            return Err(AppError::invalid("快照来源文件过大"));
        }
        output.write_all(&buffer[..read])?;
        hasher.update(&buffer[..read]);
    }
    output.sync_all()?;
    let hash = format!("{:x}", hasher.finalize());
    temporary
        .persist(destination)
        .map_err(|error| AppError::io(format!("原子回滚写入失败：{error}")))?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(destination, fs::Permissions::from_mode(mode))?;
    }
    Ok((total, hash))
}

fn hash_file(path: &Path, maximum: u64) -> AppResult<(u64, String)> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("恢复点快照必须是普通文件"));
    }
    if metadata.len() > maximum {
        return Err(AppError::invalid("恢复点快照过大"));
    }
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > maximum {
            return Err(AppError::invalid("恢复点快照过大"));
        }
        hasher.update(&buffer[..read]);
    }
    Ok((total, format!("{:x}", hasher.finalize())))
}

fn unix_mode(path: &Path) -> AppResult<Option<u32>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Ok(Some(fs::metadata(path)?.permissions().mode() & 0o7777))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(None)
    }
}

fn resolve_target(path: &Path) -> AppResult<PathBuf> {
    if !path.is_absolute() {
        return Err(AppError::invalid("回滚目标必须是绝对路径"));
    }
    let name = path
        .file_name()
        .ok_or_else(|| AppError::invalid("回滚目标缺少文件名"))?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::invalid("回滚目标缺少父目录"))?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.file_type().is_file() => {
            return Err(AppError::invalid("回滚目标必须是普通文件"));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(fs::canonicalize(parent)?.join(name))
}

fn backup_current_target(target: &Path, backup: &Path, maximum: u64) -> AppResult<bool> {
    match fs::symlink_metadata(target) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
                return Err(AppError::invalid("回滚目标必须是普通文件"));
            }
            atomic_copy_file(target, backup, maximum, Some(0o600))?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write_json(path: &Path, value: serde_json::Value) {
        fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    }

    #[test]
    fn recovery_round_trip_restores_files_and_keeps_pre_rollback_backup() {
        let temporary = tempfile::tempdir().unwrap();
        let settings = temporary.path().join("settings.json");
        let executable = temporary.path().join("program.bin");
        write_json(&settings, json!({"version": 1}));
        fs::write(&executable, b"old executable").unwrap();
        let store = RecoveryStore::new(temporary.path().join("recovery"));
        let point = store.create(&settings, Some(&executable)).unwrap();
        assert_eq!(store.list().unwrap(), vec![point.clone()]);

        write_json(&settings, json!({"version": 2}));
        fs::write(&executable, b"new executable").unwrap();
        let rolled_back = store
            .rollback(&point.id, &settings, Some(&executable))
            .unwrap();
        assert_eq!(rolled_back, point);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&settings).unwrap()).unwrap(),
            json!({"version": 1})
        );
        assert_eq!(fs::read(&executable).unwrap(), b"old executable");

        let point_directory = store.root().join(&point.id);
        let backup_directory = fs::read_dir(&point_directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("rollback-backup-"))
            })
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &fs::read(backup_directory.join("settings.json")).unwrap()
            )
            .unwrap(),
            json!({"version": 2})
        );
        assert_eq!(
            fs::read(backup_directory.join("executable.bin")).unwrap(),
            b"new executable"
        );
    }

    #[test]
    fn rejects_invalid_ids_settings_and_target_mismatches() {
        let temporary = tempfile::tempdir().unwrap();
        let settings = temporary.path().join("settings.json");
        fs::write(&settings, b"[]").unwrap();
        let store = RecoveryStore::new(temporary.path().join("recovery"));
        assert!(store.create(&settings, None).is_err());
        write_json(&settings, json!({"ok": true}));
        let point = store.create(&settings, None).unwrap();
        assert!(store.rollback("../escape", &settings, None).is_err());
        let other = temporary.path().join("other.json");
        write_json(&other, json!({"other": true}));
        assert!(store.rollback(&point.id, &other, None).is_err());
        assert!(store.rollback(&point.id, &settings, Some(&other)).is_err());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&settings).unwrap()).unwrap(),
            json!({"ok": true})
        );
    }

    #[test]
    fn tampered_snapshot_is_rejected_without_touching_targets() {
        let temporary = tempfile::tempdir().unwrap();
        let settings = temporary.path().join("settings.json");
        write_json(&settings, json!({"version": 1}));
        let store = RecoveryStore::new(temporary.path().join("recovery"));
        let point = store.create(&settings, None).unwrap();
        fs::write(
            store.root().join(&point.id).join("settings.json"),
            b"{\"version\":9}",
        )
        .unwrap();
        write_json(&settings, json!({"version": 2}));
        assert!(store.rollback(&point.id, &settings, None).is_err());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&settings).unwrap()).unwrap(),
            json!({"version": 2})
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_symlink_sources_are_rejected() {
        let temporary = tempfile::tempdir().unwrap();
        let real = temporary.path().join("real.json");
        write_json(&real, json!({"ok": true}));
        let link = temporary.path().join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let store = RecoveryStore::new(temporary.path().join("recovery"));
        assert!(store.create(&link, None).is_err());

        let external = tempfile::tempdir().unwrap();
        let linked_root = temporary.path().join("linked-recovery");
        std::os::unix::fs::symlink(external.path(), &linked_root).unwrap();
        let linked_store = RecoveryStore::new(linked_root);
        assert!(linked_store.list().is_err());
        assert!(linked_store.create(&real, None).is_err());
    }

    #[test]
    fn snapshots_and_metadata_are_private_on_unix() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let temporary = tempfile::tempdir().unwrap();
            let settings = temporary.path().join("settings.json");
            write_json(&settings, json!({"ok": true}));
            let store = RecoveryStore::new(temporary.path().join("recovery"));
            let point = store.create(&settings, None).unwrap();
            for name in ["metadata.json", "settings.json"] {
                let metadata = fs::metadata(store.root().join(&point.id).join(name)).unwrap();
                assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
            }
        }
    }
}
