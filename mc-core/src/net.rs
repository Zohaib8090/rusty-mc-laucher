//! Downloads with SHA-1 checks and skip-if-valid behaviour.
//!
//! [`Fetch`] is the seam that keeps tests offline: production code uses
//! [`UreqFetcher`], tests pass a fixture map.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{sha1_hex, LauncherCoreError};

/// Source of file bytes for downloads.
pub trait Fetch {
    /// Returns the full response body for `url`.
    fn fetch(&self, url: &str) -> Result<Vec<u8>, LauncherCoreError>;
}

/// HTTPS downloader used by the real launcher.
pub struct UreqFetcher {
    agent: ureq::Agent,
}

impl Default for UreqFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqFetcher {
    /// Creates a downloader with connect and read timeouts.
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .user_agent(concat!("rusty-launcher/", env!("CARGO_PKG_VERSION")))
            .build();
        Self { agent }
    }
}

impl Fetch for UreqFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, LauncherCoreError> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|e| LauncherCoreError::Http(format!("{url}: {e}")))?;
        let mut body = Vec::new();
        response.into_reader().read_to_end(&mut body)?;
        Ok(body)
    }
}

/// Outcome of [`ensure_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    /// The file was already on disk and matched its SHA-1, so nothing was downloaded.
    Cached,
    /// The file was missing or invalid and has been downloaded and verified.
    Downloaded,
}

/// Makes sure `path` holds the file at `url`.
///
/// If `path` exists and (when `sha1` is given) its SHA-1 matches, nothing is fetched.
/// Otherwise the body is fetched, checked against `sha1`, and written atomically
/// through a `.part` file. A body that fails the check is never written.
pub fn ensure_file(
    fetch: &dyn Fetch,
    url: &str,
    path: &Path,
    sha1: Option<&str>,
) -> Result<FileStatus, LauncherCoreError> {
    if path.is_file() {
        match sha1 {
            None => return Ok(FileStatus::Cached),
            Some(expected) => {
                let existing = fs::read(path)?;
                if sha1_hex(&existing).eq_ignore_ascii_case(expected) {
                    return Ok(FileStatus::Cached);
                }
            }
        }
    }

    let body = fetch.fetch(url)?;
    if let Some(expected) = sha1 {
        let actual = sha1_hex(&body);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(LauncherCoreError::HashMismatch {
                url: url.to_string(),
                expected: expected.to_string(),
                actual,
            });
        }
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = partial_path(path);
    fs::write(&partial, &body)?;
    fs::rename(&partial, path)?;
    Ok(FileStatus::Downloaded)
}

/// Temporary name used while a download is written (`<name>.part`).
pub(crate) fn partial_path(path: &Path) -> PathBuf {
    let mut name: OsString = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}
