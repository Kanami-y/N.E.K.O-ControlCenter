//! 跨平台登录自启动注册。
//!
//! Linux 与 macOS 只写当前用户的入口文件；Windows 延续原项目的 HKCU Run
//! 契约。模块不会启动传入的可执行文件。
use neko_control_center_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const LINUX_ENTRY_FILE: &str = "neko-control-center.desktop";
pub const MACOS_LABEL: &str = "com.neko.control-center";
pub const WINDOWS_RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const WINDOWS_RUN_VALUE: &str = "NekoControlCenter";
pub const WINDOWS_LEGACY_RUN_VALUE: &str = "LyricIsland";
const MAX_ENTRY_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartStatus {
    pub registered: bool,
    pub enabled: bool,
    pub executable: Option<PathBuf>,
    pub entry_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct AutostartManager {
    home: PathBuf,
}

impl AutostartManager {
    /// `home` 应为临时或真实用户 HOME；测试不需要修改进程环境变量。
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    pub fn from_current_user() -> AppResult<Self> {
        let home =
            dirs::home_dir().ok_or_else(|| AppError::invalid("无法确定当前用户 HOME 目录"))?;
        Ok(Self::new(home))
    }

    pub fn status(&self) -> AppResult<AutostartStatus> {
        #[cfg(target_os = "linux")]
        {
            linux_status(&self.home)
        }
        #[cfg(target_os = "macos")]
        {
            macos_status(&self.home)
        }
        #[cfg(windows)]
        {
            windows_status_at(WINDOWS_RUN_KEY)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            let _ = &self.home;
            Err(AppError::invalid("当前平台不支持登录自启动"))
        }
    }

    pub fn set(&self, executable: &Path) -> AppResult<AutostartStatus> {
        validate_executable(executable)?;
        #[cfg(target_os = "linux")]
        {
            linux_set(&self.home, executable)
        }
        #[cfg(target_os = "macos")]
        {
            macos_set(&self.home, executable)
        }
        #[cfg(windows)]
        {
            windows_set_at(WINDOWS_RUN_KEY, executable)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            let _ = &self.home;
            Err(AppError::invalid("当前平台不支持登录自启动"))
        }
    }

    pub fn unset(&self) -> AppResult<AutostartStatus> {
        #[cfg(target_os = "linux")]
        {
            linux_unset(&self.home)
        }
        #[cfg(target_os = "macos")]
        {
            macos_unset(&self.home)
        }
        #[cfg(windows)]
        {
            windows_unset_at(WINDOWS_RUN_KEY)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            let _ = &self.home;
            Err(AppError::invalid("当前平台不支持登录自启动"))
        }
    }
}

fn validate_executable(executable: &Path) -> AppResult<()> {
    if !executable.is_absolute() {
        return Err(AppError::invalid("自启动程序路径必须是绝对路径"));
    }
    let text = executable.to_string_lossy();
    if text.chars().any(char::is_control) || text.contains('"') {
        return Err(AppError::invalid("自启动程序路径包含无效字符"));
    }
    let metadata = fs::metadata(executable)?;
    if !metadata.is_file() {
        return Err(AppError::invalid("自启动程序必须是普通文件"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn linux_entry_path(home: &Path) -> PathBuf {
    home.join(".config/autostart").join(LINUX_ENTRY_FILE)
}

#[cfg(target_os = "linux")]
fn linux_status(home: &Path) -> AppResult<AutostartStatus> {
    let path = linux_entry_path(home);
    let executable = match read_entry(&path)? {
        Some(content) => parse_linux_entry(&content),
        None => None,
    };
    Ok(AutostartStatus {
        registered: executable.is_some(),
        enabled: executable.as_ref().is_some_and(|path| path.is_file()),
        executable,
        entry_path: Some(path),
    })
}

#[cfg(target_os = "linux")]
fn linux_set(home: &Path, executable: &Path) -> AppResult<AutostartStatus> {
    let path = linux_entry_path(home);
    crate::atomic_write_bytes(&path, render_linux_entry(executable).as_bytes(), 0o600)?;
    linux_status(home)
}

#[cfg(target_os = "linux")]
fn linux_unset(home: &Path) -> AppResult<AutostartStatus> {
    remove_entry_if_present(&linux_entry_path(home))?;
    linux_status(home)
}

fn render_linux_entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=N.E.K.O Control Center\nExec={} --startup\nIcon=neko-control-center\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        escape_desktop_exec(executable)
    )
}

fn parse_linux_entry(content: &str) -> Option<PathBuf> {
    let mut in_desktop_entry = false;
    let mut application = false;
    let mut executable = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if line == "Type=Application" {
            application = true;
        } else if let Some(command) = line.strip_prefix("Exec=") {
            executable = parse_desktop_exec(command);
        }
    }
    if application {
        executable
    } else {
        None
    }
}

fn escape_desktop_exec(executable: &Path) -> String {
    let mut escaped = String::from("\"");
    for character in executable.to_string_lossy().chars() {
        if matches!(character, '\\' | '"' | '`' | '$') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped.push('"');
    escaped
}

fn parse_desktop_exec(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let rest = command.strip_prefix('"')?;
    let mut escaped = false;
    let mut end = None;
    for (index, character) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' => escaped = true,
            '"' => {
                end = Some(index);
                break;
            }
            _ => {}
        }
    }
    let end = end?;
    if rest[end + 1..].trim() != "--startup" {
        return None;
    }
    let path = unescape_desktop_path(&rest[..end])?;
    if !path.is_absolute() {
        return None;
    }
    Some(path)
}

fn unescape_desktop_path(value: &str) -> Option<PathBuf> {
    let mut result = String::new();
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            let escaped = characters.next()?;
            if !matches!(escaped, '\\' | '"' | '`' | '$') {
                return None;
            }
            result.push(escaped);
        } else {
            result.push(character);
        }
    }
    Some(PathBuf::from(result))
}

