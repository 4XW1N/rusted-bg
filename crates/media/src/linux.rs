//! Video through an `ffmpeg` child process that writes plain YUV frames into a pipe.
//!
//! A player that is paused stops reading. The pipe fills up, ffmpeg blocks and uses no
//! processor time until playback goes on.

use crate::{brightness, Limits, PlayerState, VideoInfo};
use anyhow::{anyhow, bail, ensure, Context, Result};
use image::RgbaImage;
use serde_json::Value;
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Threads need no preparation here; Windows does.
pub fn init_thread() -> Result<()> {
    Ok(())
}

/// Permission to decode on the graphics card. ffmpeg opens the device by itself and goes on
/// in software when that fails.
pub struct D3d(());

impl D3d {
    pub fn new() -> Result<Arc<Self>> {
        Ok(Arc::new(Self(())))
    }

    pub fn lost(&self) -> bool {
        false
    }
}

/// The bundled tool next to the program, or else the one of the system.
fn tool(name: &str) -> PathBuf {
    let bundled = std::env::var_os("RUSTED_BG_FFMPEG")
        .map(|ffmpeg| PathBuf::from(ffmpeg).with_file_name(name))
        .or_else(|| Some(std::env::current_exe().ok()?.with_file_name(name)));
    bundled.filter(|p| p.is_file()).unwrap_or_else(|| name.into())
}

