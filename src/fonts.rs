pub use launcher_kit::fonts::*;

#[test]
fn catalog_icons_are_bundled() {
    let fonts = install_theme_and_fonts(1.0).unwrap();
    for entry in crate::catalog::CATALOG {
        assert!(fonts.ui.has_glyph(entry.icon), "{} icon missing", entry.id);
    }
}
