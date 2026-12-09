//! Step 2 pipeline: parses Fabric `.jar` archives, remaps Tiny v2 mappings,
//! inspects Mixin configs, and converts JVM bytecode ahead-of-time into WASM modules.

pub mod classfile;
pub mod tiny_v2;
pub mod wasm_emit;

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::ZipArchive;

use classfile::{parse_class, ClassParseError, JvmMethod};
use tiny_v2::TinyV2Mappings;
use wasm_emit::compile_methods_to_wasm;

/// Errors returned while converting a Fabric `.jar` mod.
#[derive(Debug, Error)]
pub enum BridgeError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid fabric.mod.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("missing fabric.mod.json in archive")]
    MissingModJson,
    #[error("class parse error: {0}")]
    ClassParse(#[from] ClassParseError),
}

/// Conversion status badge surfaced in the Desktop and Android UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConversionStatus {
    /// Mod ships or targets native Rust/WASM hooks directly.
    NativeReady,
    /// Fabric mod bytecode was AOT-converted to WASM.
    AotConverted,
    /// Only textures, models, or data packs were present.
    AssetsOnly,
    /// Mod relies on unsupported Mixin targets or JVM-only APIs.
    UnsupportedMixin,
}

impl ConversionStatus {
    /// Human-readable badge label matching the UI design spec.
    pub fn badge_label(self) -> &'static str {
        match self {
            Self::NativeReady => "Native Ready",
            Self::AotConverted => "AOT Converted",
            Self::AssetsOnly => "Assets Only",
            Self::UnsupportedMixin => "Unsupported Mixin",
        }
    }
}

/// Subset of `fabric.mod.json` fields needed for AOT conversion.
#[derive(Debug, Clone, Deserialize)]
struct FabricModJson {
    id: String,
    version: String,
    #[serde(default)]
    mixins: Vec<serde_json::Value>,
}

/// Metadata parsed from `fabric.mod.json` inside a Fabric mod archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricModManifest {
    pub id: String,
    pub version: String,
    pub status: ConversionStatus,
}

