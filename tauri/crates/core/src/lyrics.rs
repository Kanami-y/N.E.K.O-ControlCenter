use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_LYRIC_FILE_BYTES: u64 = 1024 * 1024;
pub const MAX_LYRIC_LINES: usize = 5000;
pub const MAX_LYRIC_LINE_CHARS: usize = 4096;
pub const MAX_SCAN_FILES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub at_ms: Option<u64>,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsDocument {
    pub lines: Vec<LyricLine>,
    pub timed: bool,
}

impl LyricsDocument {
    pub fn active_line_at(&self, position_ms: u64) -> Option<&LyricLine> {
        self.lines.first()?;
        if !self.timed {
            return self.lines.first();
        }
        let timed: Vec<&LyricLine> = self
            .lines
            .iter()
            .filter(|line| line.at_ms.is_some())
            .collect();
        if timed.is_empty() {
            return None;
        }
        let index = timed.partition_point(|line| line.at_ms.unwrap_or(0) <= position_ms);
        Some(timed[index.saturating_sub(1)])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricFile {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
}

/// Parse LRC timestamps and metadata.  Plain text is retained as one unsynced
/// lyric block rather than inventing timing information.
pub fn parse_lyrics(input: &str) -> AppResult<LyricsDocument> {
    if input.len() > MAX_LYRIC_FILE_BYTES as usize {
        return Err(AppError::invalid("歌词文件不能超过 1 MiB"));
    }
    let normalized = input
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut lines = Vec::new();
    let mut timed_count = 0usize;
    let mut plain = Vec::new();
    let mut offset_ms = 0i64;

    for raw in normalized.lines().take(MAX_LYRIC_LINES + 1) {
        if lines.len() >= MAX_LYRIC_LINES || plain.len() >= MAX_LYRIC_LINES {
            return Err(AppError::invalid("歌词不能超过 5000 行"));
        }
        let mut rest = raw.trim();
        if rest.is_empty() {
            continue;
        }
        let mut timestamps = Vec::new();
        let mut metadata_only = false;
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close];
            if let Some(value) = tag.strip_prefix("offset:") {
                offset_ms = value
                    .parse::<i64>()
                    .map_err(|_| AppError::invalid("LRC offset 标签必须是整数毫秒"))?;
                metadata_only = true;
            } else if let Some(timestamp) = parse_timestamp(tag) {
                timestamps.push(timestamp);
            } else if tag.len() >= 2 && tag.as_bytes()[1] == b':' {
                metadata_only = true;
            } else {
                break;
            }
            rest = rest[close + 1..].trim_start();
        }
        let text = normalize_line(rest);
        if text.is_empty() {
            continue;
        }
        if timestamps.is_empty() {
            if metadata_only {
                continue;
            }
            plain.push(text);
            continue;
        }
        timed_count += timestamps.len();
        for timestamp in timestamps {
            lines.push(LyricLine {
                at_ms: Some(timestamp),
                text: text.clone(),
            });
        }
    }

    if timed_count == 0 {
        return Ok(LyricsDocument {
            lines: if plain.is_empty() {
                Vec::new()
            } else {
                vec![LyricLine {
                    at_ms: None,
                    text: plain.join("\n"),
                }]
            },
            timed: false,
        });
    }

    for line in &mut lines {
        if let Some(at) = line.at_ms {
            line.at_ms = Some(apply_offset(at, offset_ms));
        }
    }
    lines.sort_by_key(|line| line.at_ms.unwrap_or(0));
    lines.dedup_by(|a, b| a.at_ms == b.at_ms && a.text == b.text);
    Ok(LyricsDocument { lines, timed: true })
}

/// Apply a user offset without allowing negative timestamps to wrap.
pub fn normalize_lyrics(input: &str, offset_ms: i64) -> AppResult<LyricsDocument> {
    if !(-10_000..=10_000).contains(&offset_ms) {
        return Err(AppError::invalid("歌词偏移必须在 -10000 到 10000 毫秒之间"));
    }
    let mut document = parse_lyrics(input)?;
    if offset_ms != 0 {
        for line in &mut document.lines {
            if let Some(at) = line.at_ms {
                line.at_ms = Some(apply_offset(at, offset_ms));
            }
        }
        document.lines.sort_by_key(|line| line.at_ms.unwrap_or(0));
    }
    Ok(document)
}

fn apply_offset(timestamp: u64, offset_ms: i64) -> u64 {
    if offset_ms >= 0 {
        timestamp.saturating_add(offset_ms as u64)
    } else {
        timestamp.saturating_sub(offset_ms.unsigned_abs())
    }
}

fn normalize_line(text: &str) -> String {
    text.trim().chars().take(MAX_LYRIC_LINE_CHARS).collect()
}

