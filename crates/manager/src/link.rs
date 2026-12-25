//! Keeps the wallpaper renderer process in the state the user asked for.
//!
//! Everything runs on its own thread, so a renderer that hangs or crashes never blocks the
//! interface.

use shared::ipc::{pipe_name, DesiredState, RendererStatus, Request, Response};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::ClientOptions;

/// The renderer's own program up to version 0.1.
const OLD_RENDERER: &str = "rusted-bg-renderer.exe";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Stopped,
    Starting,
    Running,
    Failed(String),
    /// Demo mode: the desktop is left alone.
    Demo,
}

#[derive(Clone, Default)]
pub struct View {
    pub phase: Phase,
    pub status: Option<RendererStatus>,
}

enum Command {
    Set(Box<DesiredState>),
    /// First command: continue with a running renderer, or start one if `start` is set.
    Adopt(Box<DesiredState>, bool),
    Restart,
}

pub struct Link {
    commands: mpsc::Sender<Command>,
    view: Arc<Mutex<View>>,
    pub visible: Arc<AtomicBool>,
}

impl Link {
    pub fn start(ctx: egui::Context, demo: bool) -> Self {
        let (commands, inbox) = mpsc::channel();
        let view = Arc::new(Mutex::new(View { phase: if demo { Phase::Demo } else { Phase::Stopped }, status: None }));
        let visible = Arc::new(AtomicBool::new(true));
        if !demo {
            let worker = Worker { ctx, view: view.clone(), visible: visible.clone(), desired: DesiredState::default(), last_start: None };
            std::thread::Builder::new().name("renderer-link".into()).spawn(move || worker.run(inbox)).expect("cannot start a thread");
        }
        Self { commands, view, visible }
    }
    pub fn view(&self) -> View {
        self.view.lock().unwrap().clone()
    }
    pub fn set(&self, state: DesiredState) {
        let _ = self.commands.send(Command::Set(state.into()));
    }
    pub fn adopt(&self, state: DesiredState, start: bool) {
        let _ = self.commands.send(Command::Adopt(state.into(), start));
    }
    pub fn restart(&self) {
        let _ = self.commands.send(Command::Restart);
    }
}

/// This program: started with one of `renderer::FLAGS` it is the renderer.
pub fn renderer_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "rusted-bg.exe".into())
}

enum Fault {
    NotRunning,
    Hanging,
    Other(String),
}

struct Worker {
    ctx: egui::Context,
    view: Arc<Mutex<View>>,
    visible: Arc<AtomicBool>,
    desired: DesiredState,
    last_start: Option<Instant>,
}

