//! 只读 IMAP、MIME 清理与验证码提取。凭据只通过调用方安全存储读取。
use chrono::{DateTime, Utc};
use mailparse::{MailHeaderMap, ParsedMail};
use neko_control_center_core::AppError;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt::{Debug, Formatter};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::rustls::{ClientConfig as RustlsConfig, RootCertStore};
use tokio_rustls::TlsConnector;

pub const MAX_MESSAGE_BYTES: usize = 48 * 1024;
pub const POLL_INTERVAL: Duration = Duration::from_secs(60);
/// 每次轮询最多请求、接收 20 封未读邮件。
pub const MAX_FETCH_MESSAGES: usize = 20;
const MAX_LINE_BYTES: usize = MAX_MESSAGE_BYTES * 2;
const MAX_RESPONSE_BYTES: usize = MAX_MESSAGE_BYTES * MAX_FETCH_MESSAGES + 64 * 1024;
const LINE_READ_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MailProvider {
    Qq,
    Mail163,
    Mail126,
    Gmail,
}

impl MailProvider {
    pub const ALL: [Self; 4] = [Self::Qq, Self::Mail163, Self::Mail126, Self::Gmail];
    pub fn label(self) -> &'static str {
        match self {
            Self::Qq => "QQ 邮箱",
            Self::Mail163 => "163 邮箱",
            Self::Mail126 => "126 邮箱",
            Self::Gmail => "Gmail",
        }
    }
    pub fn imap(self) -> (&'static str, u16) {
        match self {
            Self::Qq => ("imap.qq.com", 993),
            Self::Mail163 => ("imap.163.com", 993),
            Self::Mail126 => ("imap.126.com", 993),
            Self::Gmail => ("imap.gmail.com", 993),
        }
    }
}

/// 不序列化、不记录日志。应用应使用系统钥匙串等安全存储实现。
#[derive(Clone, PartialEq, Eq)]
pub struct MailCredentials {
    pub username: String,
    pub password: String,
}
impl Debug for MailCredentials {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("MailCredentials(<已隐藏>")
    }
}

