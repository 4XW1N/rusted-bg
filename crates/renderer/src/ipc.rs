//! Local control channel: a named pipe on Windows, a Unix socket elsewhere. Both only answer
//! this machine.

use platform::metrics::{ProcessMetrics, Sample};
use shared::ipc::*;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

/// What the pipe asks the window thread to do.
pub enum Order {
    Sync,
    Quit,
}

pub struct Shared {
    pub desired: Mutex<DesiredState>,
    pub status: Mutex<RendererStatus>,
}

type Notify = Arc<dyn Fn(Order) + Send + Sync>;

struct Meter {
    metrics: Option<ProcessMetrics>,
    at: Instant,
    last: Sample,
}

impl Meter {
    /// Counters are only read while someone is looking.
    fn read(&mut self) -> Sample {
        if self.metrics.is_none() || self.at.elapsed() > Duration::from_secs(10) {
            self.metrics = Some(ProcessMetrics::for_self(true));
            self.at = Instant::now();
        } else if self.at.elapsed() > Duration::from_millis(900) {
            self.last = self.metrics.as_mut().expect("set above").sample();
            self.at = Instant::now();
        }
        self.last
    }
}

pub fn spawn(shared: Arc<Shared>, notify: Notify) {
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            match runtime {
                Ok(runtime) => runtime.block_on(async {
                    if let Err(error) = listen(shared, notify).await {
                        log::error!("control pipe stopped: {error}");
                    }
                }),
                Err(error) => log::error!("control pipe unavailable: {error}"),
            }
        })
        .expect("the system can start a thread");
}

fn new_meter() -> Arc<Mutex<Meter>> {
    Arc::new(Mutex::new(Meter { metrics: None, at: Instant::now(), last: Sample::default() }))
}

#[cfg(windows)]
async fn listen(shared: Arc<Shared>, notify: Notify) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = pipe_name();
    let meter = new_meter();
    // `first_pipe_instance` makes this fail when another program already owns the name.
    let mut server = ServerOptions::new().first_pipe_instance(true).reject_remote_clients(true).create(&name)?;
    loop {
        server.connect().await?;
        let connected = std::mem::replace(&mut server, ServerOptions::new().reject_remote_clients(true).create(&name)?);
        let (shared, notify, meter) = (shared.clone(), notify.clone(), meter.clone());
        tokio::spawn(async move {
            let _ = serve(connected, &shared, &notify, &meter).await;
        });
    }
}

#[cfg(unix)]
async fn listen(shared: Arc<Shared>, notify: Notify) -> std::io::Result<()> {
    let name = pipe_name();
    let meter = new_meter();
    // The single-instance lock is held, so an existing socket is left over from a crash.
    match std::fs::remove_file(&name) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let server = tokio::net::UnixListener::bind(&name)?;
    loop {
        let (connected, _) = server.accept().await?;
        let (shared, notify, meter) = (shared.clone(), notify.clone(), meter.clone());
        tokio::spawn(async move {
            let _ = serve(connected, &shared, &notify, &meter).await;
        });
    }
}

async fn serve(pipe: impl AsyncRead + AsyncWrite, shared: &Shared, notify: &Notify, meter: &Mutex<Meter>) -> std::io::Result<()> {
    let (read, mut write) = tokio::io::split(pipe);
    let mut read = BufReader::new(read);
    loop {
        let mut line = Vec::new();
        let n = (&mut read).take(MAX_MESSAGE as u64).read_until(b'\n', &mut line).await?;
        if n == 0 {
            return Ok(());
        }
        let response = match serde_json::from_slice::<Request>(&line) {
            Ok(request) => handle(request, shared, notify, meter),
            Err(error) => Response::Error { message: format!("invalid request: {error}") },
        };
        let mut bytes = serde_json::to_vec(&response)?;
        bytes.push(b'\n');
        write.write_all(&bytes).await?;
        if n >= MAX_MESSAGE {
            return Ok(());
        }
    }
}

fn handle(request: Request, shared: &Shared, notify: &Notify, meter: &Mutex<Meter>) -> Response {
    match request {
        Request::GetStatus => {
            let sample = meter.lock().unwrap().read();
            let mut status = shared.status.lock().unwrap().clone();
            status.cpu_percent = sample.cpu_percent;
            status.gpu_percent = sample.gpu_percent;
            status.ram_mb = sample.ram_mb;
            return Response::Status { status: Box::new(status) };
        }
        Request::SetState { state } => *shared.desired.lock().unwrap() = state,
        Request::SetPaused { paused } => shared.desired.lock().unwrap().paused = paused,
        Request::Shutdown => {
            notify(Order::Quit);
            return Response::Ok;
        }
    }
    notify(Order::Sync);
    Response::Ok
}
