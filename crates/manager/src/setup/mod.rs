//! The animated setup and uninstaller. The logo assembles from its facets, then the sun of the
//! Neon Horizon wallpaper rises behind it as the real steps finish. Removing plays a sunset.

mod steps;

use crate::app::now;
use crate::chrome;
use crate::icons::{self, Icon};
use crate::preview::ShaderPreview;
use crate::theme::*;
use crate::widgets::{self, Kind};
use egui::*;
use shared::{ProcParams, ShaderId};
use std::path::Path;
use std::sync::mpsc;
use steps::Choices;
pub use steps::{can_install, is_installed_copy};

#[cfg(windows)]
mod words {
    pub const STARTUP: &str = "Start with Windows";
    pub const FOUND: &str = "You can find it in the Start menu.";
    pub const REMOVE: &str = "Your wallpaper stops and Windows shows its own background again.";
    pub const ABOUT: &str = "Live wallpapers for your Windows desktop";
}
#[cfg(not(windows))]
mod words {
    pub const STARTUP: &str = "Start when I sign in";
    pub const FOUND: &str = "You can find it in your app menu. The downloaded file is no longer needed.";
    pub const REMOVE: &str = "Your wallpaper stops and the desktop shows its own background again.";
    pub const ABOUT: &str = "Live wallpapers for your Linux desktop";
}

pub const SIZE: (f32, f32) = (880.0, 620.0);
/// How long an update waits for the app window to close, in seconds.
const PATIENCE: f32 = 20.0;
const LOGO: f32 = 132.0;
/// Where the risen sun stands in the scene, as a share of the window height.
const SUN: f32 = 0.425;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Install,
    Uninstall,
}

