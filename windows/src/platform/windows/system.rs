//! Start at login, files and links.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Backlight");
const NO_WINDOW: u32 = 0x0800_0000;

pub fn starts_at_login() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

/// Returns whether it worked.
pub fn set_starts_at_login(on: bool) -> bool {
    if !on {
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) } == ERROR_SUCCESS;
    }
    let Ok(app) = std::env::current_exe() else { return false };
    let line = HSTRING::from(format!("\"{}\" --hidden", app.display()));
    let bytes = (line.len() as u32 + 1) * 2;
    let data = Some(line.as_ptr().cast());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, data, bytes) == ERROR_SUCCESS }
}

pub fn data_folder() -> PathBuf {
    std::env::var_os("APPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Backlight")
}

/// Windows 10 and later come with curl, which follows the system's proxy and certificates.
pub fn fetch(url: &str) -> Option<String> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32\\curl.exe");
    let out = Command::new(curl)
        .args(["-fsSL", "--max-time", "20", "-A", "Backlight", url])
        .creation_flags(NO_WINDOW)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn open(link: &str) {
    let _ = Command::new("explorer").arg(link).spawn();
}

/// Puts the app's window in front of others after it is opened from the tray.
pub fn bring_forward() {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
    unsafe {
        // The class keeps it from finding a folder with the same name.
        if let Ok(window) = FindWindowW(w!("Window Class"), w!("Backlight")) {
            let _ = SetForegroundWindow(window);
        }
    }
}
