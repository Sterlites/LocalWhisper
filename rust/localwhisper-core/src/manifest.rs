use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default = "default_true")]
    pub required: bool,
    #[serde(default)]
    pub role: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default)]
pub struct ManifestVerificationResult {
    pub all_valid: bool,
    pub missing_files: Vec<String>,
    pub mismatched_files: Vec<String>,
    pub checked_count: usize,
}

impl ManifestVerificationResult {
    pub fn summary(&self) -> String {
        if self.all_valid {
            return format!("Verified {} bundle file(s).", self.checked_count);
        }
        let mut parts = Vec::new();
        if !self.missing_files.is_empty() {
            parts.push(format!("missing: {}", self.missing_files.join(", ")));
        }
        if !self.mismatched_files.is_empty() {
            parts.push(format!(
                "checksum mismatch: {}",
                self.mismatched_files.join(", ")
            ));
        }
        parts.join(" | ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelManifest {
    #[serde(default = "default_schema")]
    pub schema_version: i32,
    #[serde(default)]
    pub upstream_repo: String,
    #[serde(default)]
    pub upstream_commit: String,
    #[serde(default)]
    pub tinyasr_api_version: u32,
    #[serde(default)]
    pub files: Vec<ManifestEntry>,
}

fn default_schema() -> i32 {
    1
}

impl ModelManifest {
    pub fn load(path: &Path) -> Option<Self> {
        let json = fs::read_to_string(path).ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Verify files on disk rooted at `app_dir`.
    pub fn verify(&self, app_dir: &Path) -> ManifestVerificationResult {
        let mut res = ManifestVerificationResult {
            all_valid: true,
            ..Default::default()
        };

        for entry in &self.files {
            if entry.path.trim().is_empty() {
                continue;
            }
            let full = app_dir.join(&entry.path);
            if !full.exists() {
                if entry.required {
                    res.missing_files.push(entry.path.clone());
                    res.all_valid = false;
                }
                continue;
            }
            res.checked_count += 1;
            if entry.sha256.trim().is_empty() {
                continue;
            }
            let Ok(bytes) = fs::read(&full) else {
                res.mismatched_files.push(entry.path.clone());
                res.all_valid = false;
                continue;
            };
            if entry.size_bytes > 0 && bytes.len() as u64 != entry.size_bytes {
                res.mismatched_files.push(entry.path.clone());
                res.all_valid = false;
                continue;
            }
            let actual = compute_sha256_hex(&bytes);
            if !actual.eq_ignore_ascii_case(entry.sha256.trim()) {
                res.mismatched_files.push(entry.path.clone());
                res.all_valid = false;
            }
        }
        res
    }

    /// Verify statically embedded model bytes (used by the single-binary Windows executable).
    /// Skips `native_runtime_win_x64` (`tinyasr.dll`) because TinyASR is statically linked.
    pub fn verify_embedded(&self, embedded: &HashMap<&str, &[u8]>) -> ManifestVerificationResult {
        let mut res = ManifestVerificationResult {
            all_valid: true,
            ..Default::default()
        };

        for entry in &self.files {
            if entry.path.trim().is_empty() || entry.role == "native_runtime_win_x64" {
                continue;
            }
            let Some(bytes) = embedded.get(entry.path.as_str()) else {
                if entry.required {
                    res.missing_files.push(entry.path.clone());
                    res.all_valid = false;
                }
                continue;
            };
            res.checked_count += 1;
            if entry.size_bytes > 0 && bytes.len() as u64 != entry.size_bytes {
                res.mismatched_files.push(entry.path.clone());
                res.all_valid = false;
                continue;
            }
            let actual = compute_sha256_hex(bytes);
            if !actual.eq_ignore_ascii_case(entry.sha256.trim()) {
                res.mismatched_files.push(entry.path.clone());
                res.all_valid = false;
            }
        }
        res
    }
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Decompresses a gzip-compressed model blob strictly in memory (zero temp-file extraction).
pub fn gunzip_in_memory(gz_bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut decoder = GzDecoder::new(gz_bytes);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out)?;
    Ok(out)
}
