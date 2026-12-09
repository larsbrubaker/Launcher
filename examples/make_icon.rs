//! Writes the launcher's icon assets from `launcher::icon` into `assets/icon/`: PNGs at
//! 16–512 px and `launcher.ico` (Windows: PNG-compressed entries), for release packages and
//! the README. A release workflow stamps the `.ico` onto the exe (rcedit), as HDTreeMap's
//! does. The outputs are committed; rerun this after changing the icon.
//!
//! `cargo run --release --example make_icon [-- OUT_DIR]`

use std::path::{Path, PathBuf};

use agg_gui::screenshot::encode_png_rgba;
use launcher::icon::{rgba, ICO_SIZES};

fn png(size: u32) -> Vec<u8> {
    encode_png_rgba(&rgba(size), size, size).expect("encode icon PNG")
}

/// A Windows `.ico` holding a PNG of each size in `sizes` (all at most 256).
fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, png(s))).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        // 256 is written as 0.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in &images {
        out.extend_from_slice(data);
    }
    out
}

fn write(dir: &Path, name: &str, data: &[u8]) {
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
    println!("wrote {} ({} bytes)", path.display(), data.len());
}

fn main() {
    let dir = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&dir).expect("create the output folder");
    for size in [16, 32, 48, 64, 128, 256, 512] {
        write(&dir, &format!("launcher-{size}.png"), &png(size));
    }
    write(&dir, "launcher.ico", &ico(&ICO_SIZES));
}