pub trait SecureCredentialStore: Send + Sync {
    fn mail_credentials(&self, provider: MailProvider) -> Option<MailCredentials>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailAccount {
    pub provider: MailProvider,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMail {
    pub uid: u32,
    pub size_bytes: usize,
    pub rfc822: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailSummary {
    pub uid: u32,
    pub subject: String,
    pub from: String,
    pub received_at: Option<DateTime<Utc>>,
    /// 只保留在内存中，绝不写入磁盘或日志。
    pub text: String,
    pub otp_codes: Vec<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailBatch {
    pub messages: Vec<MailSummary>,
    pub next_poll_after_seconds: u64,
}

pub trait MailTransport: Send + Sync + 'static {
    fn fetch_unread(
        &self,
        account: &MailAccount,
        credentials: &MailCredentials,
    ) -> impl std::future::Future<Output = Result<Vec<RawMail>, AppError>> + Send;
}

/// 真实 TLS IMAP 传输。使用 EXAMINE 和 BODY.PEEK，从不设置 Seen 标记。
pub struct TlsImapTransport {
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
}

impl TlsImapTransport {
    pub fn new() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(20),
        }
    }
    fn config() -> Result<RustlsConfig, AppError> {
        let mut roots = RootCertStore::empty();
        for cert in rustls_native_certs::load_native_certs()
            .map_err(|e| AppError::internal(format!("加载系统证书失败：{e}")))?
        {
            roots
                .add(cert)
                .map_err(|e| AppError::internal(format!("加载系统证书失败：{e}")))?;
        }
        Ok(RustlsConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth())
    }
}

impl Default for TlsImapTransport {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_imap(value: &str) -> Result<String, AppError> {
    if value.contains(['\r', '\n', '\0']) {
        return Err(AppError::invalid("IMAP 参数包含非法字符"));
    }
    Ok(format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

impl MailTransport for TlsImapTransport {
    async fn fetch_unread(
        &self,
        account: &MailAccount,
        credentials: &MailCredentials,
    ) -> Result<Vec<RawMail>, AppError> {
        if credentials.username.trim().is_empty() || credentials.password.is_empty() {
            return Err(AppError::invalid("邮箱凭据为空"));
        }
        if account.address.len() > 254 || account.address.contains(['\r', '\n', '\0']) {
            return Err(AppError::invalid("邮箱地址无效"));
        }
        let (host, port) = account.provider.imap();
        let address = format!("{host}:{port}");
        let tcp = tokio::time::timeout(self.connect_timeout, TcpStream::connect(address))
            .await
            .map_err(|_| AppError::new("mail_timeout", "连接邮箱服务器超时"))?
            .map_err(|e| AppError::new("mail_connect", format!("连接邮箱服务器失败：{e}")))?;
        let connector = TlsConnector::from(Arc::new(Self::config()?));
        let domain = rustls_pki_types::ServerName::try_from(host)
            .map_err(|_| AppError::invalid("邮箱服务器域名无效"))?;
        let stream = tokio::time::timeout(self.connect_timeout, connector.connect(domain, tcp))
            .await
            .map_err(|_| AppError::new("mail_tls_timeout", "邮箱 TLS 握手超时"))?
            .map_err(|e| AppError::new("mail_tls", format!("邮箱 TLS 握手失败：{e}")))?;
        let mut reader = BufReader::new(stream);
        let greeting = read_imap_line(&mut reader, self.read_timeout).await?;
        if !greeting.starts_with(b"* OK") {
            return Err(AppError::new("mail_protocol", "邮箱服务器问候无效"));
        }
        let login = sanitize_imap(&credentials.username)?;
        let password = sanitize_imap(&credentials.password)?;
        {
            reader
                .get_mut()
                .write_all(format!("a1 LOGIN {login} {password}\r\n").as_bytes())
                .await
                .map_err(|_| AppError::new("mail_io", "发送邮箱登录命令失败"))?;
        }
        let login_response = imap_command(&mut reader, self.read_timeout, "a1").await?;
        if !contains_bytes(&login_response, b"a1 OK") {
            return Err(AppError::new(
                "mail_auth",
                "邮箱登录失败，请检查安全存储中的凭据",
            ));
        }
        {
            reader
                .get_mut()
                .write_all(b"a2 EXAMINE INBOX\r\n")
                .await
                .map_err(|_| AppError::new("mail_io", "打开只读邮箱失败"))?;
        }
        let examined = imap_command(&mut reader, self.read_timeout, "a2").await?;
        if !contains_bytes(&examined, b"READ-ONLY") {
            return Err(AppError::new("mail_readonly", "邮箱会话未进入只读模式"));
        }
        {
            reader
                .get_mut()
                .write_all(b"a3 UID SEARCH UNSEEN\r\n")
                .await
                .map_err(|_| AppError::new("mail_io", "搜索未读邮件失败"))?;
        }
        let search = imap_command(&mut reader, self.read_timeout, "a3").await?;
        if !contains_bytes(&search, b"a3 OK") {
            return Err(AppError::new("mail_protocol", "未读邮件搜索失败"));
        }
        let uids = parse_imap_search_uids(&String::from_utf8_lossy(&search))?;
        let messages = if uids.is_empty() {
            Vec::new()
        } else {
            let uid_set = uids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",");
            {
                reader
                    .get_mut()
                    .write_all(format!("a4 UID FETCH {uid_set} (UID BODY.PEEK[])\r\n").as_bytes())
                    .await
                    .map_err(|_| AppError::new("mail_io", "请求邮件失败"))?;
            }
            let response = imap_command(&mut reader, self.read_timeout, "a4").await?;
            parse_imap_fetch(&response)?
        };
        // 不执行 STORE/标记已读，不写 EXPUNGE；LOGOUT 仅关闭会话。
        let _ = reader.get_mut().write_all(b"a5 LOGOUT\r\n").await;
        Ok(messages)
    }
}

/// 仅接受 SEARCH 响应中的数字 UID；截取前 20 个，防止扩大后续 FETCH 集合。
fn parse_imap_search_uids(response: &str) -> Result<Vec<u32>, AppError> {
    let mut uids = Vec::new();
    for line in response.lines().filter(|line| line.starts_with("* SEARCH")) {
        for token in line.split_whitespace().skip(2) {
            let uid = token
                .parse::<u32>()
                .map_err(|_| AppError::new("mail_protocol", "未读邮件 UID 无效"))?;
            if !uids.contains(&uid) {
                uids.push(uid);
            }
            if uids.len() == MAX_FETCH_MESSAGES {
                return Ok(uids);
            }
        }
    }
    Ok(uids)
}

async fn read_imap_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    timeout: Duration,
) -> Result<Vec<u8>, AppError> {
    let deadline = std::time::Instant::now() + timeout;
    let mut buffer = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(AppError::new("mail_timeout", "读取邮箱响应超时"));
        }
        let chunk = tokio::time::timeout(remaining, reader.fill_buf())
            .await
            .map_err(|_| AppError::new("mail_timeout", "读取邮箱响应超时"))?
            .map_err(|e| AppError::new("mail_io", format!("读取邮箱响应失败：{e}")))?;
        if chunk.is_empty() {
            return Err(AppError::new("mail_protocol", "邮箱连接在完整响应前关闭"));
        }
        let newline = chunk.iter().position(|byte| *byte == b'\n');
        let available = newline.map(|index| index + 1).unwrap_or(chunk.len());
        let allowed = (MAX_LINE_BYTES + 1).saturating_sub(buffer.len());
        if available >= allowed || (newline.is_none() && buffer.len() + available >= MAX_LINE_BYTES)
        {
            return Err(AppError::new("mail_too_large", "邮箱响应单行超过大小限制"));
        }
        buffer.extend_from_slice(&chunk[..available]);
        reader.consume(available);
        if newline.is_some() {
            break;
        }
    }
    Ok(buffer)
}