#[cfg(any(target_os = "macos", test))]
fn macos_entry_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{MACOS_LABEL}.plist"))
}

#[cfg(any(target_os = "macos", test))]
fn macos_status(home: &Path) -> AppResult<AutostartStatus> {
    let path = macos_entry_path(home);
    let executable = match read_entry(&path)? {
        Some(content) => parse_launch_agent(&content),
        None => None,
    };
    Ok(AutostartStatus {
        registered: executable.is_some(),
        enabled: executable.as_ref().is_some_and(|path| path.is_file()),
        executable,
        entry_path: Some(path),
    })
}

#[cfg(any(target_os = "macos", test))]
fn macos_set(home: &Path, executable: &Path) -> AppResult<AutostartStatus> {
    let path = macos_entry_path(home);
    crate::atomic_write_bytes(&path, render_launch_agent(executable).as_bytes(), 0o600)?;
    macos_status(home)
}

#[cfg(any(target_os = "macos", test))]
fn macos_unset(home: &Path) -> AppResult<AutostartStatus> {
    remove_entry_if_present(&macos_entry_path(home))?;
    macos_status(home)
}

#[cfg(any(target_os = "macos", test))]
fn render_launch_agent(executable: &Path) -> String {
    let executable = xml_escape(&executable.to_string_lossy());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{MACOS_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{executable}</string>\n    <string>--startup</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n  <key>ProcessType</key>\n  <string>Interactive</string>\n</dict>\n</plist>\n"
    )
}

