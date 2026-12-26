//! Wallpaper windows between the desktop picture and the icons, and what covers them.
//! `Desktop` belongs to the main thread; only `Window` travels to the render thread.

use super::monitors::{displays, id_of, screen_of};
use anyhow::{Context, Result};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
    NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowOcclusionState, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{kCFRunLoopCommonModes, CFDictionary, CFFileDescriptor, CFNumber, CFOptionFlags, CFRetained, CFRunLoop, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID, CGDisplayBounds, CGRectMakeWithDictionaryRepresentation, CGWindowLevelForKey,
    CGWindowLevelKey, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use objc2_foundation::{ns_string, NSActivityOptions, NSDate, NSDefaultRunLoopMode, NSPoint, NSProcessInfo, NSRect};
use objc2_quartz_core::CAMetalLayer;
use shared::MonitorInfo;
use std::ffi::c_void;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A window of another app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppWindow {
    /// Left, top, right, bottom. Not used here: windows are matched to displays in points.
    pub rect: Option<(i32, i32, i32, i32)>,
    /// Ids of the monitors that show it.
    pub monitors: Vec<String>,
    pub maximized: bool,
    pub fullscreen: bool,
    pub focused: bool,
}

#[derive(Default)]
pub struct Changes {
    /// Monitors were added, removed or changed.
    pub layout: bool,
    /// Windows that lost their picture. The system keeps pictures, so this stays empty.
    pub exposed: Vec<Window>,
}

struct Inner {
    layer: Retained<CAMetalLayer>,
    hidden: AtomicBool,
}

// SAFETY: Metal layers may be drawn to from any thread, and nothing else is reached through them.
unsafe impl Send for Inner {}
unsafe impl Sync for Inner {}

/// The part of a wallpaper window that the render thread needs.
#[derive(Clone)]
pub struct Window(Arc<Inner>);

impl PartialEq for Window {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Window {
    /// The `CAMetalLayer`, valid as long as this window.
    pub fn layer(&self) -> *mut c_void {
        Retained::as_ptr(&self.0.layer).cast_mut().cast()
    }

    /// The system enlarges smaller frames.
    pub fn scales_frames(&self) -> bool {
        true
    }

    /// Nothing of the window can be seen, or the screen is off or locked.
    pub fn hidden(&self) -> bool {
        self.0.hidden.load(Ordering::Relaxed)
    }
}

pub struct Desktop {
    main: MainThreadMarker,
    app: Retained<NSApplication>,
    windows: Vec<(Window, Retained<NSWindow>)>,
    monitors: Vec<MonitorInfo>,
    wake: Option<CFRetained<CFFileDescriptor>>,
    /// Keeps the system from slowing the animation down.
    _activity: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

/// The renderer has something to say: leave `wait` through an event of our own.
unsafe extern "C-unwind" fn woken(_: *mut CFFileDescriptor, _: CFOptionFlags, _: *mut c_void) {
    let Some(main) = MainThreadMarker::new() else { return };
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    if let Some(event) = event {
        NSApplication::sharedApplication(main).postEvent_atStart(&event, true);
    }
}

impl Desktop {
    pub fn connect() -> Result<Self> {
        let main = MainThreadMarker::new().context("the desktop needs the main thread")?;
        let app = NSApplication::sharedApplication(main);
        // No icon in the Dock and no menu bar.
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        let activity = NSProcessInfo::processInfo()
            .beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("Drawing the wallpaper"));
        Ok(Self { main, app, windows: Vec::new(), monitors: super::monitors::list(), wake: None, _activity: activity })
    }

    pub fn describe(&self) -> &'static str {
        "macOS desktop"
    }

    pub fn monitors(&self) -> Vec<MonitorInfo> {
        super::monitors::list()
    }

    fn frame_of(&self, monitor: &MonitorInfo) -> Option<(NSRect, f64)> {
        let display = displays().into_iter().find(|d| id_of(*d) == monitor.id)?;
        let screen = screen_of(display, self.main)?;
        Some((screen.frame(), screen.backingScaleFactor()))
    }

    pub fn create_window(&mut self, monitor: &MonitorInfo) -> Result<Window> {
        let (frame, scale) = self.frame_of(monitor).context("the display is gone")?;
        // SAFETY: a plain window; closing it does not free it, so our reference stays valid.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.main),
                frame,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setIgnoresMouseEvents(true);
        window.setCanHide(false);
        window.setHasShadow(false);
        window.setOpaque(true);
        window.setBackgroundColor(Some(&NSColor::blackColor()));

        let layer = CAMetalLayer::new();
        layer.setContentsScale(scale);
        layer.setOpaque(true);
        let view = NSView::initWithFrame(NSView::alloc(self.main), NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
        // In this order the view shows our layer instead of making its own.
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));
        window.setFrame_display(frame, false);
        window.orderFrontRegardless();

        let made = Window(Arc::new(Inner { layer, hidden: AtomicBool::new(false) }));
        self.windows.push((made.clone(), window));
        Ok(made)
    }

    pub fn destroy(&mut self, window: &Window) {
        if let Some(index) = self.windows.iter().position(|(w, _)| w == window) {
            let (_, window) = self.windows.swap_remove(index);
            window.orderOut(None);
            window.close();
        }
    }

    /// The window level keeps the order; only the place can be lost when displays are rearranged.
    pub fn keep_order(&self, windows: &[(Window, MonitorInfo)]) {
        for (window, monitor) in windows {
            let Some((_, native)) = self.windows.iter().find(|(w, _)| w == window) else { continue };
            if let Some((frame, _)) = self.frame_of(monitor) {
                if native.frame() != frame {
                    native.setFrame_display(frame, false);
                }
            }
        }
    }

    /// The windows on the current desktop, without the ones of this program.
    pub fn app_windows(&self) -> Vec<AppWindow> {
        autoreleasepool(|_| {
            let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier());
            let own = std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_owned()));
            let screens: Vec<(String, CGRect, Option<NSRect>)> = displays()
                .into_iter()
                .map(|d| (id_of(d), CGDisplayBounds(d), screen_of(d, self.main).map(|s| s.visibleFrame())))
                .collect();
            let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
            let Some(list) = CGWindowListCopyWindowInfo(options, 0) else { return Vec::new() };
            // SAFETY: the list holds dictionaries with text keys, as documented.
            let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
            let mut found = Vec::new();
            for entry in list.iter() {
                let number = |key: &CFString| entry.get(key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i32()));
                // SAFETY: constants of the system.
                let (layer, owner, bounds) = unsafe { (number(kCGWindowLayer), number(kCGWindowOwnerPID), entry.get(kCGWindowBounds)) };
                // Other layers are menus, the Dock and overlays.
                let (Some(0), Some(pid)) = (layer, owner) else { continue };
                if own.is_some() && super::path_of(pid).and_then(|p| Some(p.file_name()?.to_owned())) == own {
                    continue;
                }
                let mut rect = CGRect::default();
                let known = bounds.as_ref().and_then(|b| b.downcast_ref::<CFDictionary>());
                // SAFETY: writes to the rectangle it is given.
                if known.is_none() || !unsafe { CGRectMakeWithDictionaryRepresentation(known, &mut rect) } {
                    continue;
                }
                let mut window = AppWindow { focused: Some(pid) == front, ..AppWindow::default() };
                for (id, screen, usable) in &screens {
                    if let Some((fullscreen, maximized)) = covers(rect, *screen, usable.map(|u| (u.size.width, u.size.height))) {
                        window.monitors.push(id.clone());
                        window.fullscreen |= fullscreen;
                        window.maximized |= maximized;
                    }
                }
                found.push(window);
            }
            found
        })
    }

    /// Handles system events until something happens or the time is over.
    pub fn wait(&mut self, wake: BorrowedFd, milliseconds: u32) -> Result<Changes> {
        const READABLE: CFOptionFlags = 1;
        if self.wake.is_none() {
            // SAFETY: the socket lives as long as the loop that calls this function.
            let descriptor = unsafe { CFFileDescriptor::new(None, wake.as_raw_fd(), false, Some(woken), std::ptr::null()) };
            let descriptor = descriptor.context("cannot watch for messages")?;
            let source = CFFileDescriptor::new_run_loop_source(None, Some(&descriptor), 0).context("cannot watch for messages")?;
            let run_loop = CFRunLoop::current().context("no run loop")?;
            // SAFETY: a constant of the system.
            run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
            self.wake = Some(descriptor);
        }
        // Reports once, so it is switched on again for every wait.
        if let Some(descriptor) = &self.wake {
            descriptor.enable_call_backs(READABLE);
        }
        autoreleasepool(|_| {
            let mut until = NSDate::dateWithTimeIntervalSinceNow(f64::from(milliseconds) / 1000.0);
            // SAFETY: a constant of the system.
            let mode = unsafe { NSDefaultRunLoopMode };
            while let Some(event) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) {
                self.app.sendEvent(&event);
                // Whatever else is waiting, but no further sleep.
                until = NSDate::distantPast();
            }
        });
        for (window, native) in &self.windows {
            window.0.hidden.store(!native.occlusionState().contains(NSWindowOcclusionState::Visible), Ordering::Relaxed);
        }
        let monitors = super::monitors::list();
        let layout = monitors != self.monitors;
        self.monitors = monitors;
        Ok(Changes { layout, exposed: Vec::new() })
    }
}