impl Worker {
    fn run(mut self, inbox: mpsc::Receiver<Command>) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("cannot start the runtime");
        loop {
            let wait = if self.visible.load(Ordering::Relaxed) { 2 } else { 15 };
            match inbox.recv_timeout(Duration::from_secs(wait)) {
                Ok(mut command) => {
                    // Sliders send many states; only the newest one matters.
                    while let Ok(next) = inbox.try_recv() {
                        let restart = matches!(command, Command::Restart) && matches!(next, Command::Set(_));
                        if let (true, Command::Set(state)) = (restart, &next) {
                            self.desired = *state.clone();
                        } else {
                            command = next;
                        }
                    }
                    match command {
                        Command::Set(state) => {
                            self.desired = *state;
                            self.apply(&runtime, true);
                        }
                        Command::Adopt(state, start) => {
                            self.desired = *state;
                            self.apply(&runtime, start);
                        }
                        Command::Restart => {
                            self.kill_hanging();
                            self.last_start = None;
                            self.apply(&runtime, true);
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => self.poll(&runtime),
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn publish(&self, phase: Phase, status: Option<RendererStatus>) {
        let mut view = self.view.lock().unwrap();
        let quiet = view.phase == phase && status.is_none() && view.status.is_none();
        view.phase = phase;
        view.status = status;
        drop(view);
        if !quiet && self.visible.load(Ordering::Relaxed) {
            self.ctx.request_repaint();
        }
    }

    fn phase(&self) -> Phase {
        self.view.lock().unwrap().phase.clone()
    }

    fn apply(&mut self, runtime: &tokio::runtime::Runtime, may_start: bool) {
        if self.desired.assignments.is_empty() {
            match runtime.block_on(call(&Request::Shutdown)) {
                Ok(_) | Err(Fault::NotRunning) => self.publish(Phase::Stopped, None),
                Err(_) => self.publish(Phase::Failed("The wallpaper renderer does not respond.".into()), None),
            }
            return;
        }
        let request = Request::SetState { state: self.desired.clone() };
        match runtime.block_on(call(&request)) {
            Ok(Response::Error { message }) => self.publish(Phase::Failed(message), None),
            Ok(_) => self.refresh(runtime),
            Err(Fault::NotRunning) if may_start => self.launch(runtime, &request),
            Err(Fault::NotRunning) => self.publish(Phase::Stopped, None),
            Err(Fault::Hanging) => self.publish(Phase::Failed("The wallpaper renderer does not respond.".into()), None),
            Err(Fault::Other(e)) => self.publish(Phase::Failed(e), None),
        }
    }

    fn launch(&mut self, runtime: &tokio::runtime::Runtime, request: &Request) {
        self.publish(Phase::Starting, None);
        self.last_start = Some(Instant::now());
        let path = renderer_path();
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut child = match std::process::Command::new(&path).arg("--renderer").creation_flags(CREATE_NO_WINDOW).spawn() {
            Ok(child) => child,
            Err(e) => {
                log::error!("cannot start {}: {e}", path.display());
                return self.publish(Phase::Failed(format!("The wallpaper renderer could not be started: {e}")), None);
            }
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(60));
            match runtime.block_on(call(request)) {
                Ok(Response::Error { message }) => return self.publish(Phase::Failed(message), None),
                Ok(_) => return self.refresh(runtime),
                Err(Fault::NotRunning) if !matches!(child.try_wait(), Ok(Some(_))) => {}
                Err(_) => break,
            }
        }
        self.publish(Phase::Failed("The wallpaper renderer stopped while starting. Details are in renderer.log.".into()), None);
    }

    fn refresh(&self, runtime: &tokio::runtime::Runtime) {
        if let Ok(Response::Status { status }) = runtime.block_on(call(&Request::GetStatus)) {
            self.publish(Phase::Running, Some(*status));
        } else {
            self.publish(Phase::Running, None);
        }
    }

    fn poll(&mut self, runtime: &tokio::runtime::Runtime) {
        if self.phase() != Phase::Running {
            return;
        }
        match runtime.block_on(call(&Request::GetStatus)) {
            Ok(Response::Status { status }) => self.publish(Phase::Running, Some(*status)),
            Ok(_) => {}
            Err(Fault::Hanging) => self.publish(Phase::Failed("The wallpaper renderer does not respond.".into()), self.view.lock().unwrap().status.clone()),
            Err(_) => {
                // One automatic restart; a second failure within a minute needs the user.
                if self.last_start.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                    log::warn!("the renderer stopped unexpectedly; starting it again");
                    let request = Request::SetState { state: self.desired.clone() };
                    self.launch(runtime, &request);
                } else {
                    self.publish(Phase::Failed("The wallpaper renderer keeps stopping. Details are in renderer.log.".into()), None);
                }
            }
        }
    }

    /// Ends a renderer that no longer answers, after checking that the process is ours.
    fn kill_hanging(&self) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::*;
        let Some(pid) = self.view.lock().unwrap().status.as_ref().map(|s| s.pid) else { return };
        if !matches!(self.phase(), Phase::Failed(_)) {
            return;
        }
        // SAFETY: the handle is checked, used for one query and one call, then closed.
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid) else { return };
            let mut name = [0u16; 1024];
            let mut length = name.len() as u32;
            let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(name.as_mut_ptr()), &mut length).is_ok();
            let image = String::from_utf16_lossy(&name[..length as usize]).to_lowercase();
            let own = renderer_path().file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = image.rsplit('\\').next().unwrap_or_default();
            if found && pid != std::process::id() && (name == own || name == OLD_RENDERER) {
                let _ = TerminateProcess(process, 1);
                std::thread::sleep(Duration::from_millis(200));
            }
            let _ = CloseHandle(process);
        }
    }
}

async fn call(request: &Request) -> Result<Response, Fault> {
    let exchange = async {
        let mut attempts = 0;
        let pipe = loop {
            match ClientOptions::new().open(pipe_name()) {
                Ok(pipe) => break pipe,
                // ERROR_PIPE_BUSY: every instance is taken for a moment.
                Err(e) if e.raw_os_error() == Some(231) && attempts < 40 => {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Fault::NotRunning),
                Err(e) => return Err(Fault::Other(format!("Cannot reach the wallpaper renderer: {e}"))),
            }
        };
        let mut pipe = BufReader::new(pipe);
        let mut line = serde_json::to_string(request).map_err(|e| Fault::Other(e.to_string()))?;
        line.push('\n');
        pipe.write_all(line.as_bytes()).await.map_err(|_| Fault::NotRunning)?;
        let mut answer = String::new();
        pipe.read_line(&mut answer).await.map_err(|_| Fault::NotRunning)?;
        if answer.is_empty() {
            return Err(Fault::NotRunning);
        }
        serde_json::from_str(&answer).map_err(|_| Fault::Other("The wallpaper renderer is a different version. Restart it.".into()))
    };
    tokio::time::timeout(Duration::from_secs(5), exchange).await.unwrap_or(Err(Fault::Hanging))
}
