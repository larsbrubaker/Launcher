//! Theme and fonts, installed once at start-up. Text is agg-gui's bundled Noto Sans with
//! Font Awesome 4.7 in its fallback chain, so an icon is its code point drawn as text.

use std::sync::Arc;

use agg_gui::fonts::{standard_ui_font, FONT_AWESOME_4_7};
use agg_gui::text::Font;
use agg_gui::theme::{set_visuals, Visuals};
use agg_gui::{font_settings, set_device_scale};

/// Font Awesome 4.7 code points the chrome uses.
pub mod fa {
    pub const REFRESH: char = '\u{f021}';
    pub const TH_LARGE: char = '\u{f009}';
    pub const LIST: char = '\u{f03a}';
    pub const ELLIPSIS: char = '\u{f141}';
    pub const EXTERNAL: char = '\u{f08e}';
    pub const GLOBE: char = '\u{f0ac}';
    pub const SEARCH: char = '\u{f002}';
    pub const EYE_SLASH: char = '\u{f070}';
    pub const EYE: char = '\u{f06e}';
    pub const TIMES: char = '\u{f00d}';
    pub const CARET_DOWN: char = '\u{f0d7}';
    pub const ARROW_RIGHT: char = '\u{f061}';
    pub const ROCKET: char = '\u{f135}';
}

#[derive(Clone)]
pub struct Fonts {
    /// Noto Sans with Font Awesome behind it.
    pub ui: Arc<Font>,
}

pub fn install_theme_and_fonts(device_scale: f64) -> Result<Fonts, &'static str> {
    set_device_scale(device_scale);
    set_visuals(Visuals::light());
    let ui = Arc::new(standard_ui_font());
    // Checked once so a broken bundle fails loudly at start-up.
    Font::from_slice(FONT_AWESOME_4_7)?;
    font_settings::set_system_font(Some(Arc::clone(&ui)));
    Ok(Fonts { ui })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_font_covers_every_icon() {
        let fonts = install_theme_and_fonts(1.0).unwrap();
        for c in [
            fa::REFRESH,
            fa::TH_LARGE,
            fa::LIST,
            fa::ELLIPSIS,
            fa::EXTERNAL,
            fa::GLOBE,
            fa::SEARCH,
            fa::EYE_SLASH,
            fa::ROCKET,
            fa::EYE,
            fa::TIMES,
            fa::CARET_DOWN,
            fa::ARROW_RIGHT,
        ] {
            assert!(fonts.ui.has_glyph(c), "missing U+{:04X}", c as u32);
        }
        for entry in crate::catalog::CATALOG {
            assert!(fonts.ui.has_glyph(entry.icon), "{} icon missing", entry.id);
        }
    }
}
