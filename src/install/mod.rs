//! Installing, updating, uninstalling and starting apps.
//!
//! An install runs on a worker thread as a [`Job`]; the UI reads its [`JobStatus`] each frame
//! and the worker wakes the window with `signal_async_state_change` as it goes.
//!
//! - [`release`]: download this platform's asset from the latest GitHub Release and unpack it.
//! - [`archive`]: unpack `.zip` and `.tar.gz` safely.

pub mod archive;
pub mod release;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::catalog::AppEntry;
use crate::github::RepoInfo;
use crate::platform::Os;
use crate::store::{Installed, Paths};

/// What an install job is doing, shared between the worker and the UI.
#[derive(Clone, Debug, Default)]
pub struct JobStatus {
    /// One line for the card: "Downloading 12.4 / 40.1 MB".
    pub phase: String,
    /// Progress 0..=1 when known.
    pub fraction: Option<f64>,
    /// Set once when the job ends.
    pub outcome: Option<Result<Installed, String>>,
}

/// A running install.
#[derive(Clone)]
pub struct Job {
    pub status: Arc<Mutex<JobStatus>>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn snapshot(&self) -> JobStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// The worker's handle on its job: report progress, check for cancel.
pub struct Reporter {
    status: Arc<Mutex<JobStatus>>,
    cancel: Arc<AtomicBool>,
    last_wake: Instant,
}

impl Reporter {
    /// A reporter not tied to a running job (tests), with its own cancel flag.
    #[cfg(test)]
    pub(crate) fn detached() -> Reporter {
        Reporter {
            status: Arc::new(Mutex::new(JobStatus::default())),
            cancel: Arc::new(AtomicBool::new(false)),
            last_wake: Instant::now(),
        }
    }

    /// Update the phase line and fraction; wakes the UI at most every 50 ms.
    pub fn report(&mut self, phase: impl Into<String>, fraction: Option<f64>) {
        if let Ok(mut status) = self.status.lock() {
            status.phase = phase.into();
            status.fraction = fraction;
        }
        if self.last_wake.elapsed() >= Duration::from_millis(50) {
            self.last_wake = Instant::now();
            agg_gui::animation::signal_async_state_change();
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn check_cancel(&self) -> Result<(), String> {
        if self.cancelled() {
            Err("Cancelled".to_string())
        } else {
            Ok(())
        }
    }

}

/// Whether the latest release has a download for this machine.
pub fn has_download(info: Option<&RepoInfo>) -> bool {
    let release = info.and_then(|i| i.release.as_ref());
    release.is_some_and(|r| release::pick_asset(r).is_some())
}

/// Start installing (or updating) `entry` from its latest release, on a worker thread.
pub fn start(
    paths: &Paths,
    entry: &'static AppEntry,
    info: Option<RepoInfo>,
) -> Job {
    let job = Job {
        status: Arc::new(Mutex::new(JobStatus {
            phase: "Starting…".to_string(),
            ..JobStatus::default()
        })),
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let mut reporter = Reporter {
        status: Arc::clone(&job.status),
        cancel: Arc::clone(&job.cancel),
        last_wake: Instant::now(),
    };
    let paths = paths.clone();
    let status = Arc::clone(&job.status);
    std::thread::spawn(move || {
        let outcome = release::install(&paths, entry, info.as_ref(), &mut reporter);
        if let Ok(mut s) = status.lock() {
            s.outcome = Some(outcome);
        }
        agg_gui::animation::signal_async_state_change();
    });
    job
}

/// Start an installed program, detached from the launcher. Returns the child when the
/// launcher can watch it (not for macOS bundles started through `open`).
pub fn launch(program: &Path) -> Result<Option<Child>, String> {
    if !program.exists() {
        return Err(format!("{} is missing; reinstall the app", program.display()));
    }
    let is_bundle = program.extension().is_some_and(|e| e == "app");
    if is_bundle {
        Command::new("open")
            .arg("-n")
            .arg(program)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(None);
    }
    let mut cmd = Command::new(program);
    if let Some(dir) = program.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn().map(Some).map_err(|e| e.to_string())
}

/// Find the program inside an unpacked or copied install: a `.app` bundle on macOS, else a
/// file named `bin` (plus `.exe` on Windows), else the only executable there.
pub fn find_program(root: &Path, bin: &str, os: Os) -> Option<PathBuf> {
    let mut files = Vec::new();
    walk(root, &mut files, 0);
    if os == Os::MacOs {
        if let Some(bundle) = files
            .iter()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        {
            return Some(bundle.clone());
        }
    }
    let wanted = format!("{bin}{}", os.exe_suffix());
    if let Some(exact) = files
        .iter()
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(wanted.as_str())))
    {
        return Some(exact.clone());
    }
    let executables: Vec<&PathBuf> = files.iter().filter(|p| is_executable(p, os)).collect();
    match executables.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        out.push(path.clone());
        let is_bundle = path.extension().is_some_and(|e| e == "app");
        if path.is_dir() && !is_bundle {
            walk(&path, out, depth + 1);
        }
    }
}

fn is_executable(path: &Path, os: Os) -> bool {
    if !path.is_file() {
        return false;
    }
    match os {
        Os::Windows => path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")),
        _ => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                path.metadata()
                    .map(|m| m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
            }
            #[cfg(not(unix))]
            {
                false
            }
        }
    }
}

/// Install folders of `id` other than `keep`, removed after a successful update.
pub fn remove_other_versions(paths: &Paths, id: &str, keep: &str) {
    let Ok(entries) = std::fs::read_dir(paths.app_dir(id)) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy() != keep {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// `n` bytes as "12.4 MB".
pub fn megabytes(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1_048_576.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_named_binary_in_a_nested_folder() {
        let root = std::env::temp_dir().join(format!("launcher-find-{}", std::process::id()));
        let nested = root.join("hdtreemap-0.1.1-windows-x86_64");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("README.md"), "x").unwrap();
        std::fs::write(nested.join("hdtreemap.exe"), "x").unwrap();
        let found = find_program(&root, "hdtreemap", Os::Windows).unwrap();
        assert_eq!(found, nested.join("hdtreemap.exe"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn falls_back_to_the_only_exe() {
        let root = std::env::temp_dir().join(format!("launcher-find2-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Other.exe"), "x").unwrap();
        assert_eq!(
            find_program(&root, "hdtreemap", Os::Windows),
            Some(root.join("Other.exe"))
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