/// 一行一行读取并保留 FETCH 字面量；累计大小有硬上限，避免恶意服务器耗尽内存。
async fn imap_command<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    timeout: Duration,
    tag: &str,
) -> Result<Vec<u8>, AppError> {
    let deadline = std::time::Instant::now() + timeout;
    let mut result = Vec::new();
    let mut literal_remaining = 0usize;
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(AppError::new("mail_timeout", "读取邮箱完整响应超时"));
        }
        let line = read_imap_line(reader, LINE_READ_TIMEOUT.min(remaining)).await?;
        if literal_remaining == 0 && line.starts_with(b"*") {
            result.extend_from_slice(&line);
            let protocol = String::from_utf8_lossy(&line);
            if let Some((len, _)) = protocol
                .split_once("{")
                .and_then(|(_, rest)| rest.split_once('}'))
            {
                literal_remaining = len
                    .trim_end_matches("\r\n")
                    .parse::<usize>()
                    .map_err(|_| AppError::new("mail_protocol", "邮件字面量长度无效"))?;
                if literal_remaining > MAX_RESPONSE_BYTES {
                    return Err(AppError::new("mail_too_large", "邮件字面量超过大小限制"));
                }
            }
        } else if literal_remaining > 0 {
            let take = literal_remaining.min(line.len());
            result.extend_from_slice(&line[..take]);
            literal_remaining -= take;
            if literal_remaining == 0 {
                result.extend_from_slice(&line[take..]);
            }
            if literal_remaining > 0 {
                continue;
            }
        } else {
            result.extend_from_slice(&line);
        }
        if result.len() > MAX_RESPONSE_BYTES {
            return Err(AppError::new("mail_too_large", "邮箱响应超过大小限制"));
        }
        if literal_remaining == 0 && line.starts_with(format!("{tag} ").as_bytes()) {
            return Ok(result);
        }
    }
}