fn parse_timestamp(tag: &str) -> Option<u64> {
    let (minutes, seconds) = tag.split_once(':')?;
    let minutes: u64 = minutes.parse().ok()?;
    let seconds: f64 = seconds.parse().ok()?;
    if !seconds.is_finite() || seconds < 0.0 || seconds >= 60.0 || minutes > 86_400 {
        return None;
    }
    Some(minutes * 60_000 + (seconds * 1000.0).round() as u64)
}

pub fn scan_lyric_folder(folder: &Path) -> AppResult<Vec<LyricFile>> {
    let root = folder
        .canonicalize()
        .map_err(|_| AppError::not_found("歌词目录不存在"))?;
    if !root.is_dir() {
        return Err(AppError::invalid("歌词路径必须是目录"));
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        if files.len() >= MAX_SCAN_FILES {
            break;
        }
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        if !matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("lrc" | "txt")
        ) {
            continue;
        }
        let metadata = entry.metadata()?;
        if metadata.len() > MAX_LYRIC_FILE_BYTES {
            continue;
        }
        files.push(LyricFile {
            name: entry.file_name().to_string_lossy().into_owned(),
            path,
            bytes: metadata.len(),
        });
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

pub fn read_lyric_file(path: &Path, allowed_roots: &[PathBuf]) -> AppResult<LyricsDocument> {
    read_lyric_file_with_offset(path, allowed_roots, 0)
}

pub fn read_lyric_file_with_offset(
    path: &Path,
    allowed_roots: &[PathBuf],
    offset_ms: i64,
) -> AppResult<LyricsDocument> {
    if allowed_roots.is_empty() {
        return Err(AppError::new(
            "lyrics_not_configured",
            "请先在设置中添加歌词目录",
        ));
    }
    let canonical = path
        .canonicalize()
        .map_err(|_| AppError::not_found("歌词文件不存在"))?;
    let allowed = allowed_roots.iter().any(|root| {
        root.canonicalize()
            .map(|root| canonical.starts_with(root))
            .unwrap_or(false)
    });
    if !allowed {
        return Err(AppError::new(
            "path_outside_lyric_roots",
            "歌词文件必须位于已配置的歌词目录内",
        ));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(&canonical)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(AppError::invalid("歌词路径必须是普通文件"));
    }
    if metadata.len() > MAX_LYRIC_FILE_BYTES {
        return Err(AppError::invalid("歌词文件不能超过 1 MiB"));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_LYRIC_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_LYRIC_FILE_BYTES {
        return Err(AppError::invalid("歌词文件不能超过 1 MiB"));
    }
    let text = String::from_utf8(bytes).map_err(|_| AppError::invalid("歌词文件必须是 UTF-8"))?;
    normalize_lyrics(&text, offset_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_timestamps_and_metadata() {
        let document =
            parse_lyrics("[ar:artist]\n[00:01.00][00:05.00]第一句\n[00:10.25]第二句\n").unwrap();
        assert!(document.timed);
        assert_eq!(document.lines.len(), 3);
        assert_eq!(document.lines[0].at_ms, Some(1000));
        assert_eq!(document.lines[1].at_ms, Some(5000));
        assert_eq!(document.active_line_at(0).unwrap().text, "第一句");
        assert_eq!(document.active_line_at(6000).unwrap().text, "第一句");
        assert_eq!(document.active_line_at(10_250).unwrap().text, "第二句");
    }

    #[test]
    fn plain_text_is_not_given_fake_timing() {
        let document = parse_lyrics("第一行\n第二行").unwrap();
        assert!(!document.timed);
        assert_eq!(document.lines.len(), 1);
        assert_eq!(document.lines[0].at_ms, None);
        assert_eq!(document.lines[0].text, "第一行\n第二行");
    }

    #[test]
    fn offsets_are_clamped_and_order_is_stable() {
        let document = normalize_lyrics("[00:00.100]早\n[00:02.000]晚", -500).unwrap();
        assert_eq!(document.lines[0].at_ms, Some(0));
        assert_eq!(document.lines[1].at_ms, Some(1500));
        assert!(normalize_lyrics("x", 10_001).is_err());
    }

    #[test]
    fn rejects_malformed_or_oversized_input() {
        assert!(parse_lyrics("[00:99.00]bad").is_ok()); // malformed tag becomes plain text
        assert!(parse_lyrics(&"x".repeat(MAX_LYRIC_FILE_BYTES as usize + 1)).is_err());
        let mut many = String::new();
        for index in 0..5001 {
            many.push_str(&format!("[{:02}:{:02}.00]line\n", index / 60, index % 60));
        }
        assert!(parse_lyrics(&many).is_err());
    }
}
