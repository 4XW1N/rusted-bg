use super::*;
use crate::download::hash_file;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const RELEASES: Option<&str> = Some("https://github.com/me/cat/releases/download/");

fn base() -> Url {
    Url::parse("https://raw.githubusercontent.com/me/cat/main/catalog.json").unwrap()
}

fn one(fields: &str) -> Result<Catalog, Error> {
    let text = format!(r#"{{"schema_version":1,"wallpapers":[{{"id":"a","title":"A","video_url":"v.mp4"{fields}}}]}}"#);
    parse(text.as_bytes(), &base(), RELEASES)
}

#[test]
fn reads_the_documented_example() {
    let text = r#"{"schema_version":1,"wallpapers":[{"id":"neon-horizon","title":"Neon Horizon","author":"Rusted BG",
        "description":"Animated cinematic sunset.","category":"Abstract","tags":["synthwave","sunset"],
        "thumbnail_url":"thumbnails/neon-horizon.webp","preview_url":"https://example.com/p.mp4",
        "video_url":"github-release:v1/neon horizon.mp4","resolution":"1920x1080","duration_seconds":30,
        "size_bytes":12000000,"sha256":null}]}"#;
    let catalog = parse(text.as_bytes(), &base(), RELEASES).unwrap();
    let item = &catalog.wallpapers[0];
    assert!(catalog.skipped.is_empty());
    assert_eq!((item.width, item.height, item.size_bytes), (1920, 1080, 12_000_000));
    assert_eq!(item.thumbnail_url.as_ref().unwrap().as_str(), "https://raw.githubusercontent.com/me/cat/main/thumbnails/neon-horizon.webp");
    assert_eq!(item.video_url.as_str(), "https://github.com/me/cat/releases/download/v1/neon%20horizon.mp4");
    assert_eq!(item.sha256, None);
}

#[test]
fn the_shipped_example_catalog_is_valid() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/catalog");
    let catalog = parse(&std::fs::read(dir.join("catalog.json")).unwrap(), &base(), RELEASES).unwrap();
    assert_eq!(catalog.skipped, Vec::<String>::new());
    assert!(!catalog.wallpapers.is_empty());
    let local = |url: &Url| dir.join(url.path().trim_start_matches("/me/cat/main/"));
    for item in &catalog.wallpapers {
        assert!(local(item.thumbnail_url.as_ref().unwrap()).exists(), "{}", item.id);
        assert!(local(item.preview_url.as_ref().unwrap()).exists(), "{}", item.id);
        let video = local(&item.video_url);
        assert_eq!(std::fs::metadata(&video).unwrap().len(), item.size_bytes, "{}", item.id);
        assert_eq!(Some(hash_file(&video).unwrap()), item.sha256, "{}", item.id);
    }
}

