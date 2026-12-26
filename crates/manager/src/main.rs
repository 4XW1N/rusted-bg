//! Rusted BG: the window for browsing, importing, editing and applying wallpapers.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
#[cfg(windows)]
mod chrome;
#[cfg(target_os = "linux")]
#[path = "chrome_linux.rs"]
mod chrome;
#[cfg(target_os = "macos")]
#[path = "chrome_macos.rs"]
mod chrome;
mod demo;
mod icons;
mod jobs;
mod licenses;
mod link;
mod pages;
mod preview;
mod restart;
#[cfg(any(windows, target_os = "linux"))]
mod setup;
mod theme;
mod thumbs;
mod update;
mod widgets;

use eframe::egui_wgpu::{wgpu, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use std::path::PathBuf;

/// Command line: `--demo`, `--page NAME`, and `--capture FILE` (saves a picture of the
/// window after a few seconds and exits; used for documentation). `--setup` and `--uninstall`
/// open those screens, and `--portable` runs the app without offering to install it (Windows and Linux).
#[derive(Default)]
pub struct Options {
    pub demo: bool,
    pub page: Option<String>,
    pub capture: Option<PathBuf>,
    #[cfg(any(windows, target_os = "linux"))]
    setup: Option<setup::Mode>,
    /// Started by the old version of the app to replace it, and needs no clicks.
    update: bool,
}

pub const GRAPHICS: &str = if cfg!(windows) {
    "DirectX 12"
} else if cfg!(target_os = "macos") {
    "Metal"
} else {
    "Vulkan or OpenGL"
};

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => options.demo = true,
            "--page" => options.page = args.next(),
            "--capture" => options.capture = args.next().map(PathBuf::from),
            #[cfg(any(windows, target_os = "linux"))]
            "--setup" => options.setup = Some(setup::Mode::Install),
            "--update" => {
                #[cfg(any(windows, target_os = "linux"))]
                {
                    options.setup = Some(setup::Mode::Install);
                }
                options.update = true;
            }
            #[cfg(any(windows, target_os = "linux"))]
            "--uninstall" => options.setup = Some(setup::Mode::Uninstall),
            "--portable" => {}
            other => eprintln!("unknown option {other}"),
        }
    }
    options
}

fn fail(text: &str) {
    log::error!("{text}");
    #[cfg(not(windows))]
    eprintln!("{text}");
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Rusted BG").set_description(text).show();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| renderer::FLAGS.contains(&a.as_str())) {
        if let Err(e) = renderer::run(&args) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut options = options();
    // A downloaded copy that is simply opened offers to install itself.
    #[cfg(any(windows, target_os = "linux"))]
    if args.is_empty() && !cfg!(debug_assertions) && setup::can_install() {
        options.setup = Some(setup::Mode::Install);
    }
    let paths = match if options.demo { demo::paths() } else { storage::Paths::system() } {
        Ok(paths) => paths,
        Err(e) => return fail(&format!("Rusted BG cannot open its storage folder.\n\n{e:#}")),
    };
    platform::logging::init(&paths.data.join("manager.log"));
    #[cfg(any(windows, target_os = "linux"))]
    if let Some(mode) = options.setup {
        let update = options.update;
        let Some(_instance) = platform::SingleInstance::acquire("rusted-bg-setup") else {
            return fail("Rusted BG setup is already open.");
        };
        let (title, size) = (if mode == setup::Mode::Install { "Rusted BG setup" } else { "Remove Rusted BG" }, setup::SIZE);
        // `with_maximize_button(false)` keeps the event loop spinning; chrome.rs blocks maximizing instead.
        let viewport = egui::ViewportBuilder::default().with_inner_size([size.0, size.1]).with_resizable(false);
        #[cfg(target_os = "linux")]
        let viewport = viewport.with_app_id(shared::APP_ID).with_decorations(false);
        return open(title, viewport, Box::new(move |cc| Ok(Box::new(setup::Setup::new(cc, mode, update)?))));
    }
    let name = if options.demo { "rusted-bg-manager-demo" } else { "rusted-bg-manager" };
    #[cfg(target_os = "macos")]
    if options.update {
        update::take_over(name, &paths);
    }
    let Some(_instance) = platform::SingleInstance::acquire(name) else {
        return fail("Rusted BG is already open.");
    };
    let viewport = egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_min_inner_size([880.0, 560.0]).with_drag_and_drop(true);
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id(shared::APP_ID).with_decorations(false);
    // The system's own window buttons, on top of a title bar that we draw.
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
    open("Rusted BG", viewport, Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, options)?))));
}

/// Opens a window that draws with the low-power graphics processor and little memory.
fn open(title: &str, viewport: egui::ViewportBuilder, app: eframe::AppCreator<'_>) {
    let mut create = WgpuSetupCreateNew::without_display_handle();
    create.instance_descriptor.backends = if cfg!(windows) {
        wgpu::Backends::DX12
    } else if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else {
        wgpu::Backends::VULKAN | wgpu::Backends::GL
    };
    create.power_preference = wgpu::PowerPreference::LowPower;
    // The default reserves GPU memory in large blocks, which an app like this never fills.
    let defaults = create.device_descriptor.clone();
    create.device_descriptor =
        std::sync::Arc::new(move |adapter| wgpu::DeviceDescriptor { memory_hints: wgpu::MemoryHints::MemoryUsage, ..defaults(adapter) });
    let native = eframe::NativeOptions {
        viewport: viewport.with_title(title).with_icon(app::window_icon()),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(create), ..Default::default() },
        persist_window: false,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(title, native, app) {
        fail(&format!("Rusted BG cannot open its window. A graphics driver with {GRAPHICS} support is needed.\n\n{e}"));
    }
}

/// Rebuilds the program icon from the logo:
/// `cargo test -p manager -- --ignored write_program_icon`
#[test]
#[ignore = "writes assets/logo/rusted-bg.ico"]
fn write_program_icon() {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let frames: Vec<IcoFrame> = [16u32, 24, 32, 48, 64, 128, 256]
        .iter()
        .map(|side| {
            let (pixels, side) = icons::rasterize(icons::Icon::Logo, *side as _);
            IcoFrame::as_png(&pixels, side, side, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/logo/rusted-bg.ico");
    IcoEncoder::new(std::fs::File::create(path).unwrap()).encode_images(&frames).unwrap();
}

/// True when this is the installed copy, which an update replaces without asking again.
fn setup_is_installed() -> bool {
    #[cfg(any(windows, target_os = "linux"))]
    return setup::is_installed_copy();
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}
