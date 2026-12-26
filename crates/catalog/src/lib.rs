//! The online catalog: parsing, fetching with caching, and downloading.
//!
//! A catalog is data only. Nothing it contains is ever executed, every address must be
//! HTTPS, and ids are restricted so they are safe to use in file names.

mod client;
mod download;
pub mod loopback;
mod manifest;
mod update;

pub use client::{Client, Fetched, Freshness};
pub use download::{Download, Progress};
pub use manifest::{parse, Catalog, Item, SCHEMA_VERSION};
pub use update::Update;
pub use url::Url;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Cannot reach the server. Check your internet connection")]
    Network(String),
    #[error("The file was not found on the server (404)")]
    NotFound,
    #[error("GitHub is limiting requests. Try again {}", wait_text(*.0))]
    RateLimited(Option<u64>),
    #[error("The server answered with an error ({0})")]
    Http(u16),
    #[error("The catalog is not valid: {0}")]
    Invalid(String),
    #[error("This catalog uses format version {0}. Update Rusted BG to read it")]
    UnsupportedSchema(u64),
    #[error("The file is larger than allowed")]
    TooLarge,
    #[error("The download is damaged: its checksum does not match the catalog")]
    Checksum,
    #[error("Cancelled")]
    Cancelled,
    #[error("Cannot write to disk: {0}")]
    Io(#[from] std::io::Error),
}

fn wait_text(seconds: Option<u64>) -> String {
    match seconds {
        Some(s) if s < 90 => format!("in {} seconds", s.max(1)),
        Some(s) => format!("in about {} minutes", s.div_ceil(60)),
        None => "in a few minutes".into(),
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Error::Network(error.without_url().to_string())
    }
}

#[cfg(test)]
mod tests;