enum Event {
    Step(&'static str, f32),
    Done,
    Failed(String),
}

enum State {
    Ready,
    Working(&'static str, f32),
    Done,
    Failed(String),
}

pub struct Setup {
    mode: Mode,
    shaders: ShaderPreview,
    params: ProcParams,
    choices: Choices,
    previous: Option<String>,
    location: String,
    state: State,
    inbox: Option<mpsc::Receiver<Event>>,
    /// Time of the first frame, and of the moment the last animation ended.
    opened: Option<f64>,
    finished: Option<f64>,
    last: f64,
    sun: f32,
    /// The app window has to be closed first.
    blocked: bool,
    /// Installs and opens the app without a click.
    automatic: bool,
    asked: f64,
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
fn ease_both(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Setup {
    pub fn new(cc: &eframe::CreationContext<'_>, mode: Mode, automatic: bool) -> anyhow::Result<Self> {
        let ctx = &cc.egui_ctx;
        install(ctx);
        #[cfg(windows)]
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[cfg(windows)]
        if let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) {
            chrome::install(handle.hwnd.get(), ctx, SIZE);
        }
        let state = cc.wgpu_render_state.as_ref().ok_or_else(|| anyhow::anyhow!("{} is not available", crate::GRAPHICS))?;
        let previous = platform::install::registered_version();
        let installed = previous.is_some();
        Ok(Self {
            mode,
            shaders: ShaderPreview::new(state),
            params: ProcParams::for_shader(ShaderId::NeonHorizon),
            choices: Choices {
                desktop: installed && platform::install::desktop_shortcut().is_ok_and(|p| p.exists()),
                startup: platform::autostart::is_enabled(),
                delete_data: false,
            },
            previous,
            location: steps::folder()?.display().to_string(),
            state: State::Ready,
            inbox: None,
            opened: None,
            finished: None,
            last: 0.0,
            sun: if mode == Mode::Install { 0.0 } else { 1.0 },
            blocked: false,
            automatic,
            asked: 0.0,
        })
    }

    fn start(&mut self, ctx: &Context) {
        self.blocked = steps::window_is_open();
        if self.blocked {
            return;
        }
        let (sender, inbox) = mpsc::channel();
        let (ctx, choices, mode) = (ctx.clone(), self.choices, self.mode);
        self.inbox = Some(inbox);
        self.state = State::Working("Preparing", 0.0);
        std::thread::spawn(move || {
            let send = |event| {
                let _ = sender.send(event);
                ctx.request_repaint();
            };
            let report = |step, done| send(Event::Step(step, done));
            let result = if mode == Mode::Install { steps::install(choices, &report) } else { steps::uninstall(choices, &report) };
            send(result.map_or_else(|e| Event::Failed(format!("{e:#}")), |()| Event::Done));
        });
    }

    /// An update runs by itself. When something is in the way, the usual screen takes over.
    fn proceed(&mut self, ctx: &Context, time: f64, age: f32, since: Option<f32>) {
        if !self.automatic {
            return;
        }
        match self.state {
            State::Ready if age > PATIENCE => self.automatic = false,
            State::Ready if age > 1.6 && time - self.asked > 0.3 => {
                self.asked = time;
                self.start(ctx);
            }
            State::Failed(_) => self.automatic = false,
            State::Done if since.is_some_and(|s| s > 1.4) => {
                self.automatic = false;
                self.open_app(ctx);
            }
            _ => {}
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn open_app(&mut self, ctx: &Context) {
        match steps::installed_exe().and_then(|exe| Ok(std::process::Command::new(exe).spawn()?)) {
            Ok(_) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(e) => self.state = State::Failed(format!("{e:#}")),
        }
    }

    fn receive(&mut self) {
        for event in self.inbox.iter().flat_map(|i| i.try_iter()) {
            self.state = match event {
                Event::Step(step, done) => State::Working(step, done),
                Event::Done => State::Done,
                Event::Failed(e) => {
                    log::error!("{e}");
                    State::Failed(e)
                }
            };
        }
    }

    /// Moves the sun toward the real progress, at a speed the eye can follow.
    fn advance(&mut self, ctx: &Context, time: f64) {
        let step = (time - self.last).clamp(0.0, 0.1) as f32;
        self.last = time;
        let done = match self.state {
            State::Ready | State::Failed(_) => 0.0,
            State::Working(_, done) => done,
            State::Done => 1.0,
        };
        let target = if self.mode == Mode::Install { done } else { 1.0 - done };
        self.sun = self.sun + (target - self.sun).clamp(-step * 0.5, step * 0.5);
        if self.sun != target {
            ctx.request_repaint();
        } else if matches!(self.state, State::Done) && self.finished.is_none() {
            self.finished = Some(time);
        }
    }

    fn scene(&mut self, ui: &Ui, rect: Rect, age: f32) {
        let rise = ease_both(self.sun);
        self.params.brightness = (0.55 + 0.45 * rise) * ease_out(age / 1.2);
        self.shaders.stage = rise;
        self.shaders.show(ui, rect, ShaderId::NeonHorizon, &self.params, true);
        widgets::scrim(ui, Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.58), rect.max), Color32::TRANSPARENT, BACKGROUND.gamma_multiply(0.92), false);
    }

    /// `built` runs from 0 (facets scattered) to 1 (complete logo).
    fn logo(&self, ui: &Ui, center: Pos2, built: f32) {
        const CORNERS: [(f32, f32); 6] = [(32.0, 2.0), (58.0, 17.0), (58.0, 47.0), (32.0, 62.0), (6.0, 47.0), (6.0, 17.0)];
        let scale = LOGO / 64.0;
        // The last part of the way fades from the facets to the drawn logo with its R.
        let whole = ((built - 0.82) / 0.18).clamp(0.0, 1.0);
        if whole < 1.0 {
            for i in 0..6 {
                let t = ease_out((built - i as f32 * 0.055) / 0.5);
                let at = |(x, y): (f32, f32)| vec2(x - 32.0, y - 32.0) * scale;
                let facet = [Vec2::ZERO, at(CORNERS[i]), at(CORNERS[(i + 1) % 6])];
                let middle = (facet[1] + facet[2]) / 3.0;
                let turn = emath::Rot2::from_angle((1.0 - t) * 2.2);
                let shift = middle.normalized() * (1.0 - t) * 260.0;
                let points = facet.iter().map(|p| center + shift + middle + turn * (*p - middle)).collect();
                let color = if i == 1 || i == 2 { Color32::from_rgb(0xC9, 0x52, 0x2A) } else { ACCENT };
                ui.painter().add(Shape::convex_polygon(points, color.gamma_multiply(t), Stroke::NONE));
            }
        }
        if whole > 0.0 {
            icons::paint(ui, Icon::Logo, Rect::from_center_size(center, Vec2::splat(LOGO)), LOGO, Color32::WHITE.gamma_multiply(whole));
        }
    }

    /// One hexagon that opens outward from the logo when the installation is complete.
    fn pulse(&self, ui: &Ui, center: Pos2, t: f32) {
        if !(0.0..1.0).contains(&t) {
            return;
        }
        for delay in [0.0, 0.16] {
            let t = ((t - delay) / (1.0 - delay)).clamp(0.0, 1.0);
            let radius = LOGO * 0.47 * (1.0 + 2.4 * ease_out(t));
            let points = (0..6).map(|i| center + Vec2::angled(std::f32::consts::FRAC_PI_3 * i as f32 - std::f32::consts::FRAC_PI_2) * radius).collect();
            ui.painter().add(Shape::closed_line(points, Stroke::new(2.0, TEXT.gamma_multiply((1.0 - t) * 0.7))));
        }
    }

    fn title_bar(&self, ui: &Ui, rect: Rect) {
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), TITLE_BAR));
        if widgets::caption_button(ui, bar, 2.0, Icon::Minimize, "Minimize", false, false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if widgets::caption_button(ui, bar, 1.0, Icon::Close, "Close", true, false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        #[cfg(target_os = "linux")]
        chrome::fixed_frame(ui, Rect::from_min_max(bar.min, pos2(bar.right() - 2.0 * widgets::CAPTION_BUTTON, bar.bottom())));
        #[cfg(windows)]
        let scale = ui.ctx().pixels_per_point();
        #[cfg(windows)]
        chrome::set_regions(chrome::Regions {
            height: (TITLE_BAR * scale) as i32,
            buttons_left: ((bar.right() - 2.0 * widgets::CAPTION_BUTTON) * scale) as i32,
            maximize: (0, 0),
        });
    }

    fn options(&mut self, ui: &mut Ui) {
        let mut items: Vec<(&str, &mut bool)> = if self.mode == Mode::Install {
            vec![("Desktop shortcut", &mut self.choices.desktop), (words::STARTUP, &mut self.choices.startup)]
        } else {
            vec![("Also delete my library, downloads and settings", &mut self.choices.delete_data)]
        };
        let widths: Vec<f32> = items.iter().map(|(name, _)| 54.0 + ui.painter().layout_no_wrap((*name).into(), body(), TEXT).size().x).collect();
        let gap = 36.0;
        let total = widths.iter().sum::<f32>() + gap * (items.len() - 1) as f32;
        let (row, _) = ui.allocate_exact_size(vec2(total, 24.0), Sense::hover());
        let mut x = row.left();
        for ((name, on), width) in items.iter_mut().zip(widths) {
            let area = Rect::from_min_size(pos2(x, row.top()), vec2(width, 24.0));
            let mut child = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::left_to_right(Align::Center)));
            child.spacing_mut().item_spacing.x = 10.0;
            widgets::toggle(&mut child, on, name);
            child.add(Label::new(RichText::new(*name).font(body()).color(TEXT)).extend());
            x += width + gap;
        }
    }

