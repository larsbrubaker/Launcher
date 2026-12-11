//! Desktop shell for the Rust Apps Launcher: agg-gui-shell owns the window, the GPU surface
//! and the event loop; this file sizes the window and collects background work each frame.
//!
//! `LAUNCHER_SCREENSHOT=out.png` renders a few frames, saves one and exits (with
//! `LAUNCHER_OFFLINE=1` it skips the GitHub refresh). `LAUNCHER_HOME` moves the data folder.

// Release builds are a windowed program on Windows: no console window opens beside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use agg_gui::App;
use agg_gui_shell::{Frame, ShellConfig, ShellControl, ShellError, ShellHost};
use launcher::store::Paths;
use launcher::{build_app_with, install_theme_and_fonts, LauncherState, APP_TITLE};

fn main() -> Result<(), ShellError> {
    let paths = Paths::default_location();
    // First, so a panic anywhere after this is saved for the next start.
    let reporter = crash_report::install(crash_report::Config::new(
        env!("CARGO_PKG_VERSION"),
        option_env!("CRASH_REPORTER_KEY"),
        paths.root.clone(),
    ));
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
        // Reports a previous run left: send them, or ask once (the answer is remembered).
        let mut overlays = Vec::new();
        match reporter.next_step() {
            crash_report::NextStep::Send => reporter.send_pending(),
            crash_report::NextStep::Ask(count) => overlays.push(crash_report::prompt::sheet(
                &reporter,
                APP_TITLE,
                count,
                Arc::clone(&fonts.ui),
            )),
            crash_report::NextStep::Nothing => {}
        }
        let state = LauncherState::new(paths, fonts, online);
        let app = build_app_with(&state, overlays);
        Ok((
            app,
            Host {
                state,
                dock_icon_set: false,
            },
        ))
    })
}

/// macOS ignores the window icon that `with_icon_rgba` gives winit, so the Dock shows the
/// bare executable's icon. Give the running application the launcher icon instead.
/// Called on the first frame: AppKit resets the icon when the app finishes launching, which
/// happens after the shell's `build` callback.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let size = 512;
    let Ok(png) = agg_gui::screenshot::encode_png_rgba(&launcher::icon::rgba(size), size, size)
    else {
        return;
    };
    let data = NSData::with_bytes(&png);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: called on the main thread with a valid image.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(not(target_os = "macos"))]
fn set_dock_icon() {}

struct Host {
    state: LauncherState,
    dock_icon_set: bool,
}

impl ShellHost for Host {
    fn on_frame(&mut self, _app: &mut App, _frame: &Frame) {
        if !self.dock_icon_set {
            self.dock_icon_set = true;
            set_dock_icon();
        }
        self.state.pump();
    }

    /// Close once a self-update has started the installer or the new launcher, so this
    /// program's files are not in use while they are replaced.
    fn on_idle(&mut self, _app: &mut App, control: &mut ShellControl<'_>) {
        if self.state.self_update().should_exit() {
            control.request_exit();
        }
    }

    fn on_exit(&mut self, _app: &mut App) {
        self.state.cancel_all();
    }
}
