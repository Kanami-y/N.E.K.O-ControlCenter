use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const IPC_VERSION: u8 = 1;
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
pub const IPC_READ_TIMEOUT: Duration = Duration::from_secs(5);
pub const IPC_TOTAL_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_CONCURRENT_CONNECTIONS: usize = 32;
pub const WINDOWS_PIPE_PATH: &str = r"\\.\pipe\NekoControlCenter.Native.Settings.v1";
pub const WINDOWS_LEGACY_PIPE_PATH: &str = r"\\.\pipe\LyricIsland.Native.Settings.v1";
pub const SOCKET_FILENAME: &str = "neko-control-center.sock";
pub const LEGACY_SOCKET_FILENAME: &str = "neko-control-center-legacy.sock";

const READ_ONLY_COMMANDS: &[&str] = &[
    "get_state",
    "get_settings",
    "get_capabilities",
    "get_history",
    "list_todos",
    "focus_tick",
    "list_lyrics",
    "read_lyrics",
    "check_updates",
    "get_version",
    "export_settings",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u8,
    pub command: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl From<AppError> for IpcError {
    fn from(value: AppError) -> Self {
        Self {
            code: value.code,
            message: value.message,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub version: u8,
    pub ok: bool,
    pub value: Option<Value>,
    pub error: Option<IpcError>,
}

impl Response {
    pub fn success(value: Value) -> Self {
        Self {
            version: IPC_VERSION,
            ok: true,
            value: Some(value),
            error: None,
        }
    }

    pub fn failure(error: AppError) -> Self {
        Self {
            version: IPC_VERSION,
            ok: false,
            value: None,
            error: Some(error.into()),
        }
    }

    pub fn into_result(self) -> AppResult<Value> {
        if self.ok {
            Ok(self.value.unwrap_or(Value::Null))
        } else {
            let error = self.error.unwrap_or(IpcError {
                code: "ipc_error".into(),
                message: "IPC 返回了未知错误".into(),
            });
            Err(AppError::new(error.code, error.message))
        }
    }
}

pub fn encode_request(request: &Request) -> AppResult<Vec<u8>> {
    validate_command(&request.command)?;
    if request.version != IPC_VERSION {
        return Err(AppError::new(
            "ipc_version_mismatch",
            format!("IPC 版本必须是 {IPC_VERSION}"),
        ));
    }
    encode_frame(request, MAX_REQUEST_BYTES)
}

pub fn decode_request(bytes: &[u8]) -> AppResult<Request> {
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(AppError::new(
            "ipc_request_too_large",
            "IPC 请求超过 16 KiB",
        ));
    }
    let request: Request = serde_json::from_slice(bytes)?;
    validate_command(&request.command)?;
    if request.version != IPC_VERSION {
        return Err(AppError::new(
            "ipc_version_mismatch",
            format!("IPC 版本必须是 {IPC_VERSION}"),
        ));
    }
    Ok(request)
}

pub fn encode_response(response: &Response) -> AppResult<Vec<u8>> {
    encode_frame(response, MAX_RESPONSE_BYTES)
}

pub fn decode_response(bytes: &[u8]) -> AppResult<Response> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(AppError::new(
            "ipc_response_too_large",
            "IPC 响应超过 1 MiB",
        ));
    }
    let response: Response = serde_json::from_slice(bytes)?;
    if response.version != IPC_VERSION {
        return Err(AppError::new(
            "ipc_version_mismatch",
            format!("IPC 版本必须是 {IPC_VERSION}"),
        ));
    }
    if response.ok == response.error.is_some() {
        return Err(AppError::invalid("IPC 响应 ok/error 字段不一致"));
    }
    Ok(response)
}

fn validate_command(command: &str) -> AppResult<()> {
    if command.is_empty()
        || command.len() > 128
        || !command
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(AppError::invalid("IPC command 必须是小写 snake_case"));
    }
    Ok(())
}

fn encode_frame<T: Serialize>(value: &T, limit: usize) -> AppResult<Vec<u8>> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    if bytes.len() > limit {
        return Err(AppError::new("ipc_frame_too_large", "IPC 帧超过大小上限"));
    }
    Ok(bytes)
}

