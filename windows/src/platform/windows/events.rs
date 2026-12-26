//! Hears from Windows about locking, sleep, displays, shutting down and new devices,
//! through a window that is never shown. Windows does not tell message-only windows.
use backlight_engine::engine::{Engine, Mode};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

static LOCKED: AtomicBool = AtomicBool::new(false);
static ASLEEP: AtomicBool = AtomicBool::new(false);
static DARK: AtomicBool = AtomicBool::new(false);
static TOLD: OnceLock<(Arc<Engine>, fn(bool))> = OnceLock::new();
const CLASS: PCWSTR = w!("BacklightEvents");
/// Sent by a second copy of the app before it quits.
const SHOW: u32 = WM_APP + 1;
const SESSION_LOCK: usize = 7;
const SESSION_UNLOCK: usize = 8;

pub fn awake() -> bool {
    ![&LOCKED, &ASLEEP, &DARK].iter().any(|f| f.load(Relaxed))
}

/// Calls `changed` on the interface thread. It gets true if the window should show.
pub fn watch(engine: Arc<Engine>, changed: fn(bool)) {
    let _ = TOLD.set((engine, changed));
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class =
            WNDCLASSW { lpfnWndProc: Some(hear), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassW(&class);
        let style = WINDOW_STYLE::default();
        let window =
            CreateWindowExW(Default::default(), CLASS, None, style, 0, 0, 0, 0, None, None, Some(module.into()), None);
        let Ok(window) = window else { return };
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(
            HANDLE(window.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
    }
}

extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let engine = TOLD.get().map(|t| &t.0);
    let mut show = false;
    match message {
        WM_WTSSESSION_CHANGE if w.0 == SESSION_LOCK => LOCKED.store(true, Relaxed),
        WM_WTSSESSION_CHANGE if w.0 == SESSION_UNLOCK => LOCKED.store(false, Relaxed),
        WM_POWERBROADCAST => match w.0 as u32 {
            PBT_APMSUSPEND => {
                ASLEEP.store(true, Relaxed);
                // Windows waits for this before it sleeps, and the strip keeps its last colours.
                if let Some(e) = engine {
                    e.set_test(None);
                    e.set_mode(Mode::Off);
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
            }
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => ASLEEP.store(false, Relaxed),
            PBT_POWERSETTINGCHANGE if l.0 != 0 => {
                let s = unsafe { &*(l.0 as *const POWERBROADCAST_SETTING) };
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    DARK.store(s.Data[0] == 0, Relaxed);
                }
            }
            _ => return LRESULT(1),
        },
        WM_ENDSESSION if w.0 != 0 => {
            if let Some(e) = engine {
                e.stop();
            }
            return LRESULT(0);
        }
        WM_DEVICECHANGE | WM_DISPLAYCHANGE => (),
        SHOW => show = true,
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    if let Some((_, changed)) = TOLD.get() {
        let changed = *changed;
        // Later, because this can arrive in the middle of drawing.
        let _ = slint::invoke_from_event_loop(move || changed(show));
    }
    LRESULT(1)
}

/// False if the app is already running. The running copy is asked to show itself.
pub fn is_first() -> bool {
    unsafe {
        // Never closed, so it lasts as long as the app.
        let _held = CreateMutexW(None, false, w!("Local\\dev.allworkdone.backlight"));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(other) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(other), SHOW, WPARAM(0), LPARAM(0));
        }
        false
    }
}
