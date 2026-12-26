use super::*;
use std::time::{Duration, Instant};

/// A clip whose left half is red and right half is blue, with a name that breaks naive URLs.
fn clip(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("clip #1 50% ünï.mp4");
    let mut encoder = Encoder::create(&path, 320, 180, 30, 1_000_000).unwrap();
    let frame = RgbaImage::from_fn(320, 180, |x, _| if x < 160 { [220, 20, 20, 255] } else { [20, 20, 220, 255] }.into());
    for _ in 0..45 {
        encoder.push(&frame).unwrap();
    }
    encoder.finish().unwrap();
    path
}

fn check_colours(picture: &RgbaImage) {
    let (w, h) = picture.dimensions();
    let left = picture.get_pixel(w / 4, h / 2);
    let right = picture.get_pixel(w * 3 / 4, h / 2);
    assert!(left[0] > 150 && left[2] < 90, "left is {left:?}");
    assert!(right[2] > 150 && right[0] < 90, "right is {right:?}");
}

#[test]
fn thumbnails_report_size_and_duration() {
    let dir = tempfile::tempdir().unwrap();
    let (info, picture) = video_thumbnail(&clip(dir.path()), (160, 160)).unwrap();
    assert_eq!((info.width, info.height), (320, 180));
    assert!((info.duration_seconds - 1.5).abs() < 0.1, "{info:?}");
    assert_eq!(picture.dimensions(), (160, 90));
    check_colours(&picture);
}

fn plays(gpu: Option<std::sync::Arc<D3d>>) {
    let dir = tempfile::tempdir().unwrap();
    let player = Player::open(&clip(dir.path()), gpu, Limits::default()).unwrap();
    let start = Instant::now();
    let mut frames = 0;
    // Longer than the clip, so this also covers looping.
    while start.elapsed() < Duration::from_secs(4) {
        assert!(!matches!(player.state(), PlayerState::Failed(_)), "{:?}", player.state());
        if player.poll() {
            frames += 1;
            check_colours(&player.read(320, 180).unwrap());
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!(frames > 60, "only {frames} frames in 4 s");
    assert_eq!(player.size(), (320, 180));
}

#[test]
fn plays_and_loops_in_hardware() {
    plays(Some(D3d::new().unwrap()));
}

#[test]
fn plays_and_loops_in_software() {
    plays(None);
}

#[test]
fn garbage_is_reported_not_played() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.mp4");
    std::fs::write(&path, b"\0\0\0\x18ftypmp42 this is not a video").unwrap();
    assert!(video_thumbnail(&path, (64, 64)).is_err());
    let player = Player::open(&path, None, Limits::default()).unwrap();
    let start = Instant::now();
    while player.state() == PlayerState::Loading && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(player.state(), PlayerState::Failed(m) if !m.is_empty()));
}

#[test]
fn pictures_are_scaled_down_and_keep_their_original_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.png");
    RgbaImage::from_pixel(800, 400, [1, 2, 3, 255].into()).save(&path).unwrap();
    let (picture, size) = load_image(&path, 200).unwrap();
    assert_eq!((picture.dimensions(), size), ((200, 100), (800, 400)));
}