fn read_frame<R: Read>(reader: &mut R, limit: usize, deadline: Instant) -> AppResult<Vec<u8>> {
    let mut frame = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        if Instant::now() >= deadline {
            return Err(ipc_timeout());
        }
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Err(AppError::new(
                "ipc_frame_incomplete",
                "IPC 帧缺少换行符或连接已关闭",
            ));
        }
        if let Some(index) = buffer[..count].iter().position(|byte| *byte == b'\n') {
            let append = index.min(limit.saturating_sub(frame.len()));
            frame.extend_from_slice(&buffer[..append]);
            if frame.len() >= limit {
                return Err(AppError::new("ipc_frame_too_large", "IPC 帧超过大小上限"));
            }
            return Ok(frame);
        }
        if frame.len().saturating_add(count) > limit {
            return Err(AppError::new("ipc_frame_too_large", "IPC 帧超过大小上限"));
        }
        frame.extend_from_slice(&buffer[..count]);
    }
}

fn write_frame<W: Write>(writer: &mut W, bytes: &[u8]) -> AppResult<()> {
    writer.write_all(bytes)?;
    writer.flush()?;
    Ok(())
}

fn ipc_timeout() -> AppError {
    AppError::new("ipc_timeout", "IPC 连接超过总响应时间")
}

fn fits_unix_socket_path(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().len() < 104
}

fn connection_deadline() -> Instant {
    Instant::now() + IPC_TOTAL_TIMEOUT
}

fn is_io_error<T>(result: &AppResult<T>) -> bool {
    result
        .as_ref()
        .err()
        .is_some_and(|error| error.code == "io_error")
}

fn should_retry_read_only(command: &str) -> bool {
    READ_ONLY_COMMANDS.contains(&command)
}

struct ConnectionSlot;

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        ACTIVE_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
    }
}

static ACTIVE_CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

fn try_acquire_connection_slot() -> Option<ConnectionSlot> {
    loop {
        let current = ACTIVE_CONNECTIONS.load(Ordering::Acquire);
        if current >= MAX_CONCURRENT_CONNECTIONS {
            return None;
        }
        if ACTIVE_CONNECTIONS
            .compare_exchange(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            return Some(ConnectionSlot);
        }
    }
}

/// Platform IPC endpoint.  Linux uses XDG_RUNTIME_DIR with a private cache
/// fallback; macOS uses the private per-user TMPDIR directly.
pub fn endpoint_path() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(value) = std::env::var_os("XDG_RUNTIME_DIR") {
            let directory = PathBuf::from(value);
            if directory.is_absolute() {
                let candidate = directory.join(SOCKET_FILENAME);
                if fits_unix_socket_path(&candidate) {
                    return directory.join(SOCKET_FILENAME);
                }
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            let candidate = PathBuf::from(home).join(".cache").join(SOCKET_FILENAME);
            if fits_unix_socket_path(&candidate) {
                return candidate;
            }
        }
        std::env::temp_dir().join(SOCKET_FILENAME)
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(value) = std::env::var_os("TMPDIR") {
            let directory = PathBuf::from(value);
            if directory.is_absolute() {
                let candidate = directory.join(SOCKET_FILENAME);
                if fits_unix_socket_path(&candidate) {
                    return directory.join(SOCKET_FILENAME);
                }
            }
        }
        return std::env::temp_dir().join(SOCKET_FILENAME);
    }
    #[cfg(target_os = "windows")]
    {
        return PathBuf::from(WINDOWS_PIPE_PATH);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        std::env::temp_dir().join(SOCKET_FILENAME)
    }
}

