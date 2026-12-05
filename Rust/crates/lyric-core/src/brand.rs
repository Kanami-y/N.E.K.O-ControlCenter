//! First-party product identity. Crate and DLL module names intentionally stay
//! unchanged for ABI compatibility.

pub const DISPLAY_NAME: &str = "N.E.K.O 控制中心";
pub const SHORT_NAME: &str = "N.E.K.O";
pub const PRODUCT_ID: &str = "NekoControlCenter";
pub const LEGACY_PRODUCT_ID: &str = "DotIsle";

pub const EXE: &str = "NekoControlCenter.exe";
pub const CENTER_EXE: &str = "NekoControlCenter.Center.exe";
pub const UPDATER_EXE: &str = "NekoControlCenter.Updater.exe";
pub const SETUP_EXE: &str = "NekoControlCenter.Setup.exe";
pub const LEGACY_EXE: &str = "LyricIsland.exe";
pub const LEGACY_CENTER_EXE: &str = "LyricIsland.Center.exe";
pub const LEGACY_UPDATER_EXE: &str = "LyricIsland.Updater.exe";

pub const SETTINGS_PIPE: &str = "NekoControlCenter.Native.Settings.v1";
pub const LEGACY_SETTINGS_PIPE: &str = "LyricIsland.Native.Settings.v1";
pub const ISLAND_MUTEX: &str = r"Local\NekoControlCenter.Native.Vello.v3";
pub const LEGACY_ISLAND_MUTEX: &str = r"Local\LyricIsland.Native.Vello.v3";
pub const DATA_DIRECTORY: &str = "NekoControlCenter";
pub const LEGACY_DATA_DIRECTORY: &str = "DotIsle";
pub const RUNTIME_DIRECTORY: &str = "NekoControlCenter/Runtime";
pub const LEGACY_RUNTIME_DIRECTORY: &str = "LyricIsland/Runtime";
pub const TEMP_PREFIX: &str = "NekoControlCenter";
pub const MAIL_OTP_CONTEXT: &[u8] = b"NekoControlCenter.MailOtp.v1";
pub const LEGACY_MAIL_OTP_CONTEXT: &[u8] = b"DotIsle.MailOtp.v1";

pub const REPOSITORY: &str = "Kanami-y/N.E.K.O-ControlCenter";
pub const RELEASES: &str = "https://github.com/Kanami-y/N.E.K.O-ControlCenter/releases/latest";
pub const RELEASE_MANIFEST: &str =
    "https://raw.githubusercontent.com/Kanami-y/N.E.K.O-ControlCenter/main/Assets/UpdateManifest.json";
pub const USER_AGENT: &str = concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NekoControlCenter/", env!("CARGO_PKG_VERSION"));

/// Product markers are ownership/security checks, not display labels.
pub fn is_owned_product(value: &str) -> bool {
    value == SHORT_NAME || value == PRODUCT_ID || value == LEGACY_PRODUCT_ID
}

pub fn package_stem(version: &str) -> String {
    format!("{PRODUCT_ID}-{version}")
}
