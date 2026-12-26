use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets_dir = manifest_dir.join("assets");
    let _ = fs::create_dir_all(&assets_dir);

    // 1. Write 64x64 raw RGBA icon for runtime ViewportBuilder::with_icon
    let rgba64 = render_bee_icon_rgba(64);
    fs::write(out_dir.join("icon_64.rgba"), &rgba64).expect("write icon_64.rgba");

    // 2. Write multi-resolution Windows .ico (32, 48, 64, 128)
    let ico_path = assets_dir.join("beecleaner.ico");
    let ico_bytes = build_ico(&[32, 48, 64, 128]);
    fs::write(&ico_path, ico_bytes).expect("write beecleaner.ico");

    // 3. Compile Windows PE .rc (Icon + VersionInfo synced with Cargo.toml version)
    #[cfg(windows)]
    embed_windows_resources(&out_dir, &ico_path);
}

fn render_bee_icon_rgba(size: u32) -> Vec<u8> {
    let mut buf = vec![0_u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let half = s * 0.45;
    let corner = s * 0.22;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Signed distance to rounded squircle box
            let qx = (px - cx).abs() - (half - corner);
            let qy = (py - cy).abs() - (half - corner);
            let dist_box = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - corner;

            let idx = ((y * size + x) * 4) as usize;
            if dist_box > 0.8 {
                continue;
            }
            let edge_alpha = (0.8 - dist_box).clamp(0.0, 1.0);

            // Base smoked obsidian glass gradient
            let grad = (py / s).clamp(0.0, 1.0);
            let mut r = (24.0 * (1.0 - grad) + 12.0 * grad) as f32;
            let mut g = (24.0 * (1.0 - grad) + 12.0 * grad) as f32;
            let mut b = (28.0 * (1.0 - grad) + 15.0 * grad) as f32;

            // Golden outer glass border rim
            if dist_box > -1.8 {
                let rim_t = (1.0 - (dist_box + 0.9).abs() / 1.1).clamp(0.0, 1.0);
                r = r * (1.0 - rim_t) + 251.0 * rim_t;
                g = g * (1.0 - rim_t) + 191.0 * rim_t;
                b = b * (1.0 - rim_t) + 36.0 * rim_t;
            }

            // Honeycomb hexagon ring
            let dx = px - cx;
            let dy = py - cy;
            let hex_d = (dx.abs() * 0.866_025_4 + dy.abs() * 0.5).max(dy.abs());
            let hex_r = s * 0.31;
            let ring_w = (s * 0.028).max(1.1);
            let hex_ring = (1.0 - ((hex_d - hex_r).abs() / ring_w)).clamp(0.0, 1.0);
            if hex_ring > 0.0 {
                r = r * (1.0 - hex_ring) + 245.0 * hex_ring;
                g = g * (1.0 - hex_ring) + 158.0 * hex_ring;
                b = b * (1.0 - hex_ring) + 11.0 * hex_ring;
            }

            // Translucent white-glass wings (upper left & upper right)
            let wing_r = s * 0.115;
            let wl = (px - (cx - s * 0.115)).hypot(py - (cy - s * 0.08));
            let wr = (px - (cx + s * 0.115)).hypot(py - (cy - s * 0.08));
            let wing_cov = ((wing_r - wl.min(wr)) / 1.2).clamp(0.0, 1.0) * 0.72;
            if wing_cov > 0.0 {
                r = r * (1.0 - wing_cov) + 250.0 * wing_cov;
                g = g * (1.0 - wing_cov) + 250.0 * wing_cov;
                b = b * (1.0 - wing_cov) + 255.0 * wing_cov;
            }

            // Geometric golden bee body oval + obsidian stripes
            let body_d = ((dx / (s * 0.135)).powi(2) + ((dy - s * 0.02) / (s * 0.175)).powi(2)).sqrt();
            if body_d < 1.05 {
                let cov = ((1.05 - body_d) * 6.0).clamp(0.0, 1.0);
                // Two crisp dark stripes across golden abdomen
                let stripe1 = ((dy - (cy - s * 0.015)).abs() < s * 0.026) as i32;
                let stripe2 = ((dy - (cy + s * 0.075)).abs() < s * 0.026) as i32;
                let (br, bg, bb) = if stripe1 == 1 || stripe2 == 1 {
                    (16.0, 16.0, 20.0)
                } else {
                    (251.0, 191.0, 36.0)
                };
                r = r * (1.0 - cov) + br * cov;
                g = g * (1.0 - cov) + bg * cov;
                b = b * (1.0 - cov) + bb * cov;
            }

            buf[idx] = r.clamp(0.0, 255.0) as u8;
            buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
            buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
            buf[idx + 3] = (edge_alpha * 255.0) as u8;
        }
    }
    buf
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let mut images: Vec<(u32, Vec<u8>)> = Vec::new();
    for &sz in sizes {
        let rgba = render_bee_icon_rgba(sz);
        images.push((sz, rgba_to_ico_dib(sz, &rgba)));
    }

    let count = images.len() as u16;
    let mut out = Vec::new();
    // ICONDIR header
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // 1 = ICO
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6 + (images.len() * 16) as u32;
    for (sz, dib) in &images {
        let dim_byte = if *sz >= 256 { 0_u8 } else { *sz as u8 };
        out.push(dim_byte);
        out.push(dim_byte);
        out.push(0); // palette
        out.push(0); // reserved
        out.extend_from_slice(&1_u16.to_le_bytes()); // color planes
        out.extend_from_slice(&32_u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += dib.len() as u32;
    }

    for (_, dib) in images {
        out.extend_from_slice(&dib);
    }
    out
}

