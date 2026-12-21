//! # Rust Apps Launcher
//!
//! One window listing the public rust-apps applications, with Install / Update / Open for
//! each and links to their web demos and GitHub pages.
//!
//! - [`catalog`] — the built-in list of apps and libraries.
//! - [`github`] — latest releases and last pushes from the GitHub API (cached).
//! - [`install`] — release downloads, from-source builds, launching.
//! - [`store`] — the data folder and the saved settings.
//! - [`self_update`] — the launcher updating itself from its own latest release.
//! - [`state`] — `LauncherState`, the UI's model and actions.
//! - [`ui`] — the widget tree (agg-gui).

pub use launcher_kit::widget_common;

pub mod catalog;
pub mod fonts;
pub mod github;
pub mod icon;
pub mod install;
pub mod platform;
pub mod self_update;
pub mod state;
pub mod store;
pub mod ui;

pub use fonts::{install_theme_and_fonts, Fonts};
pub use state::LauncherState;

pub const APP_TITLE: &str = "Rust Apps Launcher";

/// Build the whole app over `state`.
pub fn build_app(state: &LauncherState) -> agg_gui::App {
    build_app_with(state, Vec::new())
}

/// The app with `overlays` (such as the crash-report prompt) stacked above the launcher.
pub fn build_app_with(
    state: &LauncherState,
    overlays: Vec<Box<dyn agg_gui::Widget>>,
) -> agg_gui::App {
    let mut stack = agg_gui::Stack::new().add(ui::build_root(state));
    for overlay in overlays {
        stack = stack.add(overlay);
    }
    agg_gui::App::new(Box::new(stack))
}
