use crate::from_wide;
use shared::MonitorInfo;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY};

/// Lists connected monitors in physical pixels, primary first.
pub fn list() -> Vec<MonitorInfo> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the vector passed below, alive for the whole synchronous enumeration.
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(m) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only runs during this call and only touches `handles`.
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize))
    };
    let mut monitors: Vec<MonitorInfo> = handles.into_iter().filter_map(describe).collect();
    monitors.sort_by_key(|m| (!m.primary, m.x, m.y));
    monitors
}

fn describe(handle: HMONITOR) -> Option<MonitorInfo> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize announces the extended structure, so Windows may write all of it.
    unsafe { GetMonitorInfoW(handle, &mut info as *mut _ as *mut MONITORINFO) }.ok().ok()?;
    let (mut dpi, mut dpi_y) = (96, 96);
    // SAFETY: valid monitor handle and out-parameters.
    let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };

    let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    // SAFETY: szDevice is NUL-terminated by GetMonitorInfoW and `device.cb` is set.
    let found = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
    }
    .as_bool();
    let gdi_name = from_wide(&info.szDevice);
    let device_id = if found { from_wide(&device.DeviceID) } else { String::new() };
    let r = info.monitorInfo.rcMonitor;
    let number = gdi_name.trim_start_matches(r"\\.\DISPLAY").to_owned();
    Some(MonitorInfo {
        id: if device_id.is_empty() { gdi_name } else { device_id },
        name: format!("Display {number}"),
        x: r.left,
        y: r.top,
        width: (r.right - r.left).max(1) as u32,
        height: (r.bottom - r.top).max(1) as u32,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        dpi,
    })
}