fn rgba_to_ico_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
    let and_row_bytes = ((size + 31) / 32) * 4;
    let xor_size = size * size * 4;
    let and_size = and_row_bytes * size;
    let mut dib = Vec::with_capacity((40 + xor_size + and_size) as usize);

    // BITMAPINFOHEADER (height = size * 2 for XOR + AND masks)
    dib.extend_from_slice(&40_u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1_u16.to_le_bytes());
    dib.extend_from_slice(&32_u16.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&(xor_size + and_size).to_le_bytes());
    dib.extend_from_slice(&0_i32.to_le_bytes());
    dib.extend_from_slice(&0_i32.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());
    dib.extend_from_slice(&0_u32.to_le_bytes());

    // Bottom-up BGRA pixels
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            dib.push(rgba[i + 2]); // B
            dib.push(rgba[i + 1]); // G
            dib.push(rgba[i]);     // R
            dib.push(rgba[i + 3]); // A
        }
    }

    // AND mask (all 0s since 32-bit alpha channel handles transparency)
    dib.resize(dib.len() + (and_size as usize), 0);
    dib
}

#[cfg(windows)]
fn embed_windows_resources(out_dir: &Path, ico_path: &Path) {
    let major: u16 = env::var("CARGO_PKG_VERSION_MAJOR")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let minor: u16 = env::var("CARGO_PKG_VERSION_MINOR")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let patch: u16 = env::var("CARGO_PKG_VERSION_PATCH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let ver_str = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string());

    let escaped_ico = ico_path.display().to_string().replace('\\', "\\\\");
    let rc_content = format!(
        r#"1 ICON "{escaped_ico}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "BeeCleaner"
            VALUE "FileDescription", "BeeCleaner - High-Speed Folder & Disk Cleaner"
            VALUE "FileVersion", "{ver_str}"
            VALUE "InternalName", "BeeCleaner"
            VALUE "OriginalFilename", "BeeCleaner.exe"
            VALUE "ProductName", "BeeCleaner"
            VALUE "ProductVersion", "{ver_str}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );

    let rc_path = out_dir.join("beecleaner.rc");
    let res_path = out_dir.join("beecleaner.res");
    fs::write(&rc_path, rc_content).expect("write beecleaner.rc");

    if let Some(rc_exe) = find_windows_rc_exe() {
        let status = Command::new(rc_exe)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg(&rc_path)
            .status();

        if let Ok(st) = status {
            if st.success() && res_path.exists() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}

#[cfg(windows)]
fn find_windows_rc_exe() -> Option<PathBuf> {
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_bin) {
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        candidates.sort();
        if let Some(latest) = candidates.pop() {
            return Some(latest);
        }
    }
    None
}
