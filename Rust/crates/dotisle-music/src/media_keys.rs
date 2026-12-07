//! Last-resort Windows media-key transport for players that do not expose SMTC
//! or accessibility controls. The runtime still requires a real state change
//! before reporting success.
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};

fn key(code: u16) -> INPUT {
    INPUT {
        r#type: windows::Win32::UI::Input::KeyboardAndMouse::INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(code),
                wScan: 0,
                dwFlags: Default::default(),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub fn send(action: &str) -> Result<(), String> {
    let code = match action {
        "toggle" | "play" | "pause" => 0xB3,
        "previous" => 0xB1,
        "next" => 0xB0,
        _ => return Err("无效的播放操作".into()),
    };
    let down = key(code);
    let mut up = key(code);
    up.Anonymous.ki.dwFlags = KEYEVENTF_KEYUP;
    let inputs = [down, up];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err("系统媒体键发送失败".into());
    }
    Ok(())
}
