use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=LOCALWHISPER_VERSION");
    println!("cargo:rerun-if-changed=../../models/manifest.json");
    println!("cargo:rerun-if-changed=../../config.json");
    println!("cargo:rerun-if-changed=../../glossary.txt");
    println!("cargo:rerun-if-changed=../../prompts/offline_templates.md");

    let version = env::var("LOCALWHISPER_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let clean_ver = version.trim().trim_start_matches('v').to_string();
    println!("cargo:rustc-env=LOCALWHISPER_VERSION={clean_ver}");

    #[cfg(target_os = "windows")]
    embed_windows_resources(&clean_ver);
}

#[cfg(target_os = "windows")]
fn embed_windows_resources(version: &str) {
    use std::fs;
    use std::path::PathBuf;

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = out_dir.join("localwhisper.ico");
    let ico_bytes = generate_emerald_ico_32x32();
    fs::write(&ico_path, ico_bytes).expect("failed to write generated .ico");

    let mut res = winres::WindowsResource::new();
    res.set_icon(ico_path.to_str().unwrap());
    res.set("ProductName", "LocalWhisper");
    res.set("FileDescription", "LocalWhisper — 100% Offline Voice Dictation");
    res.set("CompanyName", "Sterlites.com");
    res.set("LegalCopyright", "Apache License 2.0");
    res.set("ProductVersion", version);
    res.set("FileVersion", version);

    // Parse X.Y.Z into u64 PE version number (major<<48 | minor<<32 | patch<<16)
    let parts: Vec<u64> = version
        .split('.')
        .filter_map(|p| p.split('-').next()?.parse::<u64>().ok())
        .collect();
    if parts.len() >= 3 {
        let packed = (parts[0] << 48) | (parts[1] << 32) | (parts[2] << 16);
        res.set_version_info(winres::VersionInfo::FILEVERSION, packed);
        res.set_version_info(winres::VersionInfo::PRODUCTVERSION, packed);
    }

    res.compile().expect("failed to compile Windows PE resources");
}

#[cfg(target_os = "windows")]
fn generate_emerald_ico_32x32() -> Vec<u8> {
    // Minimal uncompressed 32x32 32-bpp BGRA ICO: dark obsidian rounded badge with emerald mic dot.
    const W: usize = 32;
    const H: usize = 32;
    let mut pixels = vec![0u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let dx = x as f32 - 15.5;
            let dy = (H - 1 - y) as f32 - 15.5; // BMP bottom-up
            let r = (dx * dx + dy * dy).sqrt();
            let idx = (y * W + x) * 4;
            if r <= 14.5 {
                let (b, g, red, a) = if r >= 12.2 {
                    (129, 185, 16, 255) // Emerald #10B981 ring
                } else if r <= 6.2 {
                    (153, 211, 52, 255) // Bright emerald #34D399 core dot
                } else {
                    (28, 22, 20, 255)   // Obsidian #14161C fill
                };
                pixels[idx] = b;
                pixels[idx + 1] = g;
                pixels[idx + 2] = red;
                pixels[idx + 3] = a;
            }
        }
    }
    let and_mask = vec![0u8; (W / 8) * H];
    let dib_size = 40 + pixels.len() + and_mask.len();
    let mut out = Vec::with_capacity(22 + dib_size);
    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    // ICONDIRENTRY
    out.push(W as u8);
    out.push(H as u8);
    out.push(0);
    out.push(0);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&(dib_size as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(W as i32).to_le_bytes());
    out.extend_from_slice(&((H * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(&pixels);
    out.extend_from_slice(&and_mask);
    out
}
