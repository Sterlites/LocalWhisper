#![allow(dead_code)]
use localwhisper_core::manifest::{gunzip_in_memory, ManifestVerificationResult, ModelManifest};
use std::collections::HashMap;

pub const APP_VERSION: &str = env!("LOCALWHISPER_VERSION");
pub const BUILD_NUMBER: &str = env!("LOCALWHISPER_BUILD_NUMBER");
pub const BUILD_SHA: &str = env!("LOCALWHISPER_BUILD_SHA");

pub fn version_build_label() -> String {
    format!("v{APP_VERSION} · Build #{BUILD_NUMBER} ({BUILD_SHA})")
}

pub const MANIFEST_JSON: &str = include_str!("../../../models/manifest.json");
pub const DEFAULT_CONFIG_JSON: &str = include_str!("../../../config.json");
pub const DEFAULT_GLOSSARY_TXT: &str = include_str!("../../../glossary.txt");
pub const DEFAULT_OFFLINE_TEMPLATES_MD: &str =
    include_str!("../../../prompts/offline_templates.md");

pub const MODEL_EN_GZ: &[u8] = include_bytes!("../../../models/en-ru-uk.tzf.gz");
pub const MODEL_HI_GZ: &[u8] = include_bytes!("../../../models/hi-mr-ur.tzf.gz");
pub const MODEL_TINYLID_GZ: &[u8] = include_bytes!("../../../models/tinylid.bin.gz");
pub const MODEL_TINYPAR_GZ: &[u8] = include_bytes!("../../../models/tinypar.tpar.gz");
pub const MODEL_VAD_GZ: &[u8] = include_bytes!("../../../models/silero_vad.onnx.gz");

pub fn verify_embedded_bundle() -> Result<ManifestVerificationResult, String> {
    let manifest =
        ModelManifest::from_json(MANIFEST_JSON).map_err(|e| format!("manifest parse error: {e}"))?;
    let mut map: HashMap<&str, &[u8]> = HashMap::new();
    map.insert("models/en-ru-uk.tzf.gz", MODEL_EN_GZ);
    map.insert("models/hi-mr-ur.tzf.gz", MODEL_HI_GZ);
    map.insert("models/tinylid.bin.gz", MODEL_TINYLID_GZ);
    map.insert("models/tinypar.tpar.gz", MODEL_TINYPAR_GZ);
    map.insert("models/silero_vad.onnx.gz", MODEL_VAD_GZ);
    Ok(manifest.verify_embedded(&map))
}

pub struct DecompressedModels {
    pub en_tzf: Vec<u8>,
    pub hi_tzf: Vec<u8>,
    pub tinylid_bin: Vec<u8>,
    pub tinypar_tpar: Vec<u8>,
    pub silero_vad_onnx: Vec<u8>,
}

/// Decompresses all statically embedded `.gz` model packs strictly in memory (zero `%TEMP%` extraction).
pub fn decompress_all_in_memory() -> std::io::Result<DecompressedModels> {
    Ok(DecompressedModels {
        en_tzf: gunzip_in_memory(MODEL_EN_GZ)?,
        hi_tzf: gunzip_in_memory(MODEL_HI_GZ)?,
        tinylid_bin: gunzip_in_memory(MODEL_TINYLID_GZ)?,
        tinypar_tpar: gunzip_in_memory(MODEL_TINYPAR_GZ)?,
        silero_vad_onnx: gunzip_in_memory(MODEL_VAD_GZ)?,
    })
}
