//! Displays and light controllers.
use crate::platform::{Controller, Display};
use backlight_engine::config::Config;
use serialport::SerialPortType;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::core::PCWSTR;

const VENDOR: u16 = 0x1A86;
const PRODUCT: u16 = 0x7523;

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide.split(|&c| c == 0).next().unwrap_or_default())
}

pub fn displays() -> Vec<Display> {
    let mut paths = vec![];
    // The number can change between asking and reading.
    for _ in 0..3 {
        let (mut p, mut m) = (0, 0);
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m) } != ERROR_SUCCESS {
            return vec![];
        }
        paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        let (pp, mp) = (paths.as_mut_ptr(), modes.as_mut_ptr());
        let done = unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, pp, &mut m, mp, None) };
        paths.truncate(p as usize);
        if done == ERROR_SUCCESS {
            break;
        }
        paths.clear();
    }
    let mut found: Vec<Display> = vec![];
    for (i, path) in paths.iter().enumerate() {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source.header.size = size_of_val(&source) as u32;
        source.header.adapterId = path.sourceInfo.adapterId;
        source.header.id = path.sourceInfo.id;
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        target.header.size = size_of_val(&target) as u32;
        target.header.adapterId = path.targetInfo.adapterId;
        target.header.id = path.targetInfo.id;
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            continue;
        }
        let named = unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0;
        let device = text(&source.viewGdiDeviceName);
        // Mirrored displays share one picture.
        if found.iter().any(|d| d.device == device) {
            continue;
        }
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        let name = PCWSTR(source.viewGdiDeviceName.as_ptr());
        let sized = unsafe { EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool();
        let aspect = if sized && mode.dmPelsHeight > 0 {
            mode.dmPelsWidth as f32 / mode.dmPelsHeight as f32
        } else {
            16.0 / 9.0
        };
        let or = |s: String, other: String| if named && !s.is_empty() { s } else { other };
        found.push(Display {
            id: or(text(&target.monitorDevicePath), device.clone()),
            name: or(text(&target.monitorFriendlyDeviceName), format!("Display {}", i + 1)),
            device,
            aspect,
        });
    }
    found
}

pub fn controllers() -> Vec<Controller> {
    let ports = serialport::available_ports().unwrap_or_default();
    let ours = ports.into_iter().filter_map(|p| match p.port_type {
        SerialPortType::UsbPort(u) if (u.vid, u.pid) == (VENDOR, PRODUCT) => {
            let id = u.serial_number.unwrap_or_default();
            Some(Controller { id: format!("{id}@{}", p.port_name), port: p.port_name })
        }
        _ => None,
    });
    ours.collect()
}

/// The controller is plugged in, but Windows made no port for it.
pub fn driver_missing() -> bool {
    let wanted = format!("USB\\VID_{VENDOR:04X}&PID_{PRODUCT:04X}");
    unsafe {
        let Ok(list) = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT) else { return false };
        let mut found = false;
        for i in 0.. {
            let mut d = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInfo(list, i, &mut d).is_err() {
                break;
            }
            let mut id = [0u16; 256];
            if SetupDiGetDeviceInstanceIdW(list, &d, Some(&mut id), None).is_ok()
                && text(&id).to_uppercase().starts_with(&wanted)
            {
                found = true;
                break;
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(list);
        found
    }
}

/// Only simulated ports need different settings.
pub fn adapt(c: Config) -> Config {
    c
}
