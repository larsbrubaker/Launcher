//! Desktop shell for the Rust Apps Launcher: agg-gui-shell owns the window, the GPU surface
//! and the event loop; this file sizes the window and collects background work each frame.
//!
//! `LAUNCHER_SCREENSHOT=out.png` renders a few frames, saves one and exits (with
//! `LAUNCHER_OFFLINE=1` it skips the GitHub refresh). `LAUNCHER_HOME` moves the data folder.

// Release builds are a windowed program on Windows: no console window opens beside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use agg_gui::App;
use agg_gui_shell::{Frame, ShellConfig, ShellError, ShellHost};
use launcher::store::Paths;
use launcher::{build_app, install_theme_and_fonts, LauncherState, APP_TITLE};

fn main() -> Result<(), ShellError> {
    let screenshot = std::env::var_os("LAUNCHER_SCREENSHOT").map(PathBuf::from);
    let online = std::env::var_os("LAUNCHER_OFFLINE").is_none();
    let mut config = ShellConfig::new(APP_TITLE)
        .with_logical_size(1440.0, 980.0)
        .with_min_logical_size(560.0, 420.0)
        .with_device_label("rust-apps-launcher")
        .with_icon_rgba(
            launcher::icon::rgba(launcher::icon::WINDOW_SIZE),
            launcher::icon::WINDOW_SIZE,
            launcher::icon::WINDOW_SIZE,
        );
    if let Some(path) = &screenshot {
        let frames = std::env::var("LAUNCHER_SCREENSHOT_FRAMES")
            .ok()
            .and_then(|f| f.parse().ok())
            .unwrap_or(10);
        config = config.with_screenshot(path, frames);
    }
    agg_gui_shell::run(config, move |init| {
        let fonts = install_theme_and_fonts(init.device_scale()).map_err(ShellError::app)?;
        let state = LauncherState::new(Paths::default_location(), fonts, online);
        let app = build_app(&state);
        Ok((app, Host { state }))
    })
}

struct Host {
    state: LauncherState,
}

impl ShellHost for Host {
    fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
        self.state.pump();
    }

    fn on_exit(&mut self, _app: &mut App) {
        self.state.cancel_all();
    }
}
