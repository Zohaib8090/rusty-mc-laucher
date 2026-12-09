//! Launcher core: Mojang version manifests, instance management,
//! SHA-1/SHA-256 verification, vanilla game install and launch, Java runtime
//! discovery, and mod status tracking (no UI).

pub mod net;
pub mod vanilla;

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use fabric_bridge::ConversionStatus;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use thiserror::Error;

pub use net::{ensure_file, Fetch, FileStatus, UreqFetcher};
pub use vanilla::{launch_vanilla, LaunchCommand, LaunchOptions, LogStream, MojangEndpoints, Platform};

/// Errors returned by `mc-core` operations.
#[derive(Debug, Error)]
pub enum LauncherCoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("network error: {0}")]
    Http(String),
    #[error("download from {url} failed its SHA-1 check (expected {expected}, got {actual})")]
    HashMismatch {
        url: String,
        expected: String,
        actual: String,
    },
    #[error("Minecraft version '{0}' was not found in Mojang's version list")]
    UnknownVersion(String),
    #[error("this version cannot be launched yet: {0}")]
    Unsupported(String),
    #[error("this version needs Java {required} or newer, but no Java was found. Install Java {required} and set JAVA_HOME to its folder, or add its bin folder to PATH")]
    JavaMissing { required: u32 },
    #[error("this version needs Java {required} or newer, but the Java found is version {found}. Install Java {required} and set JAVA_HOME to it")]
    JavaTooOld { found: u32, required: u32 },
    #[error("could not check the Java version: {0}")]
    JavaCheckFailed(String),
}

/// Mojang release channel type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionType {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
}

/// Latest version pointers in Mojang's `version_manifest_v2.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

/// Single Minecraft version entry in Mojang's `version_manifest_v2.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: VersionType,
    pub url: String,
    pub sha1: String,
}

/// Parsed Mojang `version_manifest_v2.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionEntry>,
}

impl VersionManifest {
    /// Parses a Mojang `version_manifest_v2.json` payload.
    pub fn from_json(json: &str) -> Result<Self, LauncherCoreError> {
        Ok(serde_json::from_str(json)?)
    }

    /// Finds a version entry by ID (e.g. `"1.21.1"`).
    pub fn find(&self, id: &str) -> Option<&VersionEntry> {
        self.versions.iter().find(|v| v.id == id)
    }
}

/// Runtime backend for an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeKind {
    /// Clean-room native Rust engine (`engine/`).
    RustEngine,
    /// Traditional JVM Minecraft + Fabric Loader.
    JavaEdition,
}

/// A managed Minecraft instance profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceProfile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub runtime: RuntimeKind,
    pub memory_mb: u32,
    pub mods: Vec<InstalledMod>,
}

/// An installed Fabric mod and its AOT conversion status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledMod {
    pub mod_id: String,
    pub version: String,
    pub sha256: String,
    pub status: ConversionStatus,
}

/// Computes the lowercase hex SHA-256 digest of a byte slice.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Computes the lowercase hex SHA-1 digest of a byte slice (Mojang uses SHA-1 for downloads).
pub fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    let mut hex = String::with_capacity(40);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Verifies that `bytes` matches the expected hex SHA-256 digest.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    sha256_hex(bytes).eq_ignore_ascii_case(expected_hex)
}

/// Locates a Java executable from `JAVA_HOME` or `PATH` if available.
pub fn detect_java_executable() -> Option<std::path::PathBuf> {
    let exe_name = if cfg!(windows) { "java.exe" } else { "java" };
    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        let candidate = Path::new(&java_home).join("bin").join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Manages local Rusty-Launcher instances.
#[derive(Debug, Default)]
pub struct ProfileManager {
    profiles: Vec<InstanceProfile>,
}

impl ProfileManager {
    /// Creates an empty profile manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a profile manager seeded with sample starter instances for initial display.
    pub fn with_default_instances() -> Self {
        let mut mgr = Self::new();
        mgr.create_profile("survival-rust", "Industrial Survival", "1.21.1", RuntimeKind::RustEngine, 4096);
        mgr.create_profile("fabric-creative", "Fabric Sandbox", "1.21.1", RuntimeKind::JavaEdition, 8192);
        mgr
    }

    /// Adds a new instance profile.
    pub fn create_profile(
        &mut self,
        id: impl Into<String>,
        name: impl Into<String>,
        mc_version: impl Into<String>,
        runtime: RuntimeKind,
        memory_mb: u32,
    ) -> &InstanceProfile {
        self.profiles.push(InstanceProfile {
            id: id.into(),
            name: name.into(),
            mc_version: mc_version.into(),
            runtime,
            memory_mb,
            mods: Vec::new(),
        });
        self.profiles.last().expect("just pushed")
    }

    /// Lists all configured instance profiles.
    pub fn list_profiles(&self) -> &[InstanceProfile] {
        &self.profiles
    }

    /// Saves all profiles to `path` as JSON.
    pub fn save_to_file(&self, path: &Path) -> Result<(), LauncherCoreError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.profiles)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Loads profiles from `path`.
    pub fn load_from_file(path: &Path) -> Result<Self, LauncherCoreError> {
        let json = fs::read_to_string(path)?;
        let profiles: Vec<InstanceProfile> = serde_json::from_str(&json)?;
        Ok(Self { profiles })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_lists_instance_profiles() {
        let mut mgr = ProfileManager::new();
        mgr.create_profile(
            "survival-1",
            "Survival 1.21",
            "1.21.1",
            RuntimeKind::RustEngine,
            4096,
        );
        assert_eq!(mgr.list_profiles().len(), 1);
        assert_eq!(mgr.list_profiles()[0].name, "Survival 1.21");
    }

    #[test]
    fn parses_mojang_version_manifest_v2() {
        let sample = r#"{
            "latest": { "release": "1.21.1", "snapshot": "24w33a" },
            "versions": [
                {
                    "id": "1.21.1",
                    "type": "release",
                    "url": "https://piston-meta.mojang.com/v1/packages/abc/1.21.1.json",
                    "sha1": "deadbeef"
                }
            ]
        }"#;
        let manifest = VersionManifest::from_json(sample).unwrap();
        assert_eq!(manifest.latest.release, "1.21.1");
        assert!(manifest.find("1.21.1").is_some());
    }

    #[test]
    fn verifies_sha256_digest() {
        let expected = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";
        assert!(verify_sha256(b"hello world", expected));
        assert!(!verify_sha256(b"hello world!", expected));
    }
}
