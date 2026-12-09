//! Lays the launcher out headless at 1440 x 980 and prints every widget's bounds, for
//! checking layout without a window.
use agg_gui::{Size, Widget};
use launcher::store::Paths;

fn walk(w: &dyn Widget, depth: usize, max: usize) {
    if depth > max { return; }
    let b = w.bounds();
    println!("{:indent$}{} [{:.0},{:.0} {:.0}x{:.0}]", "", w.type_name(), b.x, b.y, b.width, b.height, indent = depth * 2);
    for c in w.children() { walk(c.as_ref(), depth + 1, max); }
}

fn main() {
    let fonts = launcher::install_theme_and_fonts(1.0).expect("fonts");
    let home = std::env::temp_dir().join("launcher-dump-layout");
    let state = launcher::LauncherState::new(Paths { root: home }, fonts, false);
    let mut app = launcher::build_app(&state);
    app.layout(Size::new(1440.0, 980.0));
    app.layout(Size::new(1440.0, 980.0));
    let depth = std::env::args().nth(1).and_then(|d| d.parse().ok()).unwrap_or(4);
    walk(app.root(), 0, depth);
}
