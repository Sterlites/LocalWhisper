#![cfg_attr(windows, windows_subsystem = "windows")]

mod embedded;
#[cfg(windows)]
mod tinyasr_ffi;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    {
        win::run();
    }

    #[cfg(not(windows))]
    {
        let res = embedded::verify_embedded_bundle().expect("manifest verification failed");
        assert!(res.all_valid, "embedded bundle invalid: {}", res.summary());
        eprintln!(
            "LocalWhisper v{} is a Windows x64 GUI application. {}",
            embedded::APP_VERSION,
            res.summary()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_models_match_manifest_sha256_and_tinyasr_api_v10() {
        let res = embedded::verify_embedded_bundle().expect("manifest parse");
        assert!(res.all_valid, "embedded verification failed: {}", res.summary());
        assert_eq!(5, res.checked_count);
    }
}