    /// One or two buttons in the middle of the row. Returns which were clicked.
    fn buttons(ui: &mut Ui, primary: (&str, Kind), secondary: Option<&str>) -> (bool, bool) {
        const WIDTH: f32 = 188.0;
        let count = if secondary.is_some() { 2.0 } else { 1.0 };
        let (row, _) = ui.allocate_exact_size(vec2(WIDTH * count + 10.0 * (count - 1.0), CONTROL), Sense::hover());
        let mut child = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        child.spacing_mut().item_spacing.x = 10.0;
        let first = widgets::button_sized(&mut child, None, primary.0, primary.1, Some(WIDTH)).clicked();
        let second = secondary.is_some_and(|text| widgets::button_sized(&mut child, None, text, Kind::Secondary, Some(WIDTH)).clicked());
        (first, second)
    }

    fn content(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let line = |ui: &mut Ui, text: &str, font: FontId, color: Color32| {
            ui.add(Label::new(RichText::new(text).font(font).color(color)).halign(Align::Center));
        };
        let close = || ctx.send_viewport_cmd(ViewportCommand::Close);
        let install = self.mode == Mode::Install;
        let failure = if let State::Failed(e) = &self.state { Some(e.clone()) } else { None };
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(error) = failure {
            line(ui, if install { "Rusted BG could not be installed" } else { "Rusted BG could not be removed" }, heading(), TEXT);
            line(ui, &error, body(), ERROR);
            ui.add_space(14.0);
            match Self::buttons(ui, ("Try again", Kind::Primary), Some("Close")) {
                (true, _) => self.start(&ctx),
                (_, true) => close(),
                _ => {}
            }
        } else if self.automatic {
            line(ui, &format!("Updating to {}", shared::APP_VERSION), heading(), TEXT);
            let step = match self.state {
                State::Working(step, _) => step,
                State::Done => "Opening Rusted BG",
                _ => "Waiting for the app to close",
            };
            line(ui, step, body(), MUTED);
            ui.add_space(18.0);
            widgets::progress(ui, Some(self.sun), 320.0);
        } else if self.finished.is_some() {
            if install {
                line(ui, "Rusted BG is ready", heading(), TEXT);
                line(ui, words::FOUND, body(), MUTED);
                ui.add_space(14.0);
                if Self::buttons(ui, ("Open Rusted BG", Kind::Primary), None).0 {
                    self.open_app(&ctx);
                }
            } else {
                line(ui, "Rusted BG is removed", heading(), TEXT);
                line(ui, if self.choices.delete_data { "Your library and settings were deleted too." } else { "Your library and settings are kept in case you come back." }, body(), MUTED);
                ui.add_space(14.0);
                if Self::buttons(ui, ("Close", Kind::Primary), None).0 {
                    close();
                }
            }
        } else if let State::Ready = self.state {
            let previous = self.previous.clone();
            let update = previous.as_deref();
            let (title, text) = match (install, update) {
                (false, _) => ("Remove Rusted BG?", words::REMOVE.to_owned()),
                (true, None) => ("Rusted BG", words::ABOUT.to_owned()),
                (true, Some(v)) if v == shared::APP_VERSION => ("Rusted BG", format!("Version {v} is already installed")),
                (true, Some(v)) => ("Update Rusted BG", format!("From version {v} to {}. Your library and settings stay.", shared::APP_VERSION)),
            };
            line(ui, title, heading(), TEXT);
            line(ui, &text, body(), TEXT);
            ui.add_space(8.0);
            self.options(ui);
            ui.add_space(10.0);
            let (primary, secondary) = match (install, update) {
                (false, _) => (("Remove", Kind::Danger), "Cancel"),
                (true, None) => (("Install", Kind::Primary), "Run without installing"),
                (true, Some(v)) if v == shared::APP_VERSION => (("Install again", Kind::Primary), "Open Rusted BG"),
                (true, Some(_)) => (("Update", Kind::Primary), "Run without installing"),
            };
            let (first, second) = Self::buttons(ui, primary, Some(secondary));
            ui.add_space(4.0);
            if self.blocked {
                line(ui, "Rusted BG is open. Close its window, then try again.", body(), ACCENT_HOVER);
            } else {
                line(ui, &self.location, meta(), MUTED);
            }
            if first {
                self.start(&ctx);
            } else if second && !install {
                close();
            } else if second {
                let open = |exe: &Path, args: &[&str]| std::process::Command::new(exe).args(args).spawn();
                let result = if secondary == "Open Rusted BG" { steps::installed_exe().and_then(|e| Ok(open(&e, &[])?)) } else { steps::this_program().and_then(|e| Ok(open(&e, &["--portable"])?)) };
                match result {
                    Ok(_) => close(),
                    Err(e) => self.state = State::Failed(format!("{e:#}")),
                }
            }
        } else {
            let share = if install { self.sun } else { 1.0 - self.sun };
            let step = if let State::Working(step, _) = self.state { step } else { "Finishing" };
            line(ui, if install { "Installing" } else { "Removing" }, heading(), TEXT);
            line(ui, step, body(), MUTED);
            ui.add_space(18.0);
            widgets::progress(ui, Some(share), 320.0);
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let time = now(&ctx);
        self.receive();
        self.advance(&ctx, time);
        let opened = *self.opened.get_or_insert(time);
        let age = (time - opened) as f32;
        let since = self.finished.map(|t| (time - t) as f32);
        self.proceed(&ctx, time, age, since);
        if age < 2.4 || since.is_some_and(|s| s < 2.0) {
            ctx.request_repaint();
        }
        // Half-finished work must not be cut off; it takes a moment at most.
        if matches!(self.state, State::Working(..)) && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        let rect = ui.max_rect();
        self.scene(ui, rect, age);
        let center = pos2(rect.center().x, rect.top() + rect.height() * SUN);
        let built = match (self.mode, since) {
            (Mode::Uninstall, Some(s)) => 1.0 - s / 1.1,
            _ => (age - 0.25) / 1.5,
        };
        if let (Mode::Install, Some(s)) = (self.mode, since) {
            self.pulse(ui, center, s / 1.3);
        }
        self.logo(ui, center, built.clamp(0.0, 1.0));
        self.title_bar(ui, rect);
        let shown = ease_out((age - 1.3) / 0.7);
        if shown > 0.0 {
            let top = rect.top() + rect.height() * 0.68 + (1.0 - shown) * 18.0;
            let area = Rect::from_min_max(pos2(rect.left() + 60.0, top), pos2(rect.right() - 60.0, rect.bottom() - 12.0));
            let mut child = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Center)));
            child.multiply_opacity(shown);
            self.content(&mut child);
        }
    }

    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }
}