#[test]
fn unknown_versions_and_broken_files_are_refused() {
    let read = |text: &str| parse(text.as_bytes(), &base(), None);
    assert!(matches!(read(r#"{"schema_version":2,"wallpapers":[]}"#), Err(Error::UnsupportedSchema(2))));
    for bad in ["", "[]", "{}", r#"{"schema_version":1}"#, r#"{"schema_version":"1","wallpapers":[]}"#] {
        assert!(matches!(read(bad), Err(Error::Invalid(_))), "{bad}");
    }
    assert!(read("\u{feff}{\"schema_version\":1,\"wallpapers\":[]}").is_ok());
}

#[test]
fn bad_entries_are_skipped_and_good_ones_kept() {
    let text = r#"{"schema_version":1,"future":true,"wallpapers":[
        {"id":"ok","title":"Fine","video_url":"a.mp4","unknown":1},
        {"id":"ok","title":"Duplicate","video_url":"b.mp4"},
        {"id":"../evil","title":"Path","video_url":"a.mp4"},
        {"id":"http","title":"Plain","video_url":"http://example.com/a.mp4"},
        {"id":"file","title":"File","video_url":"file:///C:/Windows/win.ini"},
        {"id":"login","title":"Login","video_url":"https://user:pw@example.com/a.mp4"},
        {"id":"sum","title":"Sum","video_url":"a.mp4","sha256":"xyz"},
        {"id":"blank","title":"  ","video_url":"a.mp4"},
        {"title":"No id","video_url":"a.mp4"}, 7]}"#;
    let catalog = parse(text.as_bytes(), &base(), None).unwrap();
    assert_eq!(catalog.wallpapers.len(), 1);
    assert_eq!(catalog.wallpapers[0].title, "Fine");
    assert_eq!(catalog.skipped.len(), 9, "{:?}", catalog.skipped);
}

#[test]
fn odd_values_get_defaults() {
    let item = |f: &str| one(f).unwrap().wallpapers.remove(0);
    let plain = item("");
    assert_eq!((plain.author.as_str(), plain.category.as_str(), plain.width), ("Unknown", "Other", 0));
    assert_eq!(item(r#","resolution":"huge""#).width, 0);
    assert_eq!(item(r#","duration_seconds":-4"#).duration_seconds, 0.0);
    assert_eq!(item(r#","sha256":"""#).sha256, None);
}

struct Site {
    dir: tempfile::TempDir,
    base: Url,
    control: Arc<loopback::Control>,
    client: Client,
}

impl Site {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("www")).unwrap();
        let control = Arc::new(loopback::Control::default());
        let base = loopback::serve(dir.path().join("www"), control.clone()).await.unwrap();
        let client = Client::new(dir.path().join("cache")).unwrap();
        Self { dir, base, control, client }
    }
    fn put(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.dir.path().join("www").join(name), bytes).unwrap();
    }
    fn url(&self, name: &str) -> Url {
        self.base.join(name).unwrap()
    }
    fn download(&self, sha256: Option<String>) -> Download {
        Download::new(self.dir.path(), "clip", self.url("clip.mp4"), sha256)
    }
}

#[tokio::test]
async fn catalogs_are_cached_and_survive_going_offline() {
    let site = Site::new().await;
    let url = site.url("catalog.json");
    assert!(matches!(site.client.fetch(&url, None).await, Err(Error::NotFound)));
    site.put("catalog.json", br#"{"schema_version":1,"wallpapers":[{"id":"a","title":"A","video_url":"a.mp4"}]}"#);
    let first = site.client.fetch(&url, None).await.unwrap();
    assert_eq!((first.catalog.wallpapers.len(), first.freshness), (1, Freshness::Current));
    // Unchanged: answered with 304 and served from the cache.
    assert_eq!(site.client.fetch(&url, None).await.unwrap().freshness, Freshness::Current);
    // Broken upstream: the last good copy stays.
    site.put("catalog.json", b"oops");
    let kept = site.client.fetch(&url, None).await.unwrap();
    assert_eq!(kept.catalog.wallpapers.len(), 1);
    assert!(matches!(kept.freshness, Freshness::Offline { reason } if reason.contains("not valid")));
}

#[tokio::test]
async fn artwork_is_fetched_once() {
    let site = Site::new().await;
    site.put("t.webp", b"picture");
    let url = site.url("t.webp");
    let path = site.client.asset(&url, 100).await.unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"picture");
    let before = site.control.requests.load(Relaxed);
    assert_eq!(site.client.asset(&url, 100).await.unwrap(), path);
    assert_eq!(site.control.requests.load(Relaxed), before);
    site.put("big.webp", &[0; 500]);
    assert!(matches!(site.client.asset(&site.url("big.webp"), 100).await, Err(Error::TooLarge)));
}

#[tokio::test]
async fn interrupted_downloads_resume() {
    let site = Site::new().await;
    let body: Vec<u8> = (0..400_000u32).map(|i| (i * 7 % 251) as u8).collect();
    site.put("clip.mp4", &body);
    let sum = hash_file(&site.dir.path().join("www/clip.mp4")).unwrap();
    let download = site.download(Some(sum));
    let cancel = CancellationToken::new();

    site.control.cut_after.store(150_000, Relaxed);
    assert!(matches!(download.run(&site.client, &cancel, |_| {}).await, Err(Error::Network(_))));
    let kept = std::fs::metadata(&download.part).unwrap().len();
    assert!(kept > 0, "partial data is kept");

    site.control.cut_after.store(0, Relaxed);
    let mut first = None;
    let path = download.run(&site.client, &cancel, |p| { first.get_or_insert(p); }).await.unwrap();
    assert_eq!(first.unwrap(), Progress { done: kept, total: Some(400_000) });
    assert_eq!(std::fs::read(path).unwrap(), body);
}

#[tokio::test]
async fn a_changed_file_restarts_instead_of_mixing() {
    let site = Site::new().await;
    site.put("clip.mp4", &[1; 300_000]);
    let download = site.download(None);
    let cancel = CancellationToken::new();
    site.control.cut_after.store(100_000, Relaxed);
    assert!(download.run(&site.client, &cancel, |_| {}).await.is_err());
    site.control.cut_after.store(0, Relaxed);
    site.put("clip.mp4", &[2; 310_000]);
    let path = download.run(&site.client, &cancel, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), vec![2; 310_000]);
}

#[tokio::test]
async fn bad_checksums_and_cancelling_leave_nothing_behind() {
    let site = Site::new().await;
    site.put("clip.mp4", &[1; 200_000]);
    let download = site.download(Some("0".repeat(64)));
    let cancel = CancellationToken::new();
    assert!(matches!(download.run(&site.client, &cancel, |_| {}).await, Err(Error::Checksum)));
    assert!(!download.part.exists());

    let download = site.download(None);
    let stop = cancel.clone();
    let result = download.run(&site.client, &cancel, move |p| if p.done > 0 { stop.cancel() }).await;
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(!download.part.exists() && !download.marker().exists());
}

/// Downloads every wallpaper of the public catalog and checks it:
/// `cargo test -p catalog -- --ignored`
#[tokio::test]
#[ignore = "needs the internet"]
async fn the_public_catalog_downloads() {
    let url = Url::parse("https://raw.githubusercontent.com/4XW1N/rusted-bg-catalog/main/catalog.json").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let client = Client::new(dir.path().join("cache")).unwrap();
    let fetched = client.fetch(&url, None).await.unwrap();
    assert_eq!(fetched.freshness, Freshness::Current);
    assert!(!fetched.catalog.wallpapers.is_empty() && fetched.catalog.skipped.is_empty());
    for item in fetched.catalog.wallpapers {
        client.asset(item.thumbnail_url.as_ref().unwrap(), 5_000_000).await.unwrap();
        let download = Download::new(dir.path(), &item.id, item.video_url.clone(), item.sha256.clone());
        let file = download.run(&client, &CancellationToken::new(), |_| {}).await.unwrap();
        assert_eq!(std::fs::metadata(file).unwrap().len(), item.size_bytes, "{}", item.id);
    }
}
