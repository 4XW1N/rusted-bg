//! A tiny file server bound to 127.0.0.1. The demo mode serves the example catalog with it,
//! so browsing and downloading run the same code as with a real repository.

use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

#[derive(Default)]
pub struct Control {
    /// Bytes per second for video files; 0 is unlimited.
    pub speed: AtomicU64,
    /// Drops each connection after this many body bytes; 0 never does.
    pub cut_after: AtomicU64,
    pub requests: AtomicU64,
}

/// Serves `root` until the runtime stops. Returns the base address.
pub async fn serve(root: PathBuf, control: Arc<Control>) -> std::io::Result<Url> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/", listener.local_addr()?);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (root, control) = (root.clone(), control.clone());
            tokio::spawn(async move {
                let _ = answer(stream, &root, &control).await;
            });
        }
    });
    Url::parse(&base).map_err(std::io::Error::other)
}

async fn answer(mut stream: TcpStream, root: &Path, control: &Control) -> std::io::Result<()> {
    control.requests.fetch_add(1, Ordering::Relaxed);
    let mut head = Vec::new();
    let mut buffer = [0u8; 2048];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buffer).await?;
        if n == 0 || head.len() > 16 * 1024 {
            return Ok(());
        }
        head.extend_from_slice(&buffer[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let target = head.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/');
    let field = |name: &str| {
        head.lines().find_map(|l| {
            let (key, value) = l.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim().to_owned())
        })
    };
    let relative = Path::new(target);
    let safe = relative.components().all(|c| matches!(c, Component::Normal(_)));
    let path = root.join(relative);
    let meta = std::fs::metadata(&path).ok().filter(|m| safe && m.is_file());
    let Some(meta) = meta else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    };

    let stamp = Sha256::digest(format!("{target}{}{:?}", meta.len(), meta.modified().ok()));
    let etag = format!("\"{:02x}{:02x}{:02x}{:02x}\"", stamp[0], stamp[1], stamp[2], stamp[3]);
    if field("if-none-match").as_deref() == Some(&etag) {
        let text = format!("HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nConnection: close\r\n\r\n");
        return stream.write_all(text.as_bytes()).await;
    }
    let length = meta.len();
    let start = field("range")
        .filter(|_| field("if-range").is_none_or(|v| v == etag))
        .and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<u64>().ok());
    if start.is_some_and(|s| s >= length) {
        return stream.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    }
    let (status, range) = match start {
        Some(s) => ("206 Partial Content", format!("Content-Range: bytes {s}-{}/{length}\r\n", length - 1)),
        None => ("200 OK", String::new()),
    };
    let start = start.unwrap_or(0);
    let text = format!(
        "HTTP/1.1 {status}\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\n{range}Content-Length: {}\r\nConnection: close\r\n\r\n",
        length - start
    );
    stream.write_all(text.as_bytes()).await?;

    let mut file = tokio::fs::File::open(&path).await?;
    file.seek(std::io::SeekFrom::Start(start)).await?;
    let speed = control.speed.load(Ordering::Relaxed);
    let throttled = speed > 0 && target.starts_with("wallpapers/");
    let cut = control.cut_after.load(Ordering::Relaxed);
    let mut chunk = vec![0; 32 * 1024];
    let mut sent = 0;
    loop {
        let n = file.read(&mut chunk).await?;
        if n == 0 {
            return stream.shutdown().await;
        }
        stream.write_all(&chunk[..n]).await?;
        sent += n as u64;
        if cut > 0 && sent >= cut {
            return Ok(());
        }
        if throttled {
            tokio::time::sleep(Duration::from_secs_f64(n as f64 / speed as f64)).await;
        }
    }
}
