//! The connected displays. Positions are in points, sizes in real pixels.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFString, CFUUID};
use objc2_core_graphics::{CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError, CGGetActiveDisplayList, CGMainDisplayID};
use objc2_foundation::{ns_string, NSNumber};
use shared::MonitorInfo;
use std::ptr::NonNull;

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFUUID>>;
}

pub(super) fn displays() -> Vec<CGDirectDisplayID> {
    let mut found = [0; 32];
    let mut count = 0;
    // SAFETY: the list has the stated length.
    let result = unsafe { CGGetActiveDisplayList(found.len() as u32, found.as_mut_ptr(), &mut count) };
    if result != CGError::Success {
        return Vec::new();
    }
    found[..(count as usize).min(found.len())].to_vec()
}

/// The same for a display after every restart, unlike its number.
pub(super) fn id_of(display: CGDirectDisplayID) -> String {
    // SAFETY: the function returns an object that we own.
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(display).map(|u| CFRetained::from_raw(u)) };
    uuid.and_then(|u| CFUUID::new_string(None, Some(&u))).map_or_else(|| format!("display-{display}"), |s: CFRetained<CFString>| s.to_string())
}

pub(super) fn screen_of(display: CGDirectDisplayID, main: MainThreadMarker) -> Option<objc2::rc::Retained<NSScreen>> {
    NSScreen::screens(main).iter().find(|screen| {
        let number = screen.deviceDescription().objectForKey(ns_string!("NSScreenNumber"));
        number.and_then(|n| n.downcast::<NSNumber>().ok()).is_some_and(|n| n.as_u32() == display)
    })
}

/// Lists connected monitors, primary first.
pub fn list() -> Vec<MonitorInfo> {
    let main = MainThreadMarker::new();
    let primary = CGMainDisplayID();
    let mut monitors: Vec<MonitorInfo> = displays()
        .into_iter()
        .enumerate()
        .map(|(index, display)| {
            let bounds = CGDisplayBounds(display);
            let mode = CGDisplayCopyDisplayMode(display);
            let points = CGDisplayMode::width(mode.as_deref()).max(1);
            let scale = (CGDisplayMode::pixel_width(mode.as_deref()) as f64 / points as f64).max(1.0);
            // The system tells names on the main thread only.
            let name = main.and_then(|m| screen_of(display, m)).map(|s| s.localizedName().to_string());
            MonitorInfo {
                id: id_of(display),
                name: name.unwrap_or_else(|| format!("Display {}", index + 1)),
                x: bounds.origin.x as i32,
                y: bounds.origin.y as i32,
                width: (bounds.size.width * scale).round() as u32,
                height: (bounds.size.height * scale).round() as u32,
                primary: display == primary,
                dpi: (96.0 * scale).round() as u32,
            }
        })
        .collect();
    monitors.sort_by_key(|m| (!m.primary, m.x, m.y));
    if let Some(first) = monitors.first_mut() {
        first.primary = true;
    }
    monitors
}