#[cfg(any(target_os = "macos", test))]
fn parse_launch_agent(content: &str) -> Option<PathBuf> {
    if xml_string_after_key(content, "Label")? != MACOS_LABEL
        || !xml_true_after_key(content, "RunAtLoad")?
    {
        return None;
    }
    let key = format!("<key>{}</key>", "ProgramArguments");
    let rest = content.split_once(&key)?.1.trim_start();
    let rest = rest.strip_prefix("<array>")?.trim_end();
    let array = rest.split_once("</array>")?.0;
    let mut remaining = array.trim();
    let mut arguments = Vec::new();
    while !remaining.is_empty() {
        let value = remaining.strip_prefix("<string>")?;
        let end = value.find("</string>")?;
        arguments.push(unescape_xml(&value[..end])?);
        remaining = value[end + "</string>".len()..].trim();
    }
    if arguments.len() != 2 || arguments[1] != "--startup" {
        return None;
    }
    let path = PathBuf::from(&arguments[0]);
    if !path.is_absolute() || arguments[0].chars().any(char::is_control) {
        return None;
    }
    Some(path)
}

#[cfg(any(target_os = "macos", test))]
fn xml_string_after_key(content: &str, key: &str) -> Option<String> {
    let marker = format!("<key>{key}</key>");
    let rest = content.split_once(&marker)?.1.trim_start();
    let rest = rest.strip_prefix("<string>")?;
    let end = rest.find("</string>")?;
    unescape_xml(&rest[..end])
}

#[cfg(any(target_os = "macos", test))]
fn xml_true_after_key(content: &str, key: &str) -> Option<bool> {
    let marker = format!("<key>{key}</key>");
    let rest = content.split_once(&marker)?.1.trim_start();
    rest.strip_prefix("<true/>").map(|_| true)
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(any(target_os = "macos", test))]
fn unescape_xml(value: &str) -> Option<String> {
    let mut result = String::new();
    let mut remaining = value;
    while let Some(index) = remaining.find('&') {
        result.push_str(&remaining[..index]);
        let rest = &remaining[index + 1..];
        let end = rest.find(';')?;
        match &rest[..end] {
            "amp" => result.push('&'),
            "lt" => result.push('<'),
            "gt" => result.push('>'),
            "quot" => result.push('"'),
            "apos" => result.push('\''),
            _ => return None,
        }
        remaining = &rest[end + 1..];
    }
    result.push_str(remaining);
    Some(result)
}

fn read_entry(path: &Path) -> AppResult<Option<String>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::invalid("自启动入口必须是普通文件"));
    }
    if metadata.len() > MAX_ENTRY_BYTES as u64 {
        return Err(AppError::invalid("自启动入口文件过大"));
    }
    let bytes = fs::read(path)?;
    if bytes.len() > MAX_ENTRY_BYTES {
        return Err(AppError::invalid("自启动入口文件过大"));
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| AppError::invalid("自启动入口不是有效 UTF-8"))
}

fn remove_entry_if_present(path: &Path) -> AppResult<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_dir() {
                return Err(AppError::invalid("自启动入口路径是目录"));
            }
            fs::remove_file(path)?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// 保留原 Windows 后端的命令格式与可执行文件名白名单。
pub fn parse_windows_command(command: &str) -> Option<PathBuf> {
    let rest = command.strip_prefix('"')?;
    let end = rest.find('"')?;
    if rest[end + 1..].trim() != "--startup" {
        return None;
    }
    let path = &rest[..end];
    if !is_windows_absolute(path) || !is_allowed_windows_launcher(path) {
        return None;
    }
    Some(PathBuf::from(path))
}

fn is_windows_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    Path::new(path).is_absolute()
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
        || (path.starts_with("\\\\") && path.len() > 2)
}

fn is_allowed_windows_launcher(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    [
        "nekocontrolcenter.exe",
        "nekocontrolcenter.center.exe",
        "lyricisland.exe",
        "neko-control-center.exe",
        "neko-control-center-app.exe",
        "neko_control_center_app.exe",
    ]
    .iter()
    .any(|candidate| lower == *candidate)
        || (lower.starts_with("nekocontrolcenter-")
            && lower.len() > "nekocontrolcenter-.exe".len()
            && lower.ends_with(".exe"))
        || (lower.starts_with("dotisle-")
            && lower.len() > "dotisle-.exe".len()
            && lower.ends_with(".exe"))
}

