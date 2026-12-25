//! Rusted BG: the window for browsing, importing, editing and applying wallpapers.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chrome;
mod demo;
mod icons;
mod jobs;
mod link;
mod pages;
mod preview;
mod theme;
mod thumbs;
mod widgets;

use eframe::egui_wgpu::{wgpu, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use std::path::PathBuf;

/// Command line: `--demo`, `--page NAME`, and `--capture FILE` (saves a picture of the
/// window after a few seconds and exits; used for documentation).
#[derive(Default)]
pub struct Options {
    pub demo: bool,
    pub page: Option<String>,
    pub capture: Option<PathBuf>,
}

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => options.demo = true,
            "--page" => options.page = args.next(),
            "--capture" => options.capture = args.next().map(PathBuf::from),
            other => eprintln!("unknown option {other}"),
        }
    }
    options
}

fn fail(text: &str) {
    log::error!("{text}");
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Rusted BG").set_description(text).show();
}

fn main() {
    let options = options();
    let paths = match if options.demo { demo::paths() } else { storage::Paths::system() } {
        Ok(paths) => paths,
        Err(e) => return fail(&format!("Rusted BG cannot open its storage folder.\n\n{e:#}")),
    };
    platform::logging::init(&paths.data.join("manager.log"));
    let name = if options.demo { "rusted-bg-manager-demo" } else { "rusted-bg-manager" };
    let Some(_instance) = platform::SingleInstance::acquire(name) else {
        return fail("Rusted BG is already open.");
    };
    let mut create = WgpuSetupCreateNew::without_display_handle();
    create.instance_descriptor.backends = wgpu::Backends::DX12;
    create.power_preference = wgpu::PowerPreference::LowPower;
    // The default reserves GPU memory in large blocks, which an app like this never fills.
    let defaults = create.device_descriptor.clone();
    create.device_descriptor =
        std::sync::Arc::new(move |adapter| wgpu::DeviceDescriptor { memory_hints: wgpu::MemoryHints::MemoryUsage, ..defaults(adapter) });
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rusted BG")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([880.0, 560.0])
            .with_icon(app::window_icon())
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(create), ..Default::default() },
        persist_window: false,
        ..Default::default()
    };
    let result = eframe::run_native("Rusted BG", native, Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, options)?))));
    if let Err(e) = result {
        fail(&format!("Rusted BG cannot open its window. A graphics driver with DirectX 12 support is needed.\n\n{e}"));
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
