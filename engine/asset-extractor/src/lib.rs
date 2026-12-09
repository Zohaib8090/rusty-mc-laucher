//! Step 1 pipeline: extracts official Minecraft `client.jar` textures,
//! block/item models, blockstates, sounds, language files, and data packs
//! into a native asset directory with an `asset-manifest.json` index and SHA-256 digests.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::ZipArchive;

/// Errors returned while extracting assets from a Minecraft `client.jar`.
#[derive(Debug, Error)]
pub enum AssetExtractError {
    #[error("client.jar path must not be empty")]
    EmptyPath,
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("manifest serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Summary of assets extracted from an official `client.jar`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedAssets {
    pub output_dir: PathBuf,
    pub jar_sha256: String,
    pub texture_count: usize,
    pub model_count: usize,
    pub blockstate_count: usize,
    pub sound_count: usize,
    pub lang_count: usize,
    pub data_count: usize,
    pub file_hashes: BTreeMap<String, String>,
}

impl ExtractedAssets {
    /// Total number of extracted files across all categories.
    pub fn total_files(&self) -> usize {
        self.texture_count
            + self.model_count
            + self.blockstate_count
            + self.sound_count
            + self.lang_count
            + self.data_count
    }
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

/// Computes the lowercase hex SHA-256 digest of a file on disk.
pub fn sha256_file(path: &Path) -> Result<String, AssetExtractError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

/// Classifies whether an archive entry belongs to extractable game assets or data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetCategory {
    Texture,
    Model,
    Blockstate,
    Sound,
    Lang,
    Data,
}

fn classify_entry(rel_path: &str) -> Option<AssetCategory> {
    if rel_path.starts_with("assets/") && rel_path.contains("/textures/") {
        Some(AssetCategory::Texture)
    } else if rel_path.starts_with("assets/") && rel_path.contains("/models/") {
        Some(AssetCategory::Model)
    } else if rel_path.starts_with("assets/") && rel_path.contains("/blockstates/") {
        Some(AssetCategory::Blockstate)
    } else if rel_path.starts_with("assets/") && rel_path.contains("/sounds/") {
        Some(AssetCategory::Sound)
    } else if rel_path.starts_with("assets/") && rel_path.contains("/lang/") {
        Some(AssetCategory::Lang)
    } else if rel_path.starts_with("data/") {
        Some(AssetCategory::Data)
    } else {
        None
    }
}

/// Validates the input `client.jar` path and returns an empty `ExtractedAssets` plan.
pub fn plan_extraction(
    client_jar: &Path,
    output_dir: &Path,
) -> Result<ExtractedAssets, AssetExtractError> {
    if client_jar.as_os_str().is_empty() {
        return Err(AssetExtractError::EmptyPath);
    }
    Ok(ExtractedAssets {
        output_dir: output_dir.to_path_buf(),
        ..Default::default()
    })
}

/// Extracts textures, models, blockstates, sounds, lang files, and data packs
/// from an official Minecraft `client.jar` into `output_dir`, writing `asset-manifest.json`
/// with SHA-256 digests. If `asset-manifest.json` already matches `client.jar`'s SHA-256,
/// returns the cached manifest without re-extracting.
pub fn extract_client_jar(
    client_jar: &Path,
    output_dir: &Path,
) -> Result<ExtractedAssets, AssetExtractError> {
    let mut summary = plan_extraction(client_jar, output_dir)?;
    let jar_sha256 = sha256_file(client_jar)?;
    let manifest_path = output_dir.join("asset-manifest.json");

    if manifest_path.exists() {
        if let Ok(existing_raw) = fs::read_to_string(&manifest_path) {
            if let Ok(existing) = serde_json::from_str::<ExtractedAssets>(&existing_raw) {
                if existing.jar_sha256 == jar_sha256 {
                    return Ok(existing);
                }
            }
        }
    }

    summary.jar_sha256 = jar_sha256;

    let file = File::open(client_jar)?;
    let mut archive = ZipArchive::new(file)?;

    fs::create_dir_all(output_dir)?;

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }

        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let rel_str = enclosed.to_string_lossy().replace('\\', "/");
        let Some(category) = classify_entry(&rel_str) else {
            continue;
        };

        let mut content = Vec::new();
        entry.read_to_end(&mut content)?;
        let file_sha256 = sha256_hex(&content);

        let target_path = output_dir.join(&enclosed);
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target_path, &content)?;
        summary.file_hashes.insert(rel_str, file_sha256);

        match category {
            AssetCategory::Texture => summary.texture_count += 1,
            AssetCategory::Model => summary.model_count += 1,
            AssetCategory::Blockstate => summary.blockstate_count += 1,
            AssetCategory::Sound => summary.sound_count += 1,
            AssetCategory::Lang => summary.lang_count += 1,
            AssetCategory::Data => summary.data_count += 1,
        }
    }

    let manifest_json = serde_json::to_string_pretty(&summary)?;
    fs::write(manifest_path, manifest_json)?;

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rusty_launcher_asset_test_{}_{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plan_extraction_rejects_empty_path() {
        let err = plan_extraction(Path::new(""), Path::new("assets")).unwrap_err();
        assert!(matches!(err, AssetExtractError::EmptyPath));
    }

    #[test]
    fn extracts_assets_with_sha256_and_skips_class_files() {
        let root = temp_dir("extract_sha256");
        let jar_path = root.join("client.jar");
        let out_dir = root.join("extracted");

        {
            let jar_file = File::create(&jar_path).unwrap();
            let mut writer = ZipWriter::new(jar_file);
            let opts = SimpleFileOptions::default();

            writer
                .start_file("assets/minecraft/textures/block/stone.png", opts)
                .unwrap();
            writer.write_all(b"PNGDATA").unwrap();

            writer
                .start_file("assets/minecraft/models/block/stone.json", opts)
                .unwrap();
            writer.write_all(br#"{"parent":"block/cube_all"}"#).unwrap();

            writer
                .start_file("assets/minecraft/blockstates/stone.json", opts)
                .unwrap();
            writer.write_all(br#"{"variants":{}}"#).unwrap();

            writer
                .start_file("assets/minecraft/lang/en_us.json", opts)
                .unwrap();
            writer.write_all(br#"{"block.minecraft.stone":"Stone"}"#).unwrap();

            writer
                .start_file("net/minecraft/client/Main.class", opts)
                .unwrap();
            writer.write_all(b"\xCA\xFE\xBA\xBE").unwrap();

            writer.finish().unwrap();
        }

        let summary = extract_client_jar(&jar_path, &out_dir).unwrap();
        assert_eq!(summary.jar_sha256.len(), 64);
        assert_eq!(
            summary
                .file_hashes
                .get("assets/minecraft/textures/block/stone.png")
                .map(String::as_str),
            Some(sha256_hex(b"PNGDATA").as_str())
        );
        assert_eq!(summary.total_files(), 4);
        assert!(!out_dir.join("net/minecraft/client/Main.class").exists());

        // Second call hits the SHA-256 manifest cache.
        let cached = extract_client_jar(&jar_path, &out_dir).unwrap();
        assert_eq!(cached, summary);

        let _ = fs::remove_dir_all(&root);
    }
}
