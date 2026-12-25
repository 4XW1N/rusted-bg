use crate::Error;
use serde::Deserialize;
use std::collections::HashSet;
use url::{Host, Url};

pub const SCHEMA_VERSION: u64 = 1;
const MAX_ITEMS: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    pub wallpapers: Vec<Item>,
    /// Entries that were left out, with the reason, for the catalog's maintainer.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub category: String,
    pub tags: Vec<String>,
    pub thumbnail_url: Option<Url>,
    pub preview_url: Option<Url>,
    pub video_url: Url,
    pub width: u32,
    pub height: u32,
    pub duration_seconds: f64,
    pub size_bytes: u64,
    /// Lowercase hex.
    pub sha256: Option<String>,
    pub featured: bool,
}

#[derive(Deserialize)]
struct RawItem {
    id: String,
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    tags: Vec<String>,
    thumbnail_url: Option<String>,
    preview_url: Option<String>,
    video_url: String,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    duration_seconds: f64,
    #[serde(default)]
    size_bytes: u64,
    sha256: Option<String>,
    #[serde(default)]
    featured: bool,
}

/// Parses a catalog fetched from `base`. One bad entry is skipped, not fatal.
///
/// Addresses may be absolute, relative to the catalog file, or
/// `github-release:TAG/FILE`, which is resolved against `release_base`.
pub fn parse(bytes: &[u8], base: &Url, release_base: Option<&str>) -> Result<Catalog, Error> {
    // A byte-order mark is common when files are edited on Windows.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let root: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| Error::Invalid(e.to_string()))?;
    match root.get("schema_version").and_then(|v| v.as_u64()) {
        Some(SCHEMA_VERSION) => {}
        Some(other) => return Err(Error::UnsupportedSchema(other)),
        None => return Err(Error::Invalid("schema_version is missing".into())),
    }
    let entries = root
        .get("wallpapers")
        .and_then(|v| v.as_array())
        .ok_or_else(|| Error::Invalid("the wallpapers list is missing".into()))?;

    let mut catalog = Catalog::default();
    let mut seen = HashSet::new();
    for (index, entry) in entries.iter().enumerate().take(MAX_ITEMS) {
        let checked = RawItem::deserialize(entry)
            .map_err(|e| e.to_string())
            .and_then(|raw| convert(raw, base, release_base));
        match checked {
            Ok(item) if !seen.insert(item.id.clone()) => {
                catalog.skipped.push(format!("#{}: the id \"{}\" is used twice", index + 1, item.id));
            }
            Ok(item) => catalog.wallpapers.push(item),
            Err(reason) => catalog.skipped.push(format!("#{}: {reason}", index + 1)),
        }
    }
    if entries.len() > MAX_ITEMS {
        catalog.skipped.push(format!("only the first {MAX_ITEMS} wallpapers are shown"));
    }
    Ok(catalog)
}

fn convert(raw: RawItem, base: &Url, release_base: Option<&str>) -> Result<Item, String> {
    let id_ok = (1..=80).contains(&raw.id.len())
        && raw.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !id_ok {
        return Err("id must be 1 to 80 characters from a-z, 0-9, - and _".into());
    }
    let title = clean(&raw.title, 100);
    if title.is_empty() {
        return Err(format!("{}: title is empty", raw.id));
    }
    let link = |text: &str| resolve(text, base, release_base).map_err(|e| format!("{}: {e}", raw.id));
    let optional = |text: &Option<String>| match text.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => link(text).map(Some),
    };
    let sha256 = match raw.sha256.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(s) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => Some(s.to_ascii_lowercase()),
        Some(_) => return Err(format!("{}: sha256 must be 64 hexadecimal digits", raw.id)),
    };
    let (width, height) = parse_resolution(&raw.resolution);
    let category = clean(&raw.category, 40);
    Ok(Item {
        thumbnail_url: optional(&raw.thumbnail_url)?,
        preview_url: optional(&raw.preview_url)?,
        video_url: link(raw.video_url.trim())?,
        title,
        author: Some(clean(&raw.author, 80)).filter(|a| !a.is_empty()).unwrap_or_else(|| "Unknown".into()),
        description: clean(&raw.description, 2000),
        category: if category.is_empty() { "Other".into() } else { category },
        tags: raw.tags.iter().take(20).map(|t| clean(t, 40)).filter(|t| !t.is_empty()).collect(),
        width,
        height,
        duration_seconds: if raw.duration_seconds.is_finite() { raw.duration_seconds.max(0.0) } else { 0.0 },
        size_bytes: raw.size_bytes,
        sha256,
        featured: raw.featured,
        id: raw.id,
    })
}

fn clean(text: &str, max: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(max).collect();
    text.trim().to_owned()
}

fn parse_resolution(text: &str) -> (u32, u32) {
    text.split_once(['x', 'X', '×'])
        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
        .filter(|(w, h)| (1..=32768).contains(w) && (1..=32768).contains(h))
        .unwrap_or((0, 0))
}

fn resolve(text: &str, base: &Url, release_base: Option<&str>) -> Result<Url, String> {
    let url = if let Some(asset) = text.strip_prefix("github-release:") {
        let release_base = release_base.ok_or("github-release: links need a GitHub repository")?;
        Url::parse(&format!("{release_base}{asset}"))
    } else {
        base.join(text)
    }
    .map_err(|_| format!("\"{text}\" is not a valid address"))?;
    if allowed(&url) { Ok(url) } else { Err(format!("\"{text}\" must be an https address")) }
}

/// HTTPS everywhere; plain HTTP only to this machine, for the demo catalog and tests.
pub(crate) fn allowed(url: &Url) -> bool {
    let local = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    url.username().is_empty() && url.password().is_none() && (url.scheme() == "https" || url.scheme() == "http" && local)
}