#[cfg(unix)]
mod unix_transport {
    use super::*;
    use std::fs;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};

    pub struct IpcListener {
        listener: UnixListener,
        path: PathBuf,
    }

    pub struct IpcStream {
        stream: UnixStream,
    }

    impl IpcListener {
        pub fn bind() -> AppResult<Self> {
            Self::bind_at(&endpoint_path())
        }

        pub fn bind_at(path: &Path) -> AppResult<Self> {
            if !fits_unix_socket_path(path) {
                return Err(AppError::new(
                    "ipc_path_too_long",
                    "Unix socket 路径超出平台 104 字节上限",
                ));
            }
            let parent = path
                .parent()
                .ok_or_else(|| AppError::invalid("IPC socket 路径没有父目录"))?;
            fs::create_dir_all(parent)?;
            let parent = parent.canonicalize()?;
            let parent_metadata = fs::metadata(&parent)?;
            #[cfg(unix)]
            {
                if parent_metadata.uid() != unsafe { libc::geteuid() }
                    || parent_metadata.permissions().mode() & 0o022 != 0
                {
                    return Err(AppError::new(
                        "unsafe_ipc_directory",
                        "IPC 父目录必须属于当前用户且不能被组或其他用户写入",
                    ));
                }
            }
            let socket_path = parent.join(
                path.file_name()
                    .ok_or_else(|| AppError::invalid("IPC socket 路径无效"))?,
            );
            match fs::symlink_metadata(&socket_path) {
                Ok(metadata) => {
                    if !metadata.file_type().is_socket() {
                        return Err(AppError::new(
                            "unsafe_ipc_path",
                            "IPC 路径已存在且不是 socket",
                        ));
                    }
                    match UnixStream::connect(&socket_path) {
                        Ok(_) => {
                            return Err(AppError::new(
                                "ipc_already_running",
                                "已有控制中心实例正在监听",
                            ));
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::ConnectionRefused
                                    | std::io::ErrorKind::NotFound
                            ) =>
                        {
                            fs::remove_file(&socket_path)?;
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            let listener = UnixListener::bind(&socket_path)?;
            fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
            Ok(Self {
                listener,
                path: socket_path,
            })
        }

        pub fn accept(&self) -> AppResult<IpcStream> {
            let (stream, _) = self.listener.accept()?;
            stream.set_read_timeout(Some(IPC_READ_TIMEOUT))?;
            stream.set_write_timeout(Some(IPC_READ_TIMEOUT))?;
            Ok(IpcStream { stream })
        }

        pub fn local_path(&self) -> PathBuf {
            self.path.clone()
        }
    }

    impl Drop for IpcListener {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    impl IpcStream {
        pub fn same_user(&self) -> bool {
            #[cfg(target_os = "linux")]
            {
                let mut credential: libc::ucred = unsafe { std::mem::zeroed() };
                let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
                let result = unsafe {
                    libc::getsockopt(
                        self.stream.as_raw_fd(),
                        libc::SOL_SOCKET,
                        libc::SO_PEERCRED,
                        (&mut credential as *mut libc::ucred).cast(),
                        &mut length,
                    )
                };
                result == 0 && credential.uid == unsafe { libc::geteuid() }
            }
            #[cfg(target_os = "macos")]
            {
                let mut uid = 0;
                let mut gid = 0;
                return unsafe {
                    libc::getpeereid(self.stream.as_raw_fd(), &mut uid, &mut gid) == 0
                        && uid == libc::geteuid()
                };
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            {
                true
            }
        }

        pub fn read_request(&mut self) -> AppResult<Request> {
            let deadline = connection_deadline();
            decode_request(&read_frame(&mut self.stream, MAX_REQUEST_BYTES, deadline)?)
        }

        pub fn write_response(&mut self, response: &Response) -> AppResult<()> {
            write_frame(&mut self.stream, &encode_response(response)?)
        }
    }

    pub struct IpcClient;

    impl IpcClient {
        pub fn request(command: &str, value: Value) -> AppResult<Value> {
            Self::request_with_paths(
                command,
                value,
                &endpoint_path(),
                &endpoint_path().with_file_name(LEGACY_SOCKET_FILENAME),
            )
        }

        pub(super) fn request_with_paths(
            command: &str,
            value: Value,
            primary_path: &Path,
            legacy_path: &Path,
        ) -> AppResult<Value> {
            let result = Self::request_once_at(command, value.clone(), primary_path);
            if command == "get_state" && result.is_err() {
                if let Ok(state) = Self::request_once_at(command, value.clone(), legacy_path) {
                    return Ok(state);
                }
            }
            if should_retry_read_only(command) && is_io_error(&result) {
                return Self::request_once_at(command, value, primary_path);
            }
            result
        }

        fn request_once_at(command: &str, value: Value, path: &Path) -> AppResult<Value> {
            let deadline = connection_deadline();
            let mut stream = UnixStream::connect(path)?;
            stream.set_read_timeout(Some(
                IPC_READ_TIMEOUT.min(deadline.saturating_duration_since(Instant::now())),
            ))?;
            stream.set_write_timeout(Some(IPC_READ_TIMEOUT))?;
            let request = Request {
                version: IPC_VERSION,
                command: command.into(),
                value,
            };
            write_frame(&mut stream, &encode_request(&request)?)?;
            decode_response(&read_frame(&mut stream, MAX_RESPONSE_BYTES, deadline)?)?.into_result()
        }
    }
}

#[cfg(windows)]
mod windows_transport {
    use super::*;
    use interprocess::local_socket::{ListenerOptions, Stream};

    pub struct IpcListener {
        listener: interprocess::local_socket::Listener,
    }

    pub struct IpcStream {
        stream: Stream,
    }

    impl IpcListener {
        pub fn bind() -> AppResult<Self> {
            // Interprocess creates the named-pipe server.  Restrictive ACLs are
            // applied by Windows' current-user logon security identity for the
            // local pipe; the shipped desktop app targets Linux/macOS.
            let listener = ListenerOptions::new()
                .path(Path::new(WINDOWS_PIPE_PATH))?
                .create_sync()?;
            Ok(Self { listener })
        }

        pub fn accept(&self) -> AppResult<IpcStream> {
            let stream = self.listener.accept()?;
            Ok(IpcStream { stream })
        }

        pub fn local_path(&self) -> PathBuf {
            PathBuf::from(WINDOWS_PIPE_PATH)
        }
    }

    impl IpcStream {
        pub fn same_user(&self) -> bool {
            // The portable IPC contract is enforced with peer credentials on
            // Unix.  Windows remains an abstraction for source compatibility.
            true
        }

        pub fn read_request(&mut self) -> AppResult<Request> {
            decode_request(&read_frame(
                &mut self.stream,
                MAX_REQUEST_BYTES,
                connection_deadline(),
            )?)
        }

        pub fn write_response(&mut self, response: &Response) -> AppResult<()> {
            write_frame(&mut self.stream, &encode_response(response)?)
        }
    }

    pub struct IpcClient;

    impl IpcClient {
        pub fn request(command: &str, value: Value) -> AppResult<Value> {
            Self::request_with_paths(
                command,
                value,
                Path::new(WINDOWS_PIPE_PATH),
                Path::new(WINDOWS_LEGACY_PIPE_PATH),
            )
        }

        pub(super) fn request_with_paths(
            command: &str,
            value: Value,
            primary_path: &Path,
            legacy_path: &Path,
        ) -> AppResult<Value> {
            let result = Self::request_once_at(command, value.clone(), primary_path);
            if command == "get_state" && result.is_err() {
                if let Ok(state) = Self::request_once_at(command, value.clone(), legacy_path) {
                    return Ok(state);
                }
            }
            if should_retry_read_only(command) && is_io_error(&result) {
                return Self::request_once_at(command, value, primary_path);
            }
            result
        }

        fn request_once_at(command: &str, value: Value, path: &Path) -> AppResult<Value> {
            let mut stream = Stream::connect(path)?;
            let request = Request {
                version: IPC_VERSION,
                command: command.into(),
                value,
            };
            write_frame(&mut stream, &encode_request(&request)?)?;
            decode_response(&read_frame(
                &mut stream,
                MAX_RESPONSE_BYTES,
                connection_deadline(),
            )?)
            .into_result()
        }
    }
}

#[cfg(unix)]
pub use unix_transport::{IpcClient, IpcListener, IpcStream};
#[cfg(windows)]
pub use windows_transport::{IpcClient, IpcListener, IpcStream};

pub fn serve<F>(listener: IpcListener, handler: F)
where
    F: Fn(&Request) -> Response + Send + Sync + 'static,
{
    let handler = Arc::new(handler);
    loop {
        match listener.accept() {
            Ok(mut stream) => {
                let Some(_slot) = try_acquire_connection_slot() else {
                    let response = Response::failure(AppError::new(
                        "ipc_busy",
                        "IPC 并发连接已达上限，请稍后重试",
                    ));
                    let _ = stream.write_response(&response);
                    continue;
                };
                let handler = Arc::clone(&handler);
                std::thread::spawn(move || {
                    let deadline = connection_deadline();
                    let response = if !stream.same_user() {
                        Response::failure(AppError::new(
                            "ipc_forbidden",
                            "拒绝非当前用户的 IPC 连接",
                        ))
                    } else {
                        match stream.read_request() {
                            Ok(request) => dispatch_with_deadline(&handler, request, deadline),
                            Err(error) => Response::failure(error),
                        }
                    };
                    if let Err(error) = stream.write_response(&response) {
                        eprintln!("IPC response write failed: {error}");
                    }
                });
            }
            Err(error) => {
                eprintln!("IPC accept failed: {error}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn dispatch_with_deadline<H>(handler: &Arc<H>, request: Request, deadline: Instant) -> Response
where
    H: Fn(&Request) -> Response + Send + Sync + 'static,
{
    let (sender, receiver) = std::sync::mpsc::channel();
    let handler = Arc::clone(handler);
    std::thread::spawn(move || {
        let response = handler(&request);
        let _ = sender.send(response);
    });
    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(response) => response,
        Err(_) => Response::failure(ipc_timeout()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(unix)]
    use std::fs;

    #[test]
    fn request_response_envelopes_round_trip() {
        let request = Request {
            version: IPC_VERSION,
            command: "get_state".into(),
            value: json!({}),
        };
        let encoded = encode_request(&request).unwrap();
        assert_eq!(encoded.last(), Some(&b'\n'));
        assert_eq!(
            decode_request(&encoded[..encoded.len() - 1]).unwrap(),
            request
        );
        let response = Response::success(json!({"ready": true}));
        let encoded = encode_response(&response).unwrap();
        assert_eq!(
            decode_response(&encoded[..encoded.len() - 1]).unwrap(),
            response
        );
        let failure = Response::failure(AppError::invalid("bad input"));
        assert_eq!(failure.into_result().unwrap_err().code, "invalid_input");
    }

    #[test]
    fn rejects_bad_version_command_and_envelope() {
        assert!(decode_request(br#"{"version":2,"command":"get_state","value":{}}"#).is_err());
        assert!(decode_request(br#"{"version":1,"command":"GetState","value":{}}"#).is_err());
        assert!(decode_response(
            br#"{"version":1,"ok":true,"value":null,"error":{"code":"x","message":"x"}}"#
        )
        .is_err());
    }

    #[test]
    fn read_and_dispatch_have_total_deadlines() {
        assert_eq!(
            read_frame(&mut &b"unfinished"[..], MAX_REQUEST_BYTES, Instant::now())
                .unwrap_err()
                .code,
            "ipc_timeout"
        );
        let handler = Arc::new(|_: &Request| {
            std::thread::sleep(Duration::from_millis(30));
            Response::success(Value::Null)
        });
        let request = Request {
            version: IPC_VERSION,
            command: "get_state".into(),
            value: json!({}),
        };
        let response =
            dispatch_with_deadline(&handler, request, Instant::now() + Duration::from_millis(1));
        assert_eq!(response.into_result().unwrap_err().code, "ipc_timeout");
    }

    #[test]
    fn frame_limit_is_enforced_before_newline() {
        let bytes = vec![b'x'; MAX_REQUEST_BYTES + 1];
        assert_eq!(
            read_frame(&mut &bytes[..], MAX_REQUEST_BYTES, connection_deadline())
                .unwrap_err()
                .code,
            "ipc_frame_too_large"
        );
    }

    #[test]
    fn overlay_writes_are_never_retried_or_legacy_fallback_targets() {
        assert!(should_retry_read_only("get_state"));
        assert!(!should_retry_read_only("apply_overlay_settings"));
        assert!(!should_retry_read_only("set_overlay_visible"));
        assert!(is_io_error::<Value>(&Err(AppError::io("offline"))));
        assert!(!is_io_error::<Value>(&Err(AppError::invalid(
            "bad request"
        ))));
    }

    #[cfg(unix)]
    #[test]
    fn unix_get_state_falls_back_to_legacy_socket() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::path::PathBuf::from("/tmp")
            .join(format!("ncc-ipc-legacy-{}-{nonce}", std::process::id()));
        fs_create_private(&directory);
        let primary_path = directory.join("missing.sock");
        let legacy_path = directory.join(LEGACY_SOCKET_FILENAME);
        let listener = IpcListener::bind_at(&legacy_path).unwrap();
        assert_eq!(
            fs::metadata(&legacy_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let server = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            let request = stream.read_request().unwrap();
            assert_eq!(request.command, "get_state");
            stream
                .write_response(&Response::success(json!({"legacy": true})))
                .unwrap();
        });
        let state = super::unix_transport::IpcClient::request_with_paths(
            "get_state",
            json!({}),
            &primary_path,
            &legacy_path,
        )
        .unwrap();
        assert_eq!(state, json!({"legacy": true}));
        server.join().unwrap();
        fs_remove_private(&directory);
    }

    #[cfg(unix)]
    #[test]
    fn unix_get_state_falls_back_after_primary_application_error() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::path::PathBuf::from("/tmp").join(format!(
            "ncc-ipc-primary-error-{}-{nonce}",
            std::process::id()
        ));
        fs_create_private(&directory);
        let primary_path = directory.join("primary.sock");
        let legacy_path = directory.join(LEGACY_SOCKET_FILENAME);
        let primary = IpcListener::bind_at(&primary_path).unwrap();
        let legacy = IpcListener::bind_at(&legacy_path).unwrap();
        let primary_server = std::thread::spawn(move || {
            let mut stream = primary.accept().unwrap();
            let _ = stream.read_request().unwrap();
            stream
                .write_response(&Response::failure(AppError::internal("primary diagnostic")))
                .unwrap();
        });
        let legacy_server = std::thread::spawn(move || {
            let mut stream = legacy.accept().unwrap();
            let _ = stream.read_request().unwrap();
            stream
                .write_response(&Response::success(json!({"legacy": "after-error"})))
                .unwrap();
        });
        let state = super::unix_transport::IpcClient::request_with_paths(
            "get_state",
            json!({}),
            &primary_path,
            &legacy_path,
        )
        .unwrap();
        assert_eq!(state, json!({"legacy": "after-error"}));
        primary_server.join().unwrap();
        legacy_server.join().unwrap();
        fs_remove_private(&directory);
    }

    #[cfg(unix)]
    #[test]
    fn unix_legacy_failure_preserves_primary_io_diagnostic() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::path::PathBuf::from("/tmp").join(format!(
            "ncc-ipc-legacy-error-{}-{nonce}",
            std::process::id()
        ));
        fs_create_private(&directory);
        let primary_path = directory.join("missing.sock");
        let legacy_path = directory.join(LEGACY_SOCKET_FILENAME);
        let listener = IpcListener::bind_at(&legacy_path).unwrap();
        let server = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            let _ = stream.read_request().unwrap();
            stream
                .write_response(&Response::failure(AppError::invalid("legacy diagnostic")))
                .unwrap();
        });
        let error = super::unix_transport::IpcClient::request_with_paths(
            "get_state",
            json!({}),
            &primary_path,
            &legacy_path,
        )
        .unwrap_err();
        assert_eq!(error.code, "io_error");
        server.join().unwrap();
        fs_remove_private(&directory);
    }

    #[cfg(unix)]
    #[test]
    fn unix_socket_serves_one_frame_per_connection() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // macOS temp_dir can already exceed the 104-byte Unix socket limit.
        let directory = std::path::PathBuf::from("/tmp")
            .join(format!("ncc-ipc-{}-{nonce}", std::process::id()));
        fs_create_private(&directory);
        let path = directory.join(SOCKET_FILENAME);
        let listener = IpcListener::bind_at(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let server_path = path.clone();
        let server = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            let request = stream.read_request().unwrap();
            stream
                .write_response(&Response::success(json!({"command": request.command})))
                .unwrap();
            drop(listener);
            server_path
        });
        // The client helper uses the process endpoint, so exercise the same
        // wire format directly against the test socket.
        let mut stream = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let request = Request {
            version: IPC_VERSION,
            command: "get_state".into(),
            value: json!({}),
        };
        write_frame(&mut stream, &encode_request(&request).unwrap()).unwrap();
        let response = decode_response(
            &read_frame(&mut stream, MAX_RESPONSE_BYTES, connection_deadline()).unwrap(),
        )
        .unwrap();
        assert_eq!(response.into_result().unwrap()["command"], "get_state");
        server.join().unwrap();
        fs_remove_private(&directory);
    }

    #[cfg(unix)]
    fn fs_create_private(path: &Path) {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(path).unwrap();
    }

    #[cfg(unix)]
    fn fs_remove_private(path: &Path) {
        std::fs::remove_dir_all(path).unwrap();
    }
}