fn command(name: &str) -> Command {
    let mut command = Command::new(tool(name));
    command.args(["-v", "error"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

fn start(command: &mut Command) -> Result<Child> {
    command.spawn().map_err(|e| match e.kind() {
        ErrorKind::NotFound => anyhow!("ffmpeg is missing. Download Rusted BG again, or install ffmpeg"),
        _ => anyhow!("cannot start ffmpeg: {e}"),
    })
}

/// The prefix keeps names with a colon or a leading dash from being read as something else.
fn input(path: &Path) -> OsString {
    let mut name = OsString::from("file:");
    name.push(path);
    name
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads all messages, so that the child never blocks on them, and returns the last one.
fn last_message(stderr: impl Read) -> String {
    let mut last = String::new();
    let mut lines = BufReader::new(stderr);
    let mut line = Vec::new();
    while matches!(lines.read_until(b'\n', &mut line), Ok(n) if n > 0) {
        let text = String::from_utf8_lossy(&line);
        if !text.trim().is_empty() {
            last = text.trim().chars().take(300).collect();
        }
        line.clear();
    }
    last
}

fn explain(message: &str) -> anyhow::Error {
    if message.is_empty() {
        anyhow!("the video could not be decoded")
    } else if message.contains("Decoder") && message.contains("not found") || message.contains("no decoder") {
        anyhow!("this video format is not supported. Convert the video to H.264 MP4")
    } else {
        anyhow!("the video could not be decoded: {message}")
    }
}

/// A video as it is meant to be shown: upright and with square pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Properties {
    info: VideoInfo,
    fps: f64,
}

fn probe(path: &Path) -> Result<Properties> {
    std::fs::File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let entries = "stream=width,height,avg_frame_rate,r_frame_rate,sample_aspect_ratio,duration:stream_side_data=rotation:format=duration";
    let mut command = command("ffprobe");
    command.args(["-select_streams", "V:0", "-show_entries", entries, "-of", "json", "-i"]).arg(input(path));
    let output = start(&mut command)?.wait_with_output()?;
    if !output.status.success() {
        return Err(explain(&last_message(&output.stderr[..])));
    }
    parse_properties(&serde_json::from_slice(&output.stdout).context("ffprobe gave no usable answer")?)
}

fn parse_properties(answer: &Value) -> Result<Properties> {
    let stream = answer["streams"].get(0).context("this file has no video track")?;
    let number = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite() && *n > 0.0);
    let ratio = |v: &Value, sign: char| {
        let (a, b) = v.as_str()?.split_once(sign)?;
        let ratio = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
        (ratio.is_finite() && ratio > 0.0).then_some(ratio)
    };
    let side = |name: &str| stream[name].as_u64().filter(|v| (1..=16384).contains(v)).map(|v| v as f64);
    let (Some(width), Some(height)) = (side("width"), side("height")) else { bail!("the video does not report its size") };
    let mut size = (width * ratio(&stream["sample_aspect_ratio"], ':').unwrap_or(1.0).clamp(0.1, 10.0), height);
    let turned = stream["side_data_list"].as_array().into_iter().flatten().find_map(|d| d["rotation"].as_f64()).unwrap_or(0.0);
    if (turned.abs() / 90.0).round() as i64 % 2 == 1 {
        size = (size.1, size.0);
    }
    let duration = number(&stream["duration"]).or_else(|| number(&answer["format"]["duration"])).unwrap_or(0.0);
    let fps = ratio(&stream["avg_frame_rate"], '/').or_else(|| ratio(&stream["r_frame_rate"], '/')).unwrap_or(30.0);
    Ok(Properties {
        info: VideoInfo { width: size.0.round() as u32, height: size.1.round() as u32, duration_seconds: duration },
        fps: fps.clamp(1.0, 240.0),
    })
}

/// Rounds to the even sizes that YUV needs.
fn even(value: f64) -> u32 {
    ((value / 2.0).round() as u32 * 2).max(2)
}

/// Reads a video's properties and one representative frame that fits in `max` pixels.
/// Only the frames around one seek point are decoded.
pub fn video_thumbnail(path: &Path, max: (u32, u32)) -> Result<(VideoInfo, RgbaImage)> {
    let info = probe(path)?.info;
    let ratio = (max.0 as f64 / info.width as f64).min(max.1 as f64 / info.height as f64).min(1.0);
    let size = (even(info.width as f64 * ratio), even(info.height as f64 * ratio));
    // Skip fades from black at the start.
    let target = (info.duration_seconds / 10.0).min(3.0);
    let picture = match brightest(path, target, size) {
        // Some files cannot be searched, or have no frame after that point.
        Err(_) if target > 0.0 => brightest(path, 0.0, size)?,
        other => other?,
    };
    Ok((info, picture))
}

fn brightest(path: &Path, from: f64, (width, height): (u32, u32)) -> Result<RgbaImage> {
    let mut command = command("ffmpeg");
    command.args(["-nostdin", "-threads", "2", "-ss", &format!("{from:.3}"), "-i"]).arg(input(path));
    command.args(["-map", "0:V:0", "-frames:v", "48", "-vf", &format!("scale={width}:{height}:flags=area,format=rgba")]);
    command.args(["-f", "rawvideo", "pipe:1"]);
    let mut child = start(&mut command)?;
    let (mut frames, stderr) = (child.stdout.take().context("no pipe")?, child.stderr.take().context("no pipe")?);
    let messages = std::thread::spawn(move || last_message(stderr));
    let mut best: Option<(u32, RgbaImage)> = None;
    loop {
        let mut pixels = vec![0; width as usize * height as usize * 4];
        if frames.read_exact(&mut pixels).is_err() {
            break;
        }
        let picture = RgbaImage::from_raw(width, height, pixels).context("unexpected frame size")?;
        let light = brightness(&picture);
        if best.as_ref().is_none_or(|(b, _)| light > *b) {
            best = Some((light, picture));
        }
        if light > 14 {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let message = messages.join().unwrap_or_default();
    best.map(|(_, picture)| picture).ok_or_else(|| explain(&message))
}

/// One decoded picture: BT.709, limited range, colour at half the size.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
}

impl Frame {
    /// Brightness (`width` x `height`), then blue and red difference at half that size.
    pub fn planes(&self) -> [&[u8]; 3] {
        let full = self.width as usize * self.height as usize;
        let (y, colour) = self.data.split_at(full);
        let (u, v) = colour.split_at(full / 4);
        [y, u, v]
    }

    fn rgba(&self, width: u32, height: u32) -> RgbaImage {
        let [y, u, v] = self.planes();
        let columns = self.width as usize;
        RgbaImage::from_fn(width, height, |px, py| {
            let x = (px as u64 * self.width as u64 / width as u64) as usize;
            let line = (py as u64 * self.height as u64 / height as u64) as usize;
            let colour = line / 2 * (columns / 2) + x / 2;
            let light = (y[line * columns + x] as f32 - 16.0) * 1.1644;
            let (b, r) = (u[colour] as f32 - 128.0, v[colour] as f32 - 128.0);
            [(light + 1.7927 * r) as u8, (light - 0.2132 * b - 0.5329 * r) as u8, (light + 2.1124 * b) as u8, 255].into()
        })
    }
}

struct Common {
    state: Mutex<PlayerState>,
    properties: OnceLock<Properties>,
    interval: OnceLock<Duration>,
    child: Mutex<Option<Child>>,
    stop: AtomicBool,
}

/// Plays one video in an endless loop, without sound.
pub struct Player {
    common: Arc<Common>,
    frames: Option<Receiver<Frame>>,
    used: Sender<Vec<u8>>,
    clock: RefCell<Clock>,
    current: RefCell<Option<Frame>>,
    thread: Option<JoinHandle<()>>,
}

struct Clock {
    playing: bool,
    /// When the next frame is to be shown. `None` shows it as soon as it is there.
    due: Option<Instant>,
    dropped: u64,
}

/// Frames count as due this much early, since callers only look every few milliseconds.
const EARLY: Duration = Duration::from_millis(4);

impl Player {
    /// Returns at once; errors in the file show up in [`Player::state`].
    pub fn open(path: &Path, gpu: Option<Arc<D3d>>, limits: Limits) -> Result<Self> {
        let common = Arc::new(Common {
            state: Mutex::new(PlayerState::Loading),
            properties: OnceLock::new(),
            interval: OnceLock::new(),
            child: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let (sender, frames) = sync_channel(2);
        let (used, spare) = channel();
        let (own, path, hardware) = (common.clone(), path.to_owned(), gpu.is_some());
        let thread = std::thread::Builder::new().name("video".into()).spawn(move || {
            if let Err(e) = decode(&own, &path, hardware, limits, &sender, &spare) {
                if !own.stop.load(Ordering::Acquire) {
                    log::warn!("{}: {e:#}", path.display());
                    *lock(&own.state) = PlayerState::Failed(format!("{e:#}"));
                }
            }
        })?;
        let clock = RefCell::new(Clock { playing: true, due: None, dropped: 0 });
        Ok(Self { common, frames: Some(frames), used, clock, current: RefCell::new(None), thread: Some(thread) })
    }

    pub fn state(&self) -> PlayerState {
        lock(&self.common.state).clone()
    }

    pub fn set_playing(&self, playing: bool) -> Result<()> {
        let mut clock = self.clock.borrow_mut();
        if clock.playing != playing {
            clock.playing = playing;
            clock.due = None;
        }
        Ok(())
    }

    /// Size of the video itself, which may be larger than the decoded frames.
    pub fn size(&self) -> (u32, u32) {
        self.common.properties.get().map_or((0, 0), |p| (p.info.width, p.info.height))
    }

    /// Frames that were not shown in time.
    pub fn dropped(&self) -> u64 {
        self.clock.borrow().dropped
    }

    /// Moves on to the next frame when it is time. True when the picture has changed.
    pub fn poll(&self) -> bool {
        let mut clock = self.clock.borrow_mut();
        let now = Instant::now();
        if !clock.playing || clock.due.is_some_and(|due| now + EARLY < due) {
            return false;
        }
        let (Some(frames), Some(interval)) = (&self.frames, self.common.interval.get().copied()) else { return false };
        let Ok(mut frame) = frames.try_recv() else { return false };
        let mut next = clock.due.unwrap_or(now) + interval;
        while next + interval / 2 < now {
            clock.dropped += 1;
            match frames.try_recv() {
                Ok(newer) => {
                    self.recycle(std::mem::replace(&mut frame, newer));
                    next += interval;
                }
                // The decoder is behind. Go on from here instead of rushing to catch up.
                Err(_) => {
                    clock.dropped += ((now - next).as_secs_f64() / interval.as_secs_f64()) as u64;
                    next = now + interval;
                }
            }
        }
        clock.due = Some(next);
        if let Some(old) = self.current.borrow_mut().replace(frame) {
            self.recycle(old);
        }
        true
    }

    fn recycle(&self, frame: Frame) {
        let _ = self.used.send(frame.data);
    }

    /// Gives access to the current frame, if there is one yet.
    pub fn with_frame<T>(&self, look: impl FnOnce(&Frame) -> T) -> Option<T> {
        self.current.borrow().as_ref().map(look)
    }

    /// Copies the current frame into a picture.
    pub fn read(&self, width: u32, height: u32) -> Result<RgbaImage> {
        ensure!(width > 0 && height > 0, "the picture would be empty");
        self.with_frame(|f| f.rgba(width, height)).context("no frame is ready")
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.common.stop.store(true, Ordering::Release);
        if let Some(child) = lock(&self.common.child).as_mut() {
            let _ = child.kill();
        }
        // Wakes the thread when it waits for room in the queue.
        self.frames = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Decoded size: large enough to cover the limits, never larger than the video.
fn frame_size(info: &VideoInfo, limits: Limits) -> (u32, u32) {
    let (w, h) = (info.width as f64, info.height as f64);
    let ratio = if limits.width == 0 || limits.height == 0 { 1.0 } else { (limits.width as f64 / w).max(limits.height as f64 / h).min(1.0) };
    (even(w * ratio), even(h * ratio))
}

fn decode(
    common: &Common, path: &Path, hardware: bool, limits: Limits, frames: &SyncSender<Frame>, spare: &Receiver<Vec<u8>>,
) -> Result<()> {
    let properties = probe(path)?;
    let (width, height) = frame_size(&properties.info, limits);
    let fps = if limits.fps == 0 { properties.fps } else { properties.fps.min(limits.fps.into()) };
    let _ = common.properties.set(properties);
    let _ = common.interval.set(Duration::from_secs_f64(1.0 / fps));
    let bytes = width as usize * height as usize * 3 / 2;
    let filter =
        format!("fps={fps:.6},scale={width}:{height}:flags=bilinear:out_color_matrix=bt709:out_range=tv,format=yuv420p");
    loop {
        let mut command = command("ffmpeg");
        command.arg("-nostdin");
        if hardware {
            command.args(["-hwaccel", "auto"]);
        }
        command.args(["-threads", "4", "-stream_loop", "-1", "-i"]).arg(input(path));
        command.args(["-map", "0:V:0", "-an", "-sn", "-dn", "-vf", &filter, "-f", "rawvideo", "pipe:1"]);
        let (mut pipe, messages) = {
            let mut slot = lock(&common.child);
            // Checked under the lock: `drop` sets the flag first and then ends the child in here.
            if common.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let mut child = start(&mut command)?;
            let (pipe, stderr) = (child.stdout.take().context("no pipe")?, child.stderr.take().context("no pipe")?);
            *slot = Some(child);
            (pipe, std::thread::spawn(move || last_message(stderr)))
        };
        let mut shown = 0u64;
        loop {
            let mut data = spare.try_recv().unwrap_or_default();
            data.resize(bytes, 0);
            if pipe.read_exact(&mut data).is_err() {
                break;
            }
            // The first frame can be sent and still be unread: "ready" must not come later.
            if shown == 0 {
                *lock(&common.state) = PlayerState::Ready;
            }
            shown += 1;
            if frames.send(Frame { width, height, data }).is_err() {
                break;
            }
        }
        if let Some(mut child) = lock(&common.child).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let message = messages.join().unwrap_or_default();
        if common.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        if shown == 0 {
            return Err(explain(&message));
        }
        // The file cannot be looped by ffmpeg itself; start it again.
    }
}

/// Writes an MP4 file. Used by the tests and by the tool that makes the example catalog.
pub struct Encoder {
    child: Child,
    pipe: ChildStdin,
    size: (u32, u32),
}

impl Encoder {
    pub fn create(path: &Path, width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Self> {
        let mut command = command("ffmpeg");
        command.args(["-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &fps.to_string()]);
        command.args(["-i", "pipe:0", "-c:v", "mpeg4", "-b:v", &bitrate.to_string(), "-pix_fmt", "yuv420p", "-f", "mp4"]);
        command.arg(input(path)).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::inherit());
        let mut child = start(&mut command)?;
        let pipe = child.stdin.take().context("no pipe")?;
        Ok(Self { child, pipe, size: (width, height) })
    }

    pub fn push(&mut self, frame: &RgbaImage) -> Result<()> {
        ensure!(frame.dimensions() == self.size, "every frame must have the size of the video");
        self.pipe.write_all(frame.as_raw()).context("the encoder has stopped")
    }

    pub fn finish(self) -> Result<()> {
        let Self { mut child, pipe, .. } = self;
        drop(pipe);
        ensure!(child.wait()?.success(), "the encoder reported an error");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn properties_describe_the_upright_picture() {
        let phone = json!({ "streams": [{
            "width": 1920, "height": 1080, "avg_frame_rate": "30000/1001", "sample_aspect_ratio": "1:1", "duration": "12.5",
            "side_data_list": [{ "rotation": -90 }]
        }], "format": { "duration": "13" } });
        let p = parse_properties(&phone).unwrap();
        assert_eq!(p.info, VideoInfo { width: 1080, height: 1920, duration_seconds: 12.5 });
        assert!((p.fps - 29.97).abs() < 0.01);
        let wide = json!({ "streams": [{ "width": 720, "height": 576, "avg_frame_rate": "0/0", "r_frame_rate": "25/1",
            "sample_aspect_ratio": "64:45" }], "format": { "duration": "3" } });
        let p = parse_properties(&wide).unwrap();
        assert_eq!((p.info.width, p.info.height, p.info.duration_seconds, p.fps), (1024, 576, 3.0, 25.0));
        assert!(parse_properties(&json!({ "streams": [] })).is_err());
    }

    #[test]
    fn frames_cover_the_monitor_and_are_never_enlarged() {
        let info = |width, height| VideoInfo { width, height, duration_seconds: 1.0 };
        let limits = Limits { width: 1920, height: 1080, fps: 30 };
        assert_eq!(frame_size(&info(3840, 2160), limits), (1920, 1080));
        assert_eq!(frame_size(&info(1080, 1920), limits), (1080, 1920));
        assert_eq!(frame_size(&info(3440, 1440), limits), (2580, 1080));
        assert_eq!(frame_size(&info(641, 361), Limits::default()), (642, 362));
    }
}
