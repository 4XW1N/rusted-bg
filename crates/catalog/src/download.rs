use crate::client::{check, header};
use crate::manifest::allowed;
use crate::{Client, Error};
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use reqwest::StatusCode;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Refuse anything larger, so a wrong link cannot fill the disk.
const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

/// One download into a temporary file. The caller moves the finished file into place.
pub struct Download {
    pub url: Url,
    /// Where partial data is kept between attempts.
    pub part: PathBuf,
    pub sha256: Option<String>,
}

impl Download {
    /// Names the partial file after a catalog id, which the parser has made file-name safe.
    pub fn new(dir: &Path, id: &str, url: Url, sha256: Option<String>) -> Self {
        Self { url, part: dir.join(format!("{id}.part")), sha256 }
    }

    pub(crate) fn marker(&self) -> PathBuf {
        self.part.with_extension("part-info")
    }

    /// Deletes everything this download left on disk.
    pub fn discard(&self) {
        let _ = std::fs::remove_file(&self.part);
        let _ = std::fs::remove_file(self.marker());
    }

    /// Downloads, resuming an earlier attempt when the server can prove the file is unchanged.
    ///
    /// After a network failure the partial file is kept for a retry. Cancelling, or a
    /// checksum mismatch, removes it.
    pub async fn run(
        &self,
        client: &Client,
        cancel: &CancellationToken,
        progress: impl FnMut(Progress),
    ) -> Result<PathBuf, Error> {
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(Error::Cancelled),
            result = self.transfer(client, progress) => result,
        };
        match &result {
            Ok(_) => {
                let _ = std::fs::remove_file(self.marker());
            }
            Err(Error::Cancelled | Error::Checksum | Error::TooLarge | Error::NotFound) => self.discard(),
            Err(_) => {}
        }
        result.map(|_| self.part.clone())
    }

    async fn transfer(&self, client: &Client, mut progress: impl FnMut(Progress)) -> Result<(), Error> {
        if !allowed(&self.url) {
            return Err(Error::Invalid("the download address is not https".into()));
        }
        let have = std::fs::metadata(&self.part).map(|m| m.len()).unwrap_or(0);
        // The marker holds the address and the validator of the partial data.
        let validator = std::fs::read_to_string(self.marker())
            .ok()
            .and_then(|text| text.split_once('\n').filter(|(url, _)| *url == self.url.as_str()).map(|(_, v)| v.to_owned()))
            .filter(|_| have > 0);

        let mut request = client.http.get(self.url.clone());
        if let Some(validator) = &validator {
            request = request.header(RANGE, format!("bytes={have}-")).header(IF_RANGE, validator);
        }
        let mut response = request.send().await?;
        if response.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            response = client.http.get(self.url.clone()).send().await?;
        }
        let mut response = check(response)?;

        let resumed = response.status() == StatusCode::PARTIAL_CONTENT
            && header(response.headers(), CONTENT_RANGE).is_some_and(|r| r.starts_with(&format!("bytes {have}-")));
        if response.status() == StatusCode::PARTIAL_CONTENT && !resumed {
            return Err(Error::Network("unexpected range in the answer".into()));
        }
        let start = if resumed { have } else { 0 };
        let total = response.content_length().map(|n| n + start);
        if total.is_some_and(|t| t > MAX_BYTES) {
            return Err(Error::TooLarge);
        }

        let mut file = if resumed {
            tokio::fs::OpenOptions::new().append(true).open(&self.part).await?
        } else {
            let file = tokio::fs::File::create(&self.part).await?;
            // Weak ETags cannot be used to resume.
            let validator = header(response.headers(), ETAG)
                .filter(|e| !e.starts_with("W/"))
                .or_else(|| header(response.headers(), LAST_MODIFIED));
            match validator {
                Some(v) => std::fs::write(self.marker(), format!("{}\n{v}", self.url))?,
                None => {
                    let _ = std::fs::remove_file(self.marker());
                }
            }
            file
        };
        let mut done = start;
        progress(Progress { done, total });
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    done += chunk.len() as u64;
                    if done > MAX_BYTES {
                        return Err(Error::TooLarge);
                    }
                    file.write_all(&chunk).await?;
                    progress(Progress { done, total });
                }
                Ok(None) => break,
                Err(error) => {
                    // Keep what arrived, so a retry continues from here.
                    file.flush().await?;
                    return Err(error.into());
                }
            }
        }
        file.flush().await?;
        file.sync_all().await?;
        drop(file);
        if let Some(expected) = self.sha256.clone() {
            let path = self.part.clone();
            let actual = tokio::task::spawn_blocking(move || hash_file(&path)).await.map_err(std::io::Error::other)??;
            if actual != expected {
                return Err(Error::Checksum);
            }
        }
        Ok(())
    }
}

pub(crate) fn hash_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 18];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            n => hasher.update(&buffer[..n]),
        }
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