#[cfg(windows)]
fn windows_command(executable: &Path) -> AppResult<String> {
    let path = executable
        .to_str()
        .ok_or_else(|| AppError::invalid("启动路径不是有效 UTF-8"))?;
    let command = format!("\"{path}\" --startup");
    if parse_windows_command(&command).is_none() {
        return Err(AppError::invalid("启动程序路径或文件名无效"));
    }
    if command.encode_utf16().count() > 260 {
        return Err(AppError::invalid("程序路径太长，无法注册登录启动"));
    }
    Ok(command)
}

#[cfg(windows)]
mod windows_backend {
    use super::*;
    use std::io;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    fn read_value(key: &RegKey, name: &str) -> io::Result<Option<String>> {
        match key.get_value::<String, _>(name) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn restore_value(key: &RegKey, name: &str, previous: Option<String>) -> io::Result<()> {
        match previous {
            Some(value) => key.set_value(name, &value),
            None => match key.delete_value(name) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            },
        }
    }

    pub(super) fn status_at(key_path: &str) -> AppResult<AutostartStatus> {
        let key = match RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(key_path, winreg::enums::KEY_READ)
        {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(AutostartStatus::default())
            }
            Err(error) => return Err(error.into()),
        };
        let command = read_value(&key, WINDOWS_RUN_VALUE)?
            .or_else(|| read_value(&key, WINDOWS_LEGACY_RUN_VALUE).ok().flatten());
        let executable = command.and_then(|command| parse_windows_command(&command));
        Ok(AutostartStatus {
            registered: executable.is_some(),
            enabled: executable.as_ref().is_some_and(|path| path.is_file()),
            executable,
            entry_path: None,
        })
    }

    pub(super) fn set_at(key_path: &str, executable: &Path) -> AppResult<AutostartStatus> {
        let command = windows_command(executable)?;
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(key_path)?;
        let previous = read_value(&key, WINDOWS_RUN_VALUE)?;
        let legacy = read_value(&key, WINDOWS_LEGACY_RUN_VALUE)?;
        let result = (|| -> io::Result<()> {
            key.set_value(WINDOWS_RUN_VALUE, &command)?;
            match key.delete_value(WINDOWS_LEGACY_RUN_VALUE) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            Ok(())
        })();
        if let Err(error) = result {
            let _ = restore_value(&key, WINDOWS_RUN_VALUE, previous);
            let _ = restore_value(&key, WINDOWS_LEGACY_RUN_VALUE, legacy);
            return Err(error.into());
        }
        status_at(key_path)
    }

    pub(super) fn unset_at(key_path: &str) -> AppResult<AutostartStatus> {
        let key = match RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(key_path, winreg::enums::KEY_SET_VALUE)
        {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(AutostartStatus::default())
            }
            Err(error) => return Err(error.into()),
        };
        let previous = read_value(&key, WINDOWS_RUN_VALUE)?;
        let legacy = read_value(&key, WINDOWS_LEGACY_RUN_VALUE)?;
        let result = (|| -> io::Result<()> {
            for name in [WINDOWS_RUN_VALUE, WINDOWS_LEGACY_RUN_VALUE] {
                match key.delete_value(name) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            let _ = restore_value(&key, WINDOWS_RUN_VALUE, previous);
            let _ = restore_value(&key, WINDOWS_LEGACY_RUN_VALUE, legacy);
            return Err(error.into());
        }
        status_at(key_path)
    }
}

