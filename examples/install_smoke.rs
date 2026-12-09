//! Headless end-to-end check: refresh from GitHub, then install one app (by release or
//! source, whichever the launcher would pick) into `LAUNCHER_HOME`, printing progress.
//!
//! `cargo run --example install_smoke -- hdtreemap`
use std::time::{Duration, Instant};

use launcher::state::CardStatus;
use launcher::store::Paths;

fn main() {
    let id = std::env::args().nth(1).unwrap_or_else(|| "hdtreemap".into());
    let fonts = launcher::install_theme_and_fonts(1.0).expect("fonts");
    let state = launcher::LauncherState::new(Paths::default_location(), fonts, true);
    state.refresh();
    while state.is_refreshing() {
        std::thread::sleep(Duration::from_millis(100));
        state.pump();
    }
    if let Some(n) = state.notice() {
        println!("notice: {n}");
    }
    let entry = launcher::catalog::find(&id).expect("unknown id");
    println!("repo info: {:?}", state.repo_info(entry).map(|i| (i.pushed_at, i.release.map(|r| r.tag))));
    let method = match state.status(entry) {
        CardStatus::NotInstalled { method } => method,
        CardStatus::Installed { update: Some(m) } => m,
        other => panic!("nothing to install: {other:?}"),
    };
    println!("installing {id} by {method:?}");
    state.install(&id, method);
    let start = Instant::now();
    let mut last = String::new();
    while let Some(job) = state.job(&id) {
        let s = job.snapshot();
        if s.phase != last {
            println!("[{:>5.1}s] {} {:?}", start.elapsed().as_secs_f64(), s.phase, s.fraction.map(|f| (f * 100.0).round()));
            last = s.phase;
        }
        std::thread::sleep(Duration::from_millis(200));
        state.pump();
    }
    println!("error: {:?}", state.error(&id));
    println!("installed: {:?}", state.installed(&id));
}
