//! Finds a newer version of the program itself among the releases on GitHub.

use crate::{client::read_limited, manifest::allowed, Client, Error};
use serde::Deserialize;
use url::Url;

/// Always the project's own releases, whatever catalog the settings name.
/// A test build can name another address.
const LATEST: &str = match option_env!("RUSTED_BG_UPDATE_URL") {
    Some(url) => url,
    None => "https://api.github.com/repos/4XW1N/rusted-bg/releases/latest",
};
const MAX_ANSWER: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub url: Url,
    pub sha256: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

/// `1.2` and `v1.2.0` are the same version. Anything else than numbers is not a version.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut all = [0; 3];
    for (index, number) in all.iter_mut().enumerate() {
        match parts.next() {
            Some(part) => *number = part.parse().ok()?,
            None if index > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some(all)
}

pub(crate) fn newer(answer: &[u8], current: &str, file: &str) -> Result<Option<Update>, Error> {
    let release: Release =
        serde_json::from_slice(answer).map_err(|e| Error::Invalid(e.to_string()))?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let (Some(offered), Some(own)) = (numbers(&release.tag_name), numbers(current)) else {
        return Ok(None);
    };
    if offered <= own {
        return Ok(None);
    }
    // A release may leave out a system. Without a checksum the file is never installed.
    let Some(asset) = release.assets.into_iter().find(|a| a.name == file) else {
        return Ok(None);
    };
    let Some(sha256) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) else {
        return Ok(None);
    };
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let Some(url) = Url::parse(&asset.browser_download_url).ok().filter(allowed) else {
        return Ok(None);
    };
    Ok(Some(Update {
        version: release.tag_name.trim_start_matches('v').to_owned(),
        sha256: sha256.to_ascii_lowercase(),
        size: asset.size,
        url,
    }))
}

impl Client {
    /// The newest release, if it is newer than `current` and has `file`.
    pub async fn update(&self, current: &str, file: &str) -> Result<Option<Update>, Error> {
        let url = Url::parse(LATEST).map_err(|e| Error::Invalid(e.to_string()))?;
        let response = self.get(&url, None).await?;
        newer(&read_limited(response, MAX_ANSWER).await?, current, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, extra: &str, digest: &str, url: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}"{extra},"assets":[{{"name":"app.exe","size":5,"digest":{digest},"browser_download_url":"{url}"}}]}}"#
        )
        .into_bytes()
    }

    fn good() -> String {
        format!("\"sha256:{}\"", "AB".repeat(32))
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(numbers("v1.0"), numbers("1.0.0"));
        assert!(numbers("1.10.0") > numbers("1.9.9"));
        for bad in ["", "v", "1.x", "1.0-beta", "1.2.3.4"] {
            assert_eq!(numbers(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_newer_release_counts() {
        let find = |tag: &str, extra: &str| {
            newer(&answer(tag, extra, &good(), "https://x.test/a"), "1.1.0", "app.exe").unwrap()
        };
        let update = find("v1.2", "").unwrap();
        assert_eq!((update.version.as_str(), update.size), ("1.2", 5));
        assert_eq!(update.sha256, "ab".repeat(32));
        assert_eq!(find("v1.1", ""), None);
        assert_eq!(find("v1.0", ""), None);
        assert_eq!(find("nightly", ""), None);
        assert_eq!(find("v1.2", r#","prerelease":true"#), None);
        assert_eq!(find("v1.2", r#","draft":true"#), None);
    }

    #[test]
    fn a_file_that_cannot_be_checked_is_refused() {
        let find = |digest: &str, url: &str, file: &str| {
            newer(&answer("v2.0", "", digest, url), "1.1.0", file).unwrap()
        };
        assert!(find(&good(), "https://x.test/a", "app.exe").is_some());
        assert_eq!(find(&good(), "https://x.test/a", "other.apk"), None);
        assert_eq!(find("null", "https://x.test/a", "app.exe"), None);
        assert_eq!(find("\"sha256:12\"", "https://x.test/a", "app.exe"), None);
        assert_eq!(find(&good(), "http://x.test/a", "app.exe"), None);
        assert!(newer(b"<html>", "1.1.0", "app.exe").is_err());
    }
}