/// Whether a window whose middle is on `screen` fills all of it, or all that menu bar and Dock leave.
fn covers(window: CGRect, screen: CGRect, usable: Option<(f64, f64)>) -> Option<(bool, bool)> {
    let edges = |r: CGRect| (r.origin.x, r.origin.y, r.origin.x + r.size.width, r.origin.y + r.size.height);
    let (left, top, right, bottom) = edges(window);
    let (l, t, r, b) = edges(screen);
    let middle = ((left + right) / 2.0, (top + bottom) / 2.0);
    if middle.0 < l || middle.0 >= r || middle.1 < t || middle.1 >= b {
        return None;
    }
    let fullscreen = left <= l && top <= t && right >= r && bottom >= b;
    let maximized = usable.is_some_and(|(w, h)| window.size.width >= w - 1.0 && window.size.height >= h - 1.0);
    Some((fullscreen, maximized))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_foundation::{CGPoint, CGSize};

    #[test]
    fn windows_are_matched_to_their_display() {
        let rect = |x, y, w, h| CGRect::new(CGPoint::new(x, y), CGSize::new(w, h));
        let (first, second) = (rect(0.0, 0.0, 1440.0, 900.0), rect(1440.0, 0.0, 1920.0, 1080.0));
        assert_eq!(covers(second, second, Some((1920.0, 1055.0))), Some((true, true)));
        assert_eq!(covers(second, first, None), None);
        assert_eq!(covers(rect(0.0, 25.0, 1440.0, 805.0), first, Some((1440.0, 805.0))), Some((false, true)));
        assert_eq!(covers(rect(100.0, 100.0, 600.0, 400.0), first, Some((1440.0, 805.0))), Some((false, false)));
    }
}