pub fn parse_imap_fetch(response: impl AsRef<[u8]>) -> Result<Vec<RawMail>, AppError> {
    let mut messages = Vec::new();
    let mut uids = HashSet::new();
    let mut rest = response.as_ref();
    while let Some(start) = find_bytes(rest, b"* ") {
        rest = &rest[start..];
        let Some(header_end) = find_bytes(rest, b"\r\n") else {
            break;
        };
        let header = String::from_utf8_lossy(&rest[..header_end]);
        let (uid, length) = header
            .split_once(" FETCH (UID ")
            .and_then(|(_, tail)| {
                let (uid, after) = tail.split_once(' ')?;
                let uid = uid.parse::<u32>().ok()?;
                let after = after.strip_prefix("BODY.PEEK[] {")?;
                Some((uid, after.split_once('}')?.0.parse::<usize>().ok()?))
            })
            .ok_or_else(|| AppError::new("mail_protocol", "IMAP FETCH 头无效"))?;
        if length > MAX_MESSAGE_BYTES {
            return Err(AppError::new("mail_too_large", "单封邮件超过大小限制"));
        }
        if messages.len() >= MAX_FETCH_MESSAGES || !uids.insert(uid) {
            return Err(AppError::new(
                "mail_too_many",
                "邮箱响应超过单次轮询数量限制或 UID 重复",
            ));
        }
        let body_start = header_end + 2;
        if body_start + length > rest.len() {
            return Err(AppError::new("mail_protocol", "IMAP 邮件内容不完整"));
        }
        messages.push(RawMail {
            uid,
            size_bytes: length,
            rfc822: rest[body_start..body_start + length].to_vec(),
        });
        rest = &rest[body_start + length..];
    }
    Ok(messages)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    find_bytes(haystack, needle).is_some()
}

pub struct MailService<T: MailTransport, S: SecureCredentialStore> {
    transport: T,
    credentials: Arc<S>,
    dedupe: Arc<std::sync::Mutex<MailDedupe>>,
}
#[derive(Default)]
struct MailDedupe {
    seen: HashSet<String>,
    order: Vec<String>,
}
const DEDUPE_CAPACITY: usize = 256;

impl<T: MailTransport, S: SecureCredentialStore> MailService<T, S> {
    pub fn new(transport: T, credentials: Arc<S>) -> Self {
        Self {
            transport,
            credentials,
            dedupe: Arc::new(std::sync::Mutex::new(MailDedupe::default())),
        }
    }
    pub async fn poll(&self, account: &MailAccount) -> Result<MailBatch, AppError> {
        let credentials = self
            .credentials
            .mail_credentials(account.provider)
            .ok_or_else(|| {
                AppError::new("credentials_unavailable", "安全存储中没有该邮箱的凭据")
            })?;
        let raw = self.transport.fetch_unread(account, &credentials).await?;
        let mut messages = Vec::new();
        let mut dedupe = self
            .dedupe
            .lock()
            .map_err(|_| AppError::internal("邮件去重锁不可用"))?;
        for mail in raw {
            let fingerprint = format!("{:x}", Sha256::digest(&mail.rfc822));
            if dedupe.seen.contains(&fingerprint) {
                continue;
            }
            let summary = parse_mail(mail.uid, &mail.rfc822)?;
            dedupe.seen.insert(fingerprint.clone());
            dedupe.order.push(fingerprint);
            while dedupe.order.len() > DEDUPE_CAPACITY {
                let old = dedupe.order.remove(0);
                dedupe.seen.remove(&old);
            }
            messages.push(summary);
        }
        Ok(MailBatch {
            messages,
            next_poll_after_seconds: POLL_INTERVAL.as_secs(),
        })
    }
}

