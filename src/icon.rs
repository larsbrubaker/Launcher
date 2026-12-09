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