/// Output of running the Step 2 AOT converter on a Fabric `.jar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertedMod {
    pub manifest: FabricModManifest,
    pub jar_sha256: String,
    pub wasm_sha256: Option<String>,
    pub wasm_bytes: Option<Vec<u8>>,
    pub exported_methods: Vec<String>,
    pub remapped_classes: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn sha256_file(path: &Path) -> Result<String, io::Error> {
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

/// Parses and AOT-converts a Fabric `.jar` archive into a WASM module when supported.
pub fn convert_fabric_jar(
    jar_path: &Path,
    mappings: Option<&TinyV2Mappings>,
) -> Result<ConvertedMod, BridgeError> {
    let jar_sha256 = sha256_file(jar_path)?;
    let file = File::open(jar_path)?;
    let mut archive = ZipArchive::new(file)?;

    let mod_json: FabricModJson = {
        let mut entry = archive
            .by_name("fabric.mod.json")
            .map_err(|_| BridgeError::MissingModJson)?;
        let mut raw = String::new();
        entry.read_to_string(&mut raw)?;
        serde_json::from_str(&raw)?
    };

    let has_mixins = !mod_json.mixins.is_empty();
    let mut has_assets_or_data = false;
    let mut parsed_classes = Vec::new();

    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if name.starts_with("assets/") || name.starts_with("data/") {
            has_assets_or_data = true;
        } else if name.ends_with(".class") {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            parsed_classes.push(parse_class(&bytes)?);
        }
    }

    let mut remapped_classes = Vec::new();
    let mut compilable: Vec<(String, JvmMethod)> = Vec::new();

    for cls in &parsed_classes {
        let mapped_cls = mappings
            .map(|m| m.remap_class(&cls.this_class).to_string())
            .unwrap_or_else(|| cls.this_class.clone());
        remapped_classes.push(mapped_cls.clone());

        for method in &cls.methods {
            if method.name == "<init>" || method.name == "<clinit>" || method.code.is_empty() {
                continue;
            }
            let mapped_method = mappings
                .map(|m| {
                    m.remap_method(&cls.this_class, &method.name, &method.descriptor)
                        .to_string()
                })
                .unwrap_or_else(|| method.name.clone());
            compilable.push((mapped_method, method.clone()));
        }
    }

    if has_mixins {
        return Ok(ConvertedMod {
            manifest: FabricModManifest {
                id: mod_json.id,
                version: mod_json.version,
                status: ConversionStatus::UnsupportedMixin,
            },
            jar_sha256,
            wasm_sha256: None,
            wasm_bytes: None,
            exported_methods: Vec::new(),
            remapped_classes,
        });
    }

    if parsed_classes.is_empty() {
        let status = if has_assets_or_data {
            ConversionStatus::AssetsOnly
        } else {
            ConversionStatus::NativeReady
        };
        return Ok(ConvertedMod {
            manifest: FabricModManifest {
                id: mod_json.id,
                version: mod_json.version,
                status,
            },
            jar_sha256,
            wasm_sha256: None,
            wasm_bytes: None,
            exported_methods: Vec::new(),
            remapped_classes,
        });
    }

    let method_refs: Vec<(&str, &JvmMethod)> = compilable
        .iter()
        .map(|(name, method)| (name.as_str(), method))
        .collect();

    match compile_methods_to_wasm(&method_refs) {
        Ok(wasm_bytes) => {
            let wasm_sha256 = Some(sha256_hex(&wasm_bytes));
            let exported_methods = compilable.into_iter().map(|(name, _)| name).collect();
            Ok(ConvertedMod {
                manifest: FabricModManifest {
                    id: mod_json.id,
                    version: mod_json.version,
                    status: ConversionStatus::AotConverted,
                },
                jar_sha256,
                wasm_sha256,
                wasm_bytes: Some(wasm_bytes),
                exported_methods,
                remapped_classes,
            })
        }
        Err(_) => Ok(ConvertedMod {
            manifest: FabricModManifest {
                id: mod_json.id,
                version: mod_json.version,
                status: ConversionStatus::UnsupportedMixin,
            },
            jar_sha256,
            wasm_sha256: None,
            wasm_bytes: None,
            exported_methods: Vec::new(),
            remapped_classes,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_minimal_add_class(class_name: &str, method_name: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
        out.extend_from_slice(&0u16.to_be_bytes()); // minor
        out.extend_from_slice(&61u16.to_be_bytes()); // major (Java 17)

        // Constant pool (6 entries => count = 7):
        // 1: Utf8 class_name
        // 2: Class -> 1
        // 3: Utf8 "java/lang/Object"
        // 4: Class -> 3
        // 5: Utf8 method_name
        // 6: Utf8 "(II)I"
        // 7: Utf8 "Code"
        out.extend_from_slice(&8u16.to_be_bytes());

        let push_utf8 = |buf: &mut Vec<u8>, s: &str| {
            buf.push(1);
            buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
            buf.extend_from_slice(s.as_bytes());
        };

        push_utf8(&mut out, class_name); // #1
        out.push(7);
        out.extend_from_slice(&1u16.to_be_bytes()); // #2 Class -> #1
        push_utf8(&mut out, "java/lang/Object"); // #3
        out.push(7);
        out.extend_from_slice(&3u16.to_be_bytes()); // #4 Class -> #3
        push_utf8(&mut out, method_name); // #5
        push_utf8(&mut out, "(II)I"); // #6
        push_utf8(&mut out, "Code"); // #7

        out.extend_from_slice(&0x0021u16.to_be_bytes()); // access_flags: public super
        out.extend_from_slice(&2u16.to_be_bytes()); // this_class = #2
        out.extend_from_slice(&4u16.to_be_bytes()); // super_class = #4
        out.extend_from_slice(&0u16.to_be_bytes()); // interfaces_count
        out.extend_from_slice(&0u16.to_be_bytes()); // fields_count

        // 1 method: public static int method_name(int, int)
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&0x0009u16.to_be_bytes()); // public static
        out.extend_from_slice(&5u16.to_be_bytes()); // name = #5
        out.extend_from_slice(&6u16.to_be_bytes()); // desc = #6
        out.extend_from_slice(&1u16.to_be_bytes()); // attributes_count = 1 ("Code")

        // Code attribute: iload_0 (0x1A), iload_1 (0x1B), iadd (0x60), ireturn (0xAC)
        let bytecode = [0x1A, 0x1B, 0x60, 0xAC];
        let attr_len = 2 + 2 + 4 + bytecode.len() + 2 + 2;
        out.extend_from_slice(&7u16.to_be_bytes()); // attr_name = #7 ("Code")
        out.extend_from_slice(&(attr_len as u32).to_be_bytes());
        out.extend_from_slice(&2u16.to_be_bytes()); // max_stack
        out.extend_from_slice(&2u16.to_be_bytes()); // max_locals
        out.extend_from_slice(&(bytecode.len() as u32).to_be_bytes());
        out.extend_from_slice(&bytecode);
        out.extend_from_slice(&0u16.to_be_bytes()); // exception_table_length
        out.extend_from_slice(&0u16.to_be_bytes()); // code attributes_count

        out
    }

    fn temp_jar(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rusty_launcher_bridge_{}_{}.jar",
            name,
            std::process::id()
        ))
    }

    #[test]
    fn conversion_status_labels_match_spec() {
        assert_eq!(ConversionStatus::NativeReady.badge_label(), "Native Ready");
        assert_eq!(ConversionStatus::AotConverted.badge_label(), "AOT Converted");
        assert_eq!(ConversionStatus::AssetsOnly.badge_label(), "Assets Only");
        assert_eq!(
            ConversionStatus::UnsupportedMixin.badge_label(),
            "Unsupported Mixin"
        );
    }

    #[test]
    fn tiny_v2_remaps_class_and_method() {
        let tiny = "tiny\t2\t0\tintermediary\tnamed\nc\tcom/example/class_1\tcom/example/MathUtil\n\tm\t(II)I\tmethod_1\tadd\n";
        let mappings = TinyV2Mappings::parse(tiny).unwrap();
        assert_eq!(
            mappings.remap_class("com/example/class_1"),
            "com/example/MathUtil"
        );
        assert_eq!(
            mappings.remap_method("com/example/class_1", "method_1", "(II)I"),
            "add"
        );
    }

    #[test]
    fn converts_fabric_jar_with_class_to_wasm() {
        let jar_path = temp_jar("aot_add");
        let class_bytes = build_minimal_add_class("com/example/class_1", "method_1");
        let tiny = "tiny\t2\t0\tintermediary\tnamed\nc\tcom/example/class_1\tcom/example/MathUtil\n\tm\t(II)I\tmethod_1\tadd\n";
        let mappings = TinyV2Mappings::parse(tiny).unwrap();

        {
            let file = File::create(&jar_path).unwrap();
            let mut writer = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            writer.start_file("fabric.mod.json", opts).unwrap();
            writer
                .write_all(br#"{"schemaVersion":1,"id":"example-mod","version":"1.0.0"}"#)
                .unwrap();

            writer
                .start_file("com/example/class_1.class", opts)
                .unwrap();
            writer.write_all(&class_bytes).unwrap();

            writer.finish().unwrap();
        }

        let converted = convert_fabric_jar(&jar_path, Some(&mappings)).unwrap();
        assert_eq!(converted.manifest.id, "example-mod");
        assert_eq!(converted.manifest.status, ConversionStatus::AotConverted);
        assert_eq!(converted.jar_sha256.len(), 64);
        assert_eq!(converted.wasm_sha256.as_ref().map(String::len), Some(64));
        assert_eq!(converted.remapped_classes, vec!["com/example/MathUtil"]);
        assert_eq!(converted.exported_methods, vec!["add"]);
        let wasm = converted.wasm_bytes.expect("wasm bytes");
        assert_eq!(&wasm[0..4], b"\0asm");

        let _ = std::fs::remove_file(&jar_path);
    }
}