fn decode_header(raw: &str) -> String {
    mailparse::parse_header(raw.as_bytes())
        .map(|(parsed, _)| parsed.get_value().replace(['\r', '\n'], " "))
        .unwrap_or_else(|_| raw.trim().to_string())
}

pub fn html_to_inert_text(html: &str) -> String {
    let blocked = Regex::new(r"(?is)<(script|style|iframe|object|svg|template)\b[^>]*>.*?</(?:script|style|iframe|object|svg|template)\s*>").unwrap();
    let cleaned = blocked.replace_all(html, " ");
    let stripped = Regex::new(r"(?is)<[^>]*>")
        .unwrap()
        .replace_all(&cleaned, " ");
    let decoded = Regex::new(r"(?i)&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos|nbsp);")
        .unwrap()
        .replace_all(&stripped, |caps: &regex::Captures<'_>| {
            match &caps[1].to_ascii_lowercase()[..] {
                "amp" => "&".into(),
                "lt" => "<".into(),
                "gt" => ">".into(),
                "quot" => "\"".into(),
                "apos" => "'".into(),
                "nbsp" => " ".into(),
                _ if caps[1].starts_with("#x") => u32::from_str_radix(&caps[1][2..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
                _ => caps[1][1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
            }
        });
    decoded
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn mime_part_text(part: &ParsedMail<'_>) -> Option<String> {
    let body = part.get_body().ok()?;
    if part.ctype.mimetype.eq_ignore_ascii_case("text/html") {
        Some(html_to_inert_text(&body))
    } else if part.ctype.mimetype.eq_ignore_ascii_case("text/plain") {
        Some(body)
    } else {
        None
    }
}

/// 优先选择无附件替代正文，避免把 MIME 边界或二进制附件当作正文。
pub fn extract_text(mail: &ParsedMail<'_>) -> String {
    let mut plain = None;
    let mut html = None;
    collect_text(mail, &mut plain, &mut html, 0);
    plain.or(html).unwrap_or_default()
}
fn collect_text(
    mail: &ParsedMail<'_>,
    plain: &mut Option<String>,
    html: &mut Option<String>,
    depth: usize,
) {
    if depth > 12 {
        return;
    }
    if !mail.subparts.is_empty() {
        for sub in &mail.subparts {
            collect_text(sub, plain, html, depth + 1);
        }
    } else if let Some(value) = mime_part_text(mail) {
        if mail.ctype.mimetype.eq_ignore_ascii_case("text/plain") && plain.is_none() {
            *plain = Some(value);
        } else if mail.ctype.mimetype.eq_ignore_ascii_case("text/html") && html.is_none() {
            *html = Some(value);
        }
    }
}

pub fn extract_otp_codes(text: &str) -> Vec<String> {
    let keyword = Regex::new(r"(?i)(验证码|校验码|动态码|安全码|verification\s*code|security\s*code|one[ -]?time\s*(?:password|code)|\botp\b)").unwrap();
    let code = Regex::new(r"(?:^|[^0-9])([0-9]{4,8})(?:[^0-9]|$)").unwrap();
    let mut found = Vec::new();
    for index in 0..text.lines().count() {
        let window = text
            .lines()
            .skip(index.saturating_sub(1))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        if keyword.is_match(&window) {
            for cap in code.captures_iter(&window) {
                let value = cap[1].to_string();
                if !found.contains(&value) {
                    found.push(value);
                }
            }
        }
    }
    found.into_iter().take(8).collect()
}

pub fn parse_mail(uid: u32, bytes: &[u8]) -> Result<MailSummary, AppError> {
    let truncated = bytes.len() > MAX_MESSAGE_BYTES;
    let input = &bytes[..bytes.len().min(MAX_MESSAGE_BYTES)];
    let parsed = mailparse::parse_mail(input)
        .map_err(|e| AppError::new("mail_parse", format!("邮件 MIME 解析失败：{e}")))?;
    let headers = &parsed.headers;
    let subject = headers
        .get_first_header("Subject")
        .map(|h| decode_header(&h.get_value()))
        .unwrap_or_default();
    let from = headers
        .get_first_header("From")
        .map(|h| decode_header(&h.get_value()))
        .unwrap_or_default();
    let received_at = headers.get_first_header("Date").and_then(|h| {
        DateTime::parse_from_rfc2822(h.get_value().trim())
            .ok()
            .map(|t| t.with_timezone(&Utc))
    });
    let text = extract_text(&parsed)
        .chars()
        .take(16 * 1024)
        .collect::<String>();
    let otp_codes = extract_otp_codes(&text);
    Ok(MailSummary {
        uid,
        subject,
        from,
        received_at,
        text,
        otp_codes,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    struct Store;
    impl SecureCredentialStore for Store {
        fn mail_credentials(&self, _: MailProvider) -> Option<MailCredentials> {
            Some(MailCredentials {
                username: "reader@example.com".into(),
                password: "机密".into(),
            })
        }
    }
    struct Transport {
        response: Vec<RawMail>,
    }
    impl MailTransport for Transport {
        fn fetch_unread(
            &self,
            _: &MailAccount,
            _: &MailCredentials,
        ) -> impl Future<Output = Result<Vec<RawMail>, AppError>> + Send {
            let response = self.response.clone();
            async move { Ok(response) }
        }
    }
    #[test]
    fn html_removes_active_content_and_decodes_entities() {
        let text = html_to_inert_text("<p>验证码：123456</p><script>alert('x')</script><style>bad</style><img src=x onerror=evil(1)><a href='javascript:evil()'>链接</a>&amp;&nbsp;完成");
        assert!(text.contains("验证码：123456"));
        assert!(text.contains("链接 & 完成"));
        assert!(!text.contains("script"));
        assert!(!text.contains("onerror"));
        assert!(!text.contains("javascript"));
    }
    #[test]
    fn otp_requires_keyword_and_ignores_long_identifiers() {
        assert_eq!(
            extract_otp_codes("您的验证码是 123456，5 分钟内有效。"),
            vec!["123456"]
        );
        assert!(extract_otp_codes("订单编号 123456789012，请查看").is_empty());
        assert_eq!(
            extract_otp_codes("Your verification code is 908172"),
            vec!["908172"]
        );
        assert!(extract_otp_codes("普通文本 123456").is_empty());
    }
    #[test]
    fn message_limit_marks_truncation() {
        let mut bytes = b"From: a@example.com\r\nSubject: test\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n".to_vec();
        bytes.extend(std::iter::repeat_n(b'x', MAX_MESSAGE_BYTES));
        let mail = parse_mail(1, &bytes).unwrap();
        assert!(mail.truncated);
        assert_eq!(mail.text.chars().count(), 16 * 1024);
    }
    #[test]
    fn imap_fetch_parses_only_peek_literals_and_enforces_size() {
        let response = "* 1 FETCH (UID 1 BODY.PEEK[] {5}\r\nhello\r\n)\r\na3 OK done\r\n";
        let parsed = parse_imap_fetch(response).unwrap();
        assert_eq!(parsed[0].uid, 1);
        assert_eq!(parsed[0].rfc822, b"hello");
        assert_eq!(parsed[0].size_bytes, 5);
        assert!(parse_imap_fetch("* 1 FETCH (UID 1 BODY.PEEK[] {9}\r\nhello").is_err());
        let oversized = format!(
            "* 1 FETCH (UID 1 BODY.PEEK[] {{{}}}\r\n",
            MAX_MESSAGE_BYTES + 1
        );
        assert_eq!(
            parse_imap_fetch(&oversized).unwrap_err().code,
            "mail_too_large"
        );
    }
    #[test]
    fn imap_search_caps_fetch_uids_and_fetch_rejects_excess_or_duplicates() {
        let many = (1..=MAX_FETCH_MESSAGES + 5)
            .map(|uid| uid.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let uids = parse_imap_search_uids(&format!("* SEARCH {many}\r\na3 OK done\r\n")).unwrap();
        assert_eq!(uids.len(), MAX_FETCH_MESSAGES);
        assert_eq!(uids.last(), Some(&(MAX_FETCH_MESSAGES as u32)));
        assert!(parse_imap_search_uids("* SEARCH 1 nope\r\na3 OK done\r\n").is_err());
        let response = (1..=MAX_FETCH_MESSAGES + 1)
            .map(|uid| format!("* {uid} FETCH (UID {uid} BODY.PEEK[] {{1}}\r\nx\r\n)\r\n"))
            .collect::<String>();
        assert!(parse_imap_fetch(&response).is_err());
        assert!(parse_imap_fetch(
            "* 1 FETCH (UID 1 BODY.PEEK[] {1}\r\nx\r\n)\r\n* 2 FETCH (UID 1 BODY.PEEK[] {1}\r\ny\r\n)\r\n"
        )
        .is_err());
    }
    #[tokio::test]
    async fn imap_command_preserves_literal_bytes_and_uses_uid_not_sequence() {
        let wire = b"* 99 FETCH (UID 7 BODY.PEEK[] {8}\r\nabc\r\nde\xff)\r\na4 OK done\r\n";
        let mut reader = BufReader::new(std::io::Cursor::new(wire));
        let header = read_imap_line(&mut reader, Duration::from_secs(1))
            .await
            .unwrap();
        assert_eq!(header, b"* 99 FETCH (UID 7 BODY.PEEK[] {8}\r\n".as_slice());
        let mut reader = BufReader::new(std::io::Cursor::new(wire));
        let response = imap_command(&mut reader, Duration::from_secs(1), "a4")
            .await
            .unwrap();
        let parsed = parse_imap_fetch(&response).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].uid, 7);
        assert_eq!(parsed[0].rfc822, b"abc\r\nde\xff");
    }
    #[tokio::test]
    async fn imap_line_reader_rejects_overlong_lines_without_unbounded_allocation() {
        let bytes = vec![b'x'; MAX_LINE_BYTES + 1];
        let mut reader = BufReader::new(std::io::Cursor::new(bytes));
        let error = read_imap_line(&mut reader, Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(error.code, "mail_too_large");
    }
    #[tokio::test]
    async fn imap_reader_enforces_single_line_and_whole_response_deadlines() {
        let (stalled, _writer) = tokio::io::duplex(64);
        let mut stalled = BufReader::new(stalled);
        let error = read_imap_line(&mut stalled, Duration::from_millis(10))
            .await
            .unwrap_err();
        assert_eq!(error.code, "mail_timeout");
        let (partial, mut writer) = tokio::io::duplex(64);
        let mut partial = BufReader::new(partial);
        writer.write_all(b"* NO waiting\r\n").await.unwrap();
        let error = imap_command(&mut partial, Duration::from_millis(20), "a1")
            .await
            .unwrap_err();
        assert_eq!(error.code, "mail_timeout");
    }
    #[tokio::test]
    async fn dedupe_never_marks_or_persists_body() {
        let mail = RawMail {
            uid: 1,
            size_bytes: 5,
            rfc822: b"From: a@b\r\nSubject: x\r\n\r\nhello".to_vec(),
        };
        let service = MailService::new(
            Transport {
                response: vec![mail],
            },
            Arc::new(Store),
        );
        let account = MailAccount {
            provider: MailProvider::Qq,
            address: "a@b".into(),
        };
        assert_eq!(service.poll(&account).await.unwrap().messages.len(), 1);
        let second = service.poll(&account).await.unwrap();
        assert!(second.messages.is_empty());
        assert_eq!(second.next_poll_after_seconds, 60);
        assert!(format!(
            "{:?}",
            service
                .credentials
                .mail_credentials(MailProvider::Qq)
                .unwrap()
        )
        .contains("已隐藏"));
    }
}
