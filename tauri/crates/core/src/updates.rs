use crate::error::{AppError, AppResult};
use atomic_write_file::AtomicWriteFile;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Take, Write};
use std::path::{Path, PathBuf};

pub const REPOSITORY: &str = "Kanami-y/N.E.K.O-ControlCenter";
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Kanami-y/N.E.K.O-ControlCenter/releases/latest";
pub const MAX_UPDATE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_RELEASE_JSON_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    pub html_url: String,
    pub published_at: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub assets: Vec<ReleaseAsset>,
    pub prerelease: bool,
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheck {
    pub current_version: String,
    pub latest: Option<ReleaseInfo>,
    pub update_available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedDownload {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

pub fn check_for_update(current_version: &str) -> AppResult<UpdateCheck> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("NekoControlCenter/{current_version}"))
        .timeout(std::time::Duration::from_secs(12))
        .build()?;
    let response = client.get(LATEST_RELEASE_URL).send()?;
    if !response.status().is_success() {
        return Err(AppError::new(
            "update_http_error",
            format!("GitHub 更新接口返回 HTTP {}", response.status().as_u16()),
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RELEASE_JSON_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_RELEASE_JSON_BYTES {
        return Err(AppError::invalid("GitHub 发布信息超过 1 MiB 上限"));
    }
    let release: ReleaseInfo = serde_json::from_slice(&bytes)?;
    let update_available = is_newer_version(&release.tag_name, current_version);
    Ok(UpdateCheck {
        current_version: current_version.into(),
        latest: Some(release),
        update_available,
        reason: None,
    })
}

pub fn select_platform_asset<'a>(release: &'a ReleaseInfo) -> Option<&'a ReleaseAsset> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let prefixes: &[&str] = match (os, arch) {
        ("linux", "x86_64") => &["linux-x86_64", "linux-amd64", "x86_64-unknown-linux"],
        ("linux", "aarch64") => &["linux-aarch64", "linux-arm64", "aarch64-unknown-linux"],
        ("macos", "x86_64") => &["macos-x86_64", "macos-amd64", "x86_64-apple-darwin"],
        ("macos", "aarch64") => &["macos-aarch64", "macos-arm64", "aarch64-apple-darwin"],
        ("windows", "x86_64") => &["windows-x86_64", "windows-amd64", "x86_64-pc-windows"],
        ("windows", "aarch64") => &["windows-aarch64", "windows-arm64", "aarch64-pc-windows"],
        _ => &[],
    };
    release
        .assets
        .iter()
        .filter(|asset| {
            let name = asset.name.to_ascii_lowercase();
            prefixes.iter().any(|prefix| name.contains(prefix))
        })
        .min_by_key(|asset| extension_rank(&asset.name))
}

fn extension_rank(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".appimage") || lower.ends_with(".dmg") || lower.ends_with(".exe") {
        0
    } else if lower.ends_with(".deb") || lower.ends_with(".msi") {
        1
    } else if lower.ends_with(".tar.gz") {
        2
    } else {
        3
    }
}

/// Compare dotted numeric release versions.  Prerelease suffixes do not count
/// as newer than the same stable version.
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u64> {
        value
            .trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    let candidate = parse(candidate);
    let current = parse(current);
    for index in 0..candidate.len().max(current.len()) {
        let left = candidate.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

pub fn validate_asset_url(value: &str) -> AppResult<()> {
    // URL parsers normalize percent-encoded dot segments before exposing
    // path_segments(), so reject escapes in the original input as well.
    if value.contains('%') {
        return Err(AppError::new(
            "unsafe_update_path",
            "更新下载路径不能包含编码字符",
        ));
    }
    let url = reqwest::Url::parse(value).map_err(|_| AppError::invalid("更新下载地址无效"))?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("github.com" | "objects.githubusercontent.com")
        )
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::new(
            "unsafe_update_url",
            "更新下载仅允许 GitHub 的 HTTPS 地址",
        ));
    }
    if url.path_segments().is_some_and(|segments| {
        segments.into_iter().any(|segment| {
            segment.eq_ignore_ascii_case("..")
                || segment.to_ascii_lowercase().contains("%2e%2e")
                || segment.contains('%')
                || segment.contains(['\\', '\0'])
        })
    }) {
        return Err(AppError::new(
            "unsafe_update_path",
            "更新下载路径不能包含目录跳转",
        ));
    }
    Ok(())
}

pub fn safe_asset_filename(name: &str) -> AppResult<&str> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 180
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(AppError::new("unsafe_asset_name", "更新文件名不安全"));
    }
    Ok(name)
}

