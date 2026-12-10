//! Exports each desktop app's icon from its catalog tile, for that app's release (setup
//! exe, Windows exe, macOS .app). For every `Delivery::Native` entry it writes
//! `<id>/<id>-1024.png` and `<id>/<id>.ico` (16–256 px, each size rendered on its own,
//! all PNG-compressed). The app repos copy them into `assets/icon/`. Rerun after a
//! catalog change.
//!
//! `cargo run --release --example app_icons [-- OUT_DIR]` (default `target/app-icons`)

use std::path::{Path, PathBuf};

use agg_gui::screenshot::encode_png_rgba;
use launcher::catalog::{Delivery, CATALOG};
use launcher::icon::{app_tile_rgba, APP_ICO_SIZES};

/// A Windows `.ico` holding the given PNGs (side, bytes), each at most 256.
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in images {
        let side = if *size >= 256 { 0 } else { *size as u8 }; // 256 is written as 0
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    out
}

fn write(path: &Path, data: &[u8]) {
    std::fs::write(path, data).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
    println!("wrote {} ({} bytes)", path.display(), data.len());
}

fn main() {
    let out = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/app-icons"),
        PathBuf::from,
    );
    for entry in CATALOG
        .iter()
        .filter(|e| matches!(e.delivery, Delivery::Native(_)))
    {
        let dir = out.join(entry.id);
        std::fs::create_dir_all(&dir).expect("create the output folder");
        let png = |size: u32| {
            encode_png_rgba(&app_tile_rgba(entry, size), size, size).expect("encode PNG")
        };
        write(&dir.join(format!("{}-1024.png", entry.id)), &png(1024));
        let images: Vec<(u32, Vec<u8>)> = APP_ICO_SIZES.iter().map(|&s| (s, png(s))).collect();
        write(&dir.join(format!("{}.ico", entry.id)), &ico(&images));
        // Small sizes on their own too, for checking the glyph by eye.
        for (size, data) in images.iter().filter(|(s, _)| *s <= 32) {
            write(&dir.join(format!("{}-{size}.png", entry.id)), data);
        }
    }
}
