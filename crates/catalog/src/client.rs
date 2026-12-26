use crate::manifest::{allowed, parse, Catalog};
use crate::Error;
use reqwest::header::{HeaderMap, ETAG, IF_NONE_MATCH, RETRY_AFTER};
use reqwest::{redirect, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

const MAX_CATALOG: usize = 8 * 1024 * 1024;
/// Cached artwork is checked for changes at most this often.
const REVALIDATE_AFTER: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone)]
pub struct Client {
    pub(crate) http: reqwest::Client,
    cache: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Freshness {
    /// Confirmed with the server just now.
    Current,
    /// The server could not be reached; this is the last good copy.
    Offline { reason: String },
}

#[derive(Clone, Debug)]
pub struct Fetched {
    pub catalog: Catalog,
    pub freshness: Freshness,
    /// Unix time of the last successful check.
    pub checked_at: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Meta {
    etag: Option<String>,
    checked_at: u64,
}

impl Client {
    pub fn new(cache: PathBuf) -> Result<Self, Error> {
        std::fs::create_dir_all(&cache)?;
        let http = reqwest::Client::builder()
            .user_agent(concat!("rusted-bg/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(30))
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 8 {
                    attempt.error("too many redirects")
                } else if allowed(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("redirected to an address that is not https")
                }
            }))
            .build()?;
        Ok(Self { http, cache })
    }

    fn slot(&self, url: &Url, extension: &str) -> PathBuf {
        let hash = Sha256::digest(url.as_str().as_bytes());
        let name: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
        self.cache.join(format!("{name}.{extension}"))
    }

    /// The last good copy of a catalog, without touching the network.
    pub fn cached(&self, url: &Url, release_base: Option<&str>) -> Option<Fetched> {
        let bytes = std::fs::read(self.slot(url, "json")).ok()?;
        let catalog = parse(&bytes, url, release_base).ok()?;
        let checked_at = read_meta(&self.slot(url, "meta")).checked_at;
        Some(Fetched { catalog, freshness: Freshness::Offline { reason: "Showing the saved copy".into() }, checked_at })
    }

    /// Fetches a catalog, using the cache when it is unchanged or the server is unreachable.
    pub async fn fetch(&self, url: &Url, release_base: Option<&str>) -> Result<Fetched, Error> {
        match self.fetch_online(url, release_base).await {
            Ok(fetched) => Ok(fetched),
            Err(error) => match self.cached(url, release_base) {
                Some(mut cached) => {
                    cached.freshness = Freshness::Offline { reason: error.to_string() };
                    Ok(cached)
                }
                None => Err(error),
            },
        }
    }

    async fn fetch_online(&self, url: &Url, release_base: Option<&str>) -> Result<Fetched, Error> {
        let (body, meta) = (self.slot(url, "json"), self.slot(url, "meta"));
        let known = std::fs::read(&body).ok().and_then(|b| parse(&b, url, release_base).ok());
        let etag = known.as_ref().and_then(|_| read_meta(&meta).etag);
        let response = self.get(url, etag.as_deref()).await?;
        let checked_at = now();
        if response.status() == StatusCode::NOT_MODIFIED {
            if let Some(catalog) = known {
                write_meta(&meta, &Meta { etag, checked_at })?;
                return Ok(Fetched { catalog, freshness: Freshness::Current, checked_at });
            }
        }
        let etag = header(response.headers(), ETAG);
        let bytes = read_limited(response, MAX_CATALOG).await?;
        // Only a catalog that parses may replace the saved copy.
        let catalog = parse(&bytes, url, release_base)?;
        write_atomic(&body, &bytes)?;
        write_meta(&meta, &Meta { etag, checked_at })?;
        Ok(Fetched { catalog, freshness: Freshness::Current, checked_at })
    }

    /// Fetches a thumbnail or a preview clip into the cache and returns its path.
    pub async fn asset(&self, url: &Url, max_bytes: usize) -> Result<PathBuf, Error> {
        let (body, meta_path) = (self.slot(url, "asset"), self.slot(url, "asset-meta"));
        let exists = body.exists();
        let meta = read_meta(&meta_path);
        if exists && now().saturating_sub(meta.checked_at) < REVALIDATE_AFTER.as_secs() {
            return Ok(body);
        }
        let fetch = async {
            let response = self.get(url, meta.etag.as_deref().filter(|_| exists)).await?;
            let etag = if response.status() == StatusCode::NOT_MODIFIED {
                meta.etag.clone()
            } else {
                let etag = header(response.headers(), ETAG);
                let bytes = read_limited(response, max_bytes).await?;
                write_atomic(&body, &bytes)?;
                etag
            };
            write_meta(&meta_path, &Meta { etag, checked_at: now() })
        };
        match fetch.await {
            Err(error) if !exists => Err(error),
            _ => Ok(body),
        }
    }

    pub(crate) async fn get(&self, url: &Url, etag: Option<&str>) -> Result<Response, Error> {
        if !allowed(url) {
            return Err(Error::Invalid(format!("{url} is not an https address")));
        }
        let mut request = self.http.get(url.clone());
        if let Some(etag) = etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        check(request.send().await?)
    }
}

/// Turns HTTP failures into errors a person can act on.
pub(crate) fn check(response: Response) -> Result<Response, Error> {
    let status = response.status();
    if status.is_success() || status == StatusCode::NOT_MODIFIED {
        return Ok(response);
    }
    let number = |name: &str| response.headers().get(name)?.to_str().ok()?.parse::<u64>().ok();
    let exhausted = number("x-ratelimit-remaining") == Some(0);
    Err(match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => Error::NotFound,
        StatusCode::TOO_MANY_REQUESTS => Error::RateLimited(rate_limit_wait(&number)),
        StatusCode::FORBIDDEN if exhausted => Error::RateLimited(rate_limit_wait(&number)),
        other => Error::Http(other.as_u16()),
    })
}

fn rate_limit_wait(number: &dyn Fn(&str) -> Option<u64>) -> Option<u64> {
    number(RETRY_AFTER.as_str()).or_else(|| number("x-ratelimit-reset").map(|at| at.saturating_sub(now())))
}

pub(crate) async fn read_limited(mut response: Response, max: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > max {
            return Err(Error::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(crate) fn header(headers: &HeaderMap, name: reqwest::header::HeaderName) -> Option<String> {
    headers.get(name)?.to_str().ok().map(str::to_owned)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn read_meta(path: &Path) -> Meta {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_meta(path: &Path, meta: &Meta) -> Result<(), Error> {
    write_atomic(path, &serde_json::to_vec(meta).map_err(std::io::Error::other)?)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let temp = path.with_extension(format!("tmp{}", NEXT.fetch_add(1, Ordering::Relaxed)));
    let result = std::fs::write(&temp, bytes).and_then(|_| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    Ok(result?)
}