#[cfg(windows)]
use windows_backend::{
    set_at as windows_set_at, status_at as windows_status_at, unset_at as windows_unset_at,
};

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(windows)]
    use std::time::{SystemTime, UNIX_EPOCH};

    fn executable(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::write(&path, b"not-executed").unwrap();
        path
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_round_trip_uses_temp_home_and_private_atomic_file() {
        let temporary = tempfile::tempdir().unwrap();
        let executable = executable(temporary.path(), "Neko Control Center");
        let manager = AutostartManager::new(temporary.path());
        assert!(!manager.status().unwrap().registered);
        let status = manager.set(&executable).unwrap();
        assert!(status.registered && status.enabled);
        assert_eq!(status.executable.as_deref(), Some(executable.as_path()));
        let entry = linux_entry_path(temporary.path());
        assert_eq!(
            fs::metadata(&entry).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(parse_linux_entry(&fs::read_to_string(&entry).unwrap()).is_some());
        assert_eq!(fs::read_dir(entry.parent().unwrap()).unwrap().count(), 1);
        let status = manager.unset().unwrap();
        assert!(!status.registered && !status.enabled);
        assert!(!entry.exists());
    }

    #[test]
    fn macos_round_trip_uses_temp_home_and_escapes_xml() {
        let temporary = tempfile::tempdir().unwrap();
        let executable = executable(temporary.path(), "Neko & Control Center");
        let status = macos_set(temporary.path(), &executable).unwrap();
        let entry = macos_entry_path(temporary.path());
        let content = fs::read_to_string(&entry).unwrap();
        assert!(content.contains("Neko &amp; Control Center"));
        assert_eq!(
            parse_launch_agent(&content).as_deref(),
            Some(executable.as_path()),
            "generated LaunchAgent: {content}"
        );
        assert!(
            status.registered && status.enabled,
            "status: {status:?}; LaunchAgent: {content}"
        );
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&entry).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!macos_unset(temporary.path()).unwrap().registered);
        assert!(!entry.exists());
    }

    #[test]
    fn malformed_entries_are_not_reported_as_enabled() {
        assert!(parse_linux_entry(
            "[Desktop Entry]\nType=Application\nExec=\"/tmp/a\" --startup --extra\n"
        )
        .is_none());
        assert!(parse_launch_agent("<plist><dict></dict></plist>").is_none());
        let temporary = tempfile::tempdir().unwrap();
        let entry = macos_entry_path(temporary.path());
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"not a plist").unwrap();
        assert!(!macos_status(temporary.path()).unwrap().registered);
    }

    #[test]
    fn windows_parser_preserves_legacy_registration_contract() {
        assert_eq!(
            parse_windows_command("\"C:\\Apps\\NekoControlCenter.exe\" --startup"),
            Some(PathBuf::from("C:\\Apps\\NekoControlCenter.exe"))
        );
        assert!(parse_windows_command("\"C:\\Apps\\LyricIsland.exe\" --startup").is_some());
        assert!(parse_windows_command("\"C:\\Apps\\DotIsle-2.0.0.exe\" --startup").is_some());
        assert!(parse_windows_command("\"C:\\Apps\\Other.exe\" --startup").is_none());
        assert!(
            parse_windows_command("\"C:\\Apps\\NekoControlCenter.exe\" --startup --extra")
                .is_none()
        );
        assert!(parse_windows_command("C:\\Apps\\NekoControlCenter.exe --startup").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_registry_round_trip_uses_scratch_key() {
        struct Scratch(String);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = RegKey::predefine(HKEY_CURRENT_USER).delete_subkey_tree(&self.0);
            }
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let key_path = format!("Software\\NekoControlCenterServicesTests\\{}", nonce);
        let scratch = Scratch(key_path.clone());
        let temporary = tempfile::tempdir().unwrap();
        let executable = executable(temporary.path(), "NekoControlCenter.exe");
        assert!(!windows_status_at(&key_path).unwrap().registered);
        assert!(windows_set_at(&key_path, &executable).unwrap().enabled);
        assert!(!windows_unset_at(&key_path).unwrap().registered);
        drop(scratch);
    }
}
