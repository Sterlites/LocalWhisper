use std::fs;
use std::path::{Path, PathBuf};

pub struct AppRootResolver;

impl AppRootResolver {
    /// Walks up from `base_dir` (and optionally `current_dir`) to locate the repo/bundle root
    /// containing `models/manifest.json` and `models/en-ru-uk.tzf.gz`.
    pub fn resolve(base_dir: Option<&Path>, current_dir: Option<&Path>) -> PathBuf {
        if let Some(base) = base_dir {
            if let Some(found) = Self::walk_up_for_bundle(base) {
                return found;
            }
        }
        if let Some(cur) = current_dir {
            if let Some(found) = Self::walk_up_for_bundle(cur) {
                return found;
            }
        }
        base_dir
            .map(PathBuf::from)
            .or_else(|| current_dir.map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Resolves the writable directory for user overrides (`config.local.json`, custom `glossary.txt`,
    /// `prompts/offline_templates.md`, and transient logs). Prefers the directory beside the running
    /// executable if writable, falling back to `%LOCALAPPDATA%\LocalWhisper`.
    pub fn resolve_writable_data_dir(exe_dir: &Path, local_app_data: Option<&Path>) -> PathBuf {
        if Self::is_dir_writable(exe_dir) {
            return exe_dir.to_path_buf();
        }
        if let Some(lad) = local_app_data {
            let fallback = lad.join("LocalWhisper");
            let _ = fs::create_dir_all(&fallback);
            return fallback;
        }
        exe_dir.to_path_buf()
    }

    fn is_dir_writable(dir: &Path) -> bool {
        let probe = dir.join(".lw_write_probe.tmp");
        match fs::write(&probe, b"ok") {
            Ok(_) => {
                let _ = fs::remove_file(&probe);
                true
            }
            Err(_) => false,
        }
    }

    fn walk_up_for_bundle(start: &Path) -> Option<PathBuf> {
        let mut cur = fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
        for _ in 0..8 {
            let manifest = cur.join("models").join("manifest.json");
            let en_pack = cur.join("models").join("en-ru-uk.tzf.gz");
            if manifest.is_file() && en_pack.is_file() {
                return Some(cur);
            }
            if !cur.pop() {
                break;
            }
        }
        None
    }
}
