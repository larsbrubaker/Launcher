//! The launcher's icon: the Font Awesome rocket in white on a black rounded square, the
//! same ink as the primary buttons. Drawn by agg-gui's software renderer, so the window
//! icon (set at start-up) and the exe's `.ico` (written by `examples/make_icon.rs`) are
//! the same picture.

use std::sync::Arc;

use agg_gui::fonts::FONT_AWESOME_4_7;
use agg_gui::text::Font;
use agg_gui::{Color, Framebuffer, GfxCtx};

use crate::fonts::fa;

/// Side of the window icon, in pixels.
pub const WINDOW_SIZE: u32 = 64;
/// The sizes written into `launcher.ico`.
pub const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// The icon as `size` x `size` RGBA8, rows top to bottom, straight (not premultiplied)
/// alpha.
pub fn rgba(size: u32) -> Vec<u8> {
    let font = Arc::new(Font::from_slice(FONT_AWESOME_4_7).expect("bundled Font Awesome"));
    let mut fb = Framebuffer::new(size, size);
    {
        let mut ctx = GfxCtx::new(&mut fb);
        let s = size as f64;
        let inset = (s * 0.02).max(0.0);
        let side = s - 2.0 * inset;
        ctx.set_fill_color(crate::ui::kit::ink());
        ctx.begin_path();
        ctx.rounded_rect(inset, inset, side, side, side * 0.225);
        ctx.fill();

        ctx.set_fill_color(Color::white());
        ctx.set_font(Arc::clone(&font));
        ctx.set_font_size(s * 0.58);
        let glyph = fa::ROCKET.to_string();
        if let Some(m) = ctx.measure_text(&glyph) {
            // The rocket points up-right; shift it to look centred.
            let x = (s - m.width) / 2.0 + s * 0.025;
            let y = (s - (m.ascent - m.descent)) / 2.0 + s * 0.035;
            ctx.fill_text(&glyph, x, y);
        }
    }
    unpremultiply(fb.pixels_flipped())
}

/// The sizes written into each app's exported `.ico` (`examples/app_icons.rs`).
pub const APP_ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// Glyph height over tile side for an exported app icon at `size` px: the cards' 0.46
/// from 48 px up, larger below so the glyph still reads at 16 px.
pub fn app_glyph_scale(size: u32) -> f64 {
    match size {
        0..=16 => 0.64,
        17..=24 => 0.58,
        25..=32 => 0.52,
        33..=47 => 0.49,
        _ => launcher_kit::card::TILE_GLYPH,
    }
}

/// `entry`'s catalog tile as the cards draw it (without the drop shadow), filling a
/// `size` x `size` RGBA8 image with straight alpha, rows top to bottom; transparent
/// outside the rounded square.
pub fn app_tile_rgba(entry: &crate::catalog::AppEntry, size: u32) -> Vec<u8> {
    let font = Arc::new(agg_gui::fonts::standard_ui_font());
    let mut fb = Framebuffer::new(size, size);
    {
        let mut ctx = GfxCtx::new(&mut fb);
        let s = size as f64;
        launcher_kit::card::paint_tile(&mut ctx, &font, &entry.identity(), 0.0, 0.0, s, app_glyph_scale(size));
    }
    unpremultiply(fb.pixels_flipped())
}

/// The renderer blends into premultiplied RGBA; icons want straight alpha.
fn unpremultiply(mut px: Vec<u8>) -> Vec<u8> {
    for p in px.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_tile_is_transparent_outside_with_its_glyph_at_16() {
        let entry = &crate::catalog::CATALOG[0];
        let size = 16;
        let px = app_tile_rgba(entry, size);
        assert_eq!(px.len(), (size * size * 4) as usize);
        assert!(px[3] < 64, "the corner is outside the tile: alpha {}", px[3]);
        let light = px.as_chunks::<4>().0.iter().filter(|p| p[0].min(p[1]).min(p[2]) > 200 && p[3] > 200).count();
        assert!(light >= 6, "glyph too faint at 16 px: {light} white pixels");
    }

    #[test]
    fn icon_is_opaque_inside_with_a_white_glyph() {
        let size = 64;
        let px = rgba(size);
        assert_eq!(px.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| &px[((y * size + x) * 4) as usize..][..4];
        // A corner is outside the rounded square.
        assert_eq!(at(0, 0)[3], 0);
        // Near the edge, mid-height, is the black square.
        assert_eq!(at(4, size / 2)[3], 255);
        // Some pixel is the white rocket.
        assert!(px
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 240 && p[3] == 255));
    }
}