pub fn normalize_sha256(value: &str) -> AppResult<String> {
    let normalized = value
        .strip_prefix("sha256:")
        .unwrap_or(value)
        .trim()
        .to_ascii_lowercase();
    if normalized.len() != 64 || !normalized.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::invalid("SHA-256 必须是 64 位十六进制字符串"));
    }
    Ok(normalized)
}

pub fn verify_sha256(bytes: &[u8], expected: &str) -> AppResult<String> {
    let expected = normalize_sha256(expected)?;
    let actual = format!("{:x}", Sha256::digest(bytes));
    if actual != expected {
        return Err(AppError::new(
            "checksum_mismatch",
            "更新文件 SHA-256 校验失败，已拒绝写入正式目录",
        ));
    }
    Ok(actual)
}

/// Download to a temporary file and atomically publish only after SHA-256
/// verification.  The caller must provide a trusted digest; this function never
/// executes the downloaded asset.
pub fn download_verified_asset(
    release: &ReleaseInfo,
    asset: &ReleaseAsset,
    destination_dir: &Path,
    expected_sha256: Option<&str>,
) -> AppResult<VerifiedDownload> {
    validate_asset_url(&asset.browser_download_url)?;
    let filename = safe_asset_filename(&asset.name)?;
    if !release.assets.iter().any(|official| {
        official.name == asset.name && official.browser_download_url == asset.browser_download_url
    }) {
        return Err(AppError::invalid("下载资产不属于最新官方发布"));
    }
    let official_digest = release
        .assets
        .iter()
        .find(|official| {
            official.name == asset.name
                && official.browser_download_url == asset.browser_download_url
        })
        .and_then(|official| official.digest.as_deref())
        .ok_or_else(|| {
            AppError::new(
                "checksum_required",
                "发布资产没有可信 SHA-256，已拒绝下载；请从可信渠道获取摘要",
            )
        })?;
    let expected = normalize_sha256(official_digest)?;
    if let Some(expected_sha256) = expected_sha256 {
        if normalize_sha256(expected_sha256)? != expected {
            return Err(AppError::new(
                "checksum_mismatch",
                "调用方 SHA-256 与官方发布摘要不一致",
            ));
        }
    };
    if asset.size > MAX_UPDATE_BYTES {
        return Err(AppError::invalid("更新文件超过 512 MiB 上限"));
    }
    std::fs::create_dir_all(destination_dir)?;
    let client = reqwest::blocking::Client::builder()
        .user_agent("NekoControlCenter/5.4.0")
        .timeout(std::time::Duration::from_secs(120))
        .build()?;
    let response = client.get(&asset.browser_download_url).send()?;
    validate_asset_url(response.url().as_str())?;
    if !response.status().is_success() {
        return Err(AppError::new(
            "update_download_error",
            format!("更新下载返回 HTTP {}", response.status().as_u16()),
        ));
    }
    let destination = destination_dir.join(filename);
    if response
        .content_length()
        .is_some_and(|length| length > MAX_UPDATE_BYTES)
    {
        return Err(AppError::invalid("更新文件超过 512 MiB 上限"));
    }
    let mut limited: Take<_> = response.take(MAX_UPDATE_BYTES + 1);
    let mut output = AtomicWriteFile::options().open(&destination)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = limited.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total.saturating_add(count as u64);
        if total > MAX_UPDATE_BYTES {
            return Err(AppError::invalid("更新文件超过 512 MiB 上限"));
        }
        hasher.update(&buffer[..count]);
        output.write_all(&buffer[..count])?;
    }
    let actual = format!("{:x}", hasher.finalize());
    if asset.size != 0 && total != asset.size {
        return Err(AppError::new(
            "size_mismatch",
            "更新文件大小与发布信息不一致，临时文件已丢弃",
        ));
    }
    if actual != expected {
        return Err(AppError::new(
            "checksum_mismatch",
            "更新文件 SHA-256 校验失败，临时文件已丢弃",
        ));
    }
    output.commit()?;
    Ok(VerifiedDownload {
        path: destination,
        sha256: actual,
        bytes: total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_real_github_release_shape() {
        let payload = json!({
            "url": "https://api.github.com/repos/Kanami-y/N.E.K.O-ControlCenter/releases/1",
            "assets_url": "https://api.github.com/repos/Kanami-y/N.E.K.O-ControlCenter/releases/1/assets",
            "html_url": "https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/tag/v5.4.0",
            "id": 1,
            "author": {"login": "Kanami-y", "id": 1},
            "tag_name": "v5.4.0",
            "name": null,
            "body": null,
            "published_at": null,
            "prerelease": false,
            "draft": false,
            "assets": [{
                "url": "https://api.github.com/repos/Kanami-y/N.E.K.O-ControlCenter/releases/assets/1",
                "id": 1,
                "name": "N.E.K.O-ControlCenter-5.4.0-linux-arm64.AppImage",
                "browser_download_url": "https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/download/v5.4.0/example.AppImage",
                "size": 1,
                "digest": null
            }]
        });
        let release: ReleaseInfo = serde_json::from_value(payload).unwrap();
        assert_eq!(release.tag_name, "v5.4.0");
        assert!(release.name.is_none());
        assert!(release.body.is_none());
        assert_eq!(release.assets.len(), 1);
    }

    #[test]
    fn version_comparison_is_numeric_and_ignores_prerelease_suffix() {
        assert!(is_newer_version("v5.10.0", "5.9.9"));
        assert!(!is_newer_version("v5.4.0-beta.1", "5.4.0"));
        assert!(!is_newer_version("5.4.0", "5.4.0"));
    }

    #[test]
    fn asset_url_and_filename_reject_traversal() {
        assert!(validate_asset_url("https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/download/v5.4.0/app.AppImage").is_ok());
        assert!(validate_asset_url("http://github.com/app.AppImage").is_err());
        assert!(validate_asset_url("https://evil.example/app.AppImage").is_err());
        assert!(validate_asset_url("https://github.com/a/%2e%2e/app.AppImage").is_err());
        assert!(safe_asset_filename("../app.AppImage").is_err());
        assert!(safe_asset_filename("app\\..\\exe").is_err());
        assert_eq!(
            safe_asset_filename("N.E.K.O-5.4.0.AppImage").unwrap(),
            "N.E.K.O-5.4.0.AppImage"
        );
    }

    #[test]
    fn sha256_verification_is_case_insensitive_and_exact() {
        let bytes = b"neko";
        let expected = "016526330aaf250542e5acc9103d9f663a8a5bb00d1b8607a1b170b6d93d6401";
        assert_eq!(verify_sha256(bytes, expected).unwrap(), expected);
        assert_eq!(
            verify_sha256(bytes, &expected.to_uppercase()).unwrap(),
            expected
        );
        assert!(verify_sha256(b"other", expected).is_err());
        assert!(normalize_sha256("abcd").is_err());
    }

    #[test]
    fn release_assets_are_selected_for_current_platform() {
        let release: ReleaseInfo = serde_json::from_value(json!({
            "tag_name": "v5.4.0",
            "name": "v5.4.0",
            "html_url": "https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/tag/v5.4.0",
            "body": "test",
            "prerelease": false,
            "draft": false,
            "assets": [
                {"name": "windows-x86_64.exe", "browser_download_url": "https://github.com/x", "size": 1, "digest": null},
                {"name": "linux-x86_64.AppImage", "browser_download_url": "https://github.com/x", "size": 1, "digest": null},
                {"name": "linux-aarch64.AppImage", "browser_download_url": "https://github.com/x", "size": 1, "digest": null},
                {"name": "macos-aarch64.dmg", "browser_download_url": "https://github.com/x", "size": 1, "digest": null},
                {"name": "source.tar.gz", "browser_download_url": "https://github.com/x", "size": 1, "digest": null}
            ]
        }))
        .unwrap();
        assert!(select_platform_asset(&release).is_some() || cfg!(not(any(unix, windows))));
    }

    #[test]
    fn caller_digest_cannot_replace_official_release_digest() {
        let digest = "016526330aaf250542e5acc9103d9f663a8a5bb00d1b8607a1b170b6d93d6401";
        let asset = ReleaseAsset {
            name: "linux-aarch64.AppImage".into(),
            browser_download_url: "https://github.com/official/app.AppImage".into(),
            size: 4,
            digest: Some(digest.into()),
        };
        let release = ReleaseInfo {
            tag_name: "v5.4.0".into(),
            name: Some("v5.4.0".into()),
            html_url: "https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/tag/v5.4.0"
                .into(),
            published_at: None,
            body: Some(String::new()),
            assets: vec![asset.clone()],
            prerelease: false,
            draft: false,
        };
        let unrelated = ReleaseAsset {
            name: "other.AppImage".into(),
            ..asset.clone()
        };
        assert_eq!(
            download_verified_asset(&release, &unrelated, Path::new("/tmp"), None)
                .unwrap_err()
                .code,
            "invalid_input"
        );

        assert_eq!(
            download_verified_asset(&release, &asset, Path::new("/tmp"), Some(&"11".repeat(32)))
                .unwrap_err()
                .code,
            "checksum_mismatch"
        );

        let mut missing_digest = release.clone();
        missing_digest.assets[0].digest = None;
        assert_eq!(
            download_verified_asset(&missing_digest, &asset, Path::new("/tmp"), Some(digest))
                .unwrap_err()
                .code,
            "checksum_required"
        );
    }
}
