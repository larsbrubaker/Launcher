//! The launcher updating itself from its own GitHub release (`larsbrubaker/Launcher`).
//!
//! The release is fetched with the other repositories on a refresh and kept in the same
//! cache; when it is newer than this build (and this is a release build, so not a `cargo
//! run` checkout) the window shows a banner offering it. Updating runs on a worker thread:
//!
//! - Windows: download the NativeInstaller setup (`…-windows-x86_64-setup.exe`), start it
//!   (it shows its own UI and UAC prompt and replaces the files in Program Files) and exit so
//!   the launcher's exe is not locked.
//! - macOS / Linux: download this platform's archive, unpack it beside the running program
//!   (the `.app` bundle on macOS), swap it in with [`swap_in`], start it and exit. When that
//!   folder is not writable, open the release page in the browser instead.
//!
//! Every failure path removes what it staged, so nothing half-updated is left.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::github::{self, Asset, Cache, Release, RepoInfo};
use crate::install::{self, archive, megabytes};
use crate::platform::{asset_score, Arch, ArchiveKind, Os};
use crate::store::remove_dir_if_present;

/// The launcher's own repository.
pub const REPO: &str = "larsbrubaker/Launcher";
/// Where a user can download the launcher by hand.
pub const RELEASES_URL: &str = "https://github.com/larsbrubaker/Launcher/releases/latest";
/// This build's version.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The launcher's binary name inside its archives.
const BIN: &str = "rust-apps-launcher";

/// Whether this build may update itself: a debug build is a developer's checkout, which an
/// installed release must not overwrite.
pub fn allowed() -> bool {
    !cfg!(debug_assertions)
}

/// `1.2.10` as `[1, 2, 10]`, ignoring a leading `v` and any `-pre` / `+build` suffix.
fn parse_version(version: &str) -> Option<Vec<u64>> {
    let core = version.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next().unwrap_or(core);
    core.split('.').map(|part| part.parse().ok()).collect()
}

/// Whether `candidate` is a later version than `current`, comparing numbers part by part
/// (so 0.1.10 is later than 0.1.9). Unparseable versions are never later.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (parse_version(candidate), parse_version(current)) else {
        return false;
    };
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

/// The asset that updates the launcher on `os`/`arch`: the setup exe on Windows (it
/// installs into Program Files, where the launcher cannot write), an archive elsewhere.
pub fn pick_asset(release: &Release, os: Os, arch: Arch) -> Option<&Asset> {
    release
        .assets
        .iter()
        .filter(|a| {
            let setup = ArchiveKind::of(&a.name) == Some(ArchiveKind::Setup);
            setup == (os == Os::Windows)
        })
        .filter_map(|a| asset_score(&a.name, os, arch).map(|s| (s, a)))
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

/// Fetch the launcher's latest release into `cache`, beside the catalog repositories. Run
/// on the refresh worker; `listed` is the owner's repository list it already has.
pub fn fetch_into(
    agent: &ureq::Agent,
    listed: &HashMap<String, RepoInfo>,
    cache: &mut Cache,
) -> Result<(), String> {
    let mut info = listed
        .get(&REPO.to_lowercase())
        .cloned()
        .unwrap_or_default();
    info.release = github::fetch_release(agent, REPO)?;
    cache.repos.insert(REPO.to_string(), info);
    Ok(())
}

/// What gets replaced on macOS / Linux: the `.app` bundle holding `exe` on macOS, else
/// `exe` itself.
pub fn install_target(exe: &Path, os: Os) -> PathBuf {
    if os == Os::MacOs {
        if let Some(bundle) = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        {
            return bundle.to_path_buf();
        }
    }
    exe.to_path_buf()
}

/// `path` with `suffix` added to its file name (`a.app` → `a.app.old`).
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Remove a file or folder if it exists.
fn remove_path(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Replace `target` (a file or folder) with `new` on the same volume: move the old one aside,
/// move the new one in, then delete the old one. If moving the new one in fails, the old one
/// is moved back, so `target` is never left missing.
pub fn swap_in(target: &Path, new: &Path) -> Result<(), String> {
    let old = with_suffix(target, ".old");
    remove_path(&old).map_err(|e| format!("could not remove {}: {e}", old.display()))?;
    std::fs::rename(target, &old)
        .map_err(|e| format!("could not move {} aside: {e}", target.display()))?;
    if let Err(e) = std::fs::rename(new, target) {
        return Err(match std::fs::rename(&old, target) {
            Ok(()) => format!("could not move the new version in: {e}"),
            Err(restore) => format!(
                "could not move the new version in ({e}), nor restore {} ({restore})",
                old.display()
            ),
        });
    }
    // The new version is in place; an old copy left behind (still in use) is harmless.
    let _ = remove_path(&old);
    Ok(())
}

// ---------------------------------------------------------------------- the worker

/// How a successful update ends.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Finish {
    /// The installer or the new launcher is running: close this one.
    Exit,
    /// Nothing was changed; tell the user what to do instead.
    Message(String),
}

/// The worker's progress, read by the banner each frame.
#[derive(Clone, Debug, Default)]
struct Progress {
    phase: String,
    fraction: Option<f64>,
    outcome: Option<Result<Finish, String>>,
}

/// The worker's side of [`Progress`]: updates it and wakes the UI at most every 50 ms.
struct Sink {
    progress: Arc<Mutex<Progress>>,
    last_wake: Instant,
}

impl Sink {
    fn report(&mut self, phase: impl Into<String>, fraction: Option<f64>) {
        if let Ok(mut p) = self.progress.lock() {
            p.phase = phase.into();
            p.fraction = fraction;
        }
        if self.last_wake.elapsed() >= Duration::from_millis(50) {
            self.last_wake = Instant::now();
            agg_gui::animation::signal_async_state_change();
        }
    }
}

/// Update to `release`: pick this platform's asset and hand it to the platform's path.
fn run(release: &Release, downloads: &Path, sink: &mut Sink) -> Result<Finish, String> {
    let os = Os::current();
    let Some(asset) = pick_asset(release, os, Arch::current()) else {
        return Ok(open_release_page(format!(
            "Launcher {} has no {} download to update from",
            release.version(),
            os.label()
        )));
    };
    if os == Os::Windows {
        run_setup(asset, downloads, sink)
    } else {
        replace_in_place(release, asset, downloads, sink)
    }
}

/// Download `asset` into `downloads` as `<name>.part`, reporting progress. The partial file
/// is removed on failure.
fn download(asset: &Asset, downloads: &Path, sink: &mut Sink) -> Result<PathBuf, String> {
    let partial = downloads.join(format!("{}.part", asset.name));
    sink.report(format!("Downloading {}", asset.name), Some(0.0));
    github::download(
        &github::agent(),
        &asset.url,
        &partial,
        |done, total| {
            let total = total.or((asset.size > 0).then_some(asset.size));
            let text = match total {
                Some(t) => format!("Downloading {} / {}", megabytes(done), megabytes(t)),
                None => format!("Downloading {}", megabytes(done)),
            };
            sink.report(text, total.map(|t| done as f64 / t.max(1) as f64));
        },
        || false,
    )
    .inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })?;
    Ok(partial)
}

/// Windows: download the setup and start it, then the launcher exits.
fn run_setup(asset: &Asset, downloads: &Path, sink: &mut Sink) -> Result<Finish, String> {
    let partial = download(asset, downloads, sink)?;
    let setup = downloads.join(&asset.name);
    let moved = remove_path(&setup).and_then(|()| std::fs::rename(&partial, &setup));
    if let Err(e) = moved {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("could not save the setup: {e}"));
    }
    sink.report("Starting the installer…", None);
    // The setup's manifest asks for administrator rights, which `CreateProcess` (and so
    // `install::launch`) cannot grant; the shell's "open" shows the UAC prompt and starts it
    // as its own GUI process, with no console.
    opener::open(&setup).map_err(|e| format!("could not start the installer: {e}"))?;
    Ok(Finish::Exit)
}

/// macOS / Linux: unpack the archive beside the running program, swap it in, start it.
fn replace_in_place(
    release: &Release,
    asset: &Asset,
    downloads: &Path,
    sink: &mut Sink,
) -> Result<Finish, String> {
    let os = Os::current();
    let kind = ArchiveKind::of(&asset.name).ok_or("unknown archive type")?;
    let exe = std::env::current_exe().map_err(|e| format!("could not find this program: {e}"))?;
    let target = install_target(&exe, os);
    let parent = target
        .parent()
        .ok_or_else(|| format!("{} has no folder", target.display()))?;
    // Staged in the same folder so the final move is a rename, not a copy.
    let staging = with_suffix(&target, ".update");
    let writable = remove_path(&staging).and_then(|()| std::fs::create_dir(&staging));
    if let Err(e) = writable {
        return Ok(open_release_page(format!(
            "Can't write to {} ({e}); download Launcher {} from the release page",
            parent.display(),
            release.version()
        )));
    }
    let result = download(asset, downloads, sink).and_then(|archive_path| {
        sink.report("Unpacking…", None);
        let unpacked = archive::extract(&archive_path, kind, &staging);
        let _ = std::fs::remove_file(&archive_path);
        unpacked?;
        let new = install::find_program(&staging, BIN, os)
            .ok_or_else(|| format!("no {BIN} in {}", asset.name))?;
        sink.report("Replacing the launcher…", None);
        swap_in(&target, &new)
    });
    let _ = remove_dir_if_present(&staging);
    result?;
    sink.report("Starting the new version…", None);
    install::launch(&target)
        .map_err(|e| format!("updated, but could not start the new version: {e}"))?;
    Ok(Finish::Exit)
}

/// Open the release page and say why.
fn open_release_page(reason: String) -> Finish {
    match opener::open_browser(RELEASES_URL) {
        Ok(()) => Finish::Message(format!("{reason}; opened it in the browser")),
        Err(_) => Finish::Message(format!("{reason}: {RELEASES_URL}")),
    }
}

// ---------------------------------------------------------------------- the UI's model

/// What the banner at the top of the window shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Banner {
    Hidden,
    /// A newer launcher is published.
    Available {
        version: String,
    },
    /// Downloading or installing it.
    Working {
        phase: String,
        fraction: Option<f64>,
    },
    /// The update stopped; nothing was changed.
    Failed {
        reason: String,
    },
    /// The update could not run here; what to do instead.
    Info {
        text: String,
    },
}

/// The launcher's update offer and its running update, on the UI thread.
pub struct SelfUpdate {
    /// Release build and online.
    enabled: bool,
    offer: RefCell<Option<Release>>,
    dismissed: Cell<bool>,
    job: RefCell<Option<Arc<Mutex<Progress>>>>,
    failure: RefCell<Option<String>>,
    info: RefCell<Option<String>>,
    exit: Cell<bool>,
}

impl SelfUpdate {
    pub fn new(enabled: bool) -> SelfUpdate {
        SelfUpdate {
            enabled,
            offer: RefCell::new(None),
            dismissed: Cell::new(false),
            job: RefCell::new(None),
            failure: RefCell::new(None),
            info: RefCell::new(None),
            exit: Cell::new(false),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Take the launcher's latest release from the cache; offered when newer than this build.
    pub fn set_release(&self, release: Option<&Release>) {
        let newer = release
            .filter(|r| self.enabled && is_newer(r.version(), CURRENT_VERSION))
            .cloned();
        *self.offer.borrow_mut() = newer;
    }

    pub fn banner(&self) -> Banner {
        if let Some(job) = self.job.borrow().as_ref() {
            let p = job.lock().map(|p| p.clone()).unwrap_or_default();
            return Banner::Working {
                phase: p.phase,
                fraction: p.fraction,
            };
        }
        if self.dismissed.get() {
            return Banner::Hidden;
        }
        if let Some(reason) = self.failure.borrow().clone() {
            return Banner::Failed { reason };
        }
        if let Some(text) = self.info.borrow().clone() {
            return Banner::Info { text };
        }
        match self.offer.borrow().as_ref() {
            Some(release) => Banner::Available {
                version: release.version().to_string(),
            },
            None => Banner::Hidden,
        }
    }

    /// Changes when the banner's buttons or text change (not with download progress, which
    /// the banner paints live).
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match self.banner() {
            Banner::Hidden => 0.hash(&mut h),
            Banner::Available { version } => (1, version).hash(&mut h),
            Banner::Working { .. } => 2.hash(&mut h),
            Banner::Failed { reason } => (3, reason).hash(&mut h),
            Banner::Info { text } => (4, text).hash(&mut h),
        }
        h.finish()
    }

    /// Hide the banner until the launcher starts again.
    pub fn dismiss(&self) {
        self.dismissed.set(true);
    }

    /// Show `reason` as a failed update.
    pub fn fail(&self, reason: String) {
        self.dismissed.set(false);
        *self.failure.borrow_mut() = Some(reason);
    }

    /// Start updating to the offered release on a worker thread.
    pub fn start(&self, downloads: PathBuf) {
        if self.job.borrow().is_some() {
            return;
        }
        let Some(release) = self.offer.borrow().clone() else {
            return;
        };
        *self.failure.borrow_mut() = None;
        *self.info.borrow_mut() = None;
        self.dismissed.set(false);
        let progress = Arc::new(Mutex::new(Progress {
            phase: "Starting…".to_string(),
            ..Progress::default()
        }));
        *self.job.borrow_mut() = Some(Arc::clone(&progress));
        std::thread::spawn(move || {
            let mut sink = Sink {
                progress: Arc::clone(&progress),
                last_wake: Instant::now(),
            };
            let outcome = run(&release, &downloads, &mut sink);
            if let Ok(mut p) = progress.lock() {
                p.outcome = Some(outcome);
            }
            agg_gui::animation::signal_async_state_change();
        });
    }

    /// Collect a finished update; `true` when the banner changed. Call once per frame.
    pub fn pump(&self) -> bool {
        let outcome = self
            .job
            .borrow()
            .as_ref()
            .and_then(|job| job.lock().ok().and_then(|mut p| p.outcome.take()));
        let Some(outcome) = outcome else {
            return false;
        };
        match outcome {
            // Keep showing the last phase while the window closes.
            Ok(Finish::Exit) => {
                self.exit.set(true);
                return true;
            }
            Ok(Finish::Message(text)) => *self.info.borrow_mut() = Some(text),
            Err(reason) => *self.failure.borrow_mut() = Some(reason),
        }
        *self.job.borrow_mut() = None;
        true
    }

    /// Whether the update has handed over and the launcher should close.
    pub fn should_exit(&self) -> bool {
        self.exit.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("launcher-self-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag: tag.to_string(),
            assets: names
                .iter()
                .map(|n| Asset {
                    name: n.to_string(),
                    url: format!("https://x/{n}"),
                    size: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.9", "0.1.10"));
        assert!(is_newer("v0.2.0", "0.1.1"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.1.1-beta", "0.1.1"));
        assert!(!is_newer("latest", "0.1.1"));
        assert!(!is_newer("0.2.0", "junk"));
    }

    #[test]
    fn picks_the_setup_on_windows_and_an_archive_elsewhere() {
        let r = release(
            "v0.1.2",
            &[
                "rust-apps-launcher-0.1.2-windows-x86_64.zip",
                "rust-apps-launcher-0.1.2-windows-x86_64-setup.exe",
                "RustAppsLauncher-0.1.2-macos-universal.zip",
                "rust-apps-launcher-0.1.2-linux-x86_64.tar.gz",
                "rust-apps-launcher-0.1.2-source.tar.gz",
            ],
        );
        let name = |os, arch| pick_asset(&r, os, arch).map(|a| a.name.as_str());
        assert_eq!(
            name(Os::Windows, Arch::X86_64),
            Some("rust-apps-launcher-0.1.2-windows-x86_64-setup.exe")
        );
        assert_eq!(
            name(Os::MacOs, Arch::Aarch64),
            Some("RustAppsLauncher-0.1.2-macos-universal.zip")
        );
        assert_eq!(
            name(Os::Linux, Arch::X86_64),
            Some("rust-apps-launcher-0.1.2-linux-x86_64.tar.gz")
        );
        assert_eq!(name(Os::Linux, Arch::Aarch64), None);
        // A Windows release with only the zip cannot update an install in Program Files.
        let zip_only = release("v0.1.2", &["rust-apps-launcher-0.1.2-windows-x86_64.zip"]);
        assert!(pick_asset(&zip_only, Os::Windows, Arch::X86_64).is_none());
    }

    #[test]
    fn finds_the_enclosing_app_bundle_on_macos() {
        let exe = Path::new("/Applications/RustAppsLauncher.app/Contents/MacOS/rust-apps-launcher");
        assert_eq!(
            install_target(exe, Os::MacOs),
            PathBuf::from("/Applications/RustAppsLauncher.app")
        );
        let bare = Path::new("/home/me/bin/rust-apps-launcher");
        assert_eq!(install_target(bare, Os::Linux), bare.to_path_buf());
        assert_eq!(install_target(bare, Os::MacOs), bare.to_path_buf());
    }

    #[test]
    fn swaps_a_file_in_and_removes_the_old_one() {
        let dir = scratch("swap-file");
        let target = dir.join("rust-apps-launcher");
        let new = dir.join("staged").join("rust-apps-launcher");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        // A leftover from an earlier attempt does not get in the way.
        std::fs::write(dir.join("rust-apps-launcher.old"), b"stale").unwrap();
        swap_in(&target, &new).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(!new.exists());
        assert!(!dir.join("rust-apps-launcher.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swaps_a_bundle_folder_in() {
        let dir = scratch("swap-dir");
        let target = dir.join("RustAppsLauncher.app");
        let new = dir.join("staged").join("RustAppsLauncher.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        std::fs::create_dir_all(new.join("Contents")).unwrap();
        std::fs::write(target.join("Contents").join("v"), b"old").unwrap();
        std::fs::write(new.join("Contents").join("v"), b"new").unwrap();
        swap_in(&target, &new).unwrap();
        assert_eq!(
            std::fs::read(target.join("Contents").join("v")).unwrap(),
            b"new"
        );
        assert!(!dir.join("RustAppsLauncher.app.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restores_the_old_version_when_the_new_one_cannot_move_in() {
        let dir = scratch("swap-fail");
        let target = dir.join("rust-apps-launcher");
        std::fs::write(&target, b"old").unwrap();
        let missing = dir.join("staged").join("rust-apps-launcher");
        let err = swap_in(&target, &missing).unwrap_err();
        assert!(err.contains("could not move the new version in"), "{err}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert!(!dir.join("rust-apps-launcher.old").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_target_is_an_error_not_a_half_swap() {
        let dir = scratch("swap-missing");
        let new = dir.join("new");
        std::fs::write(&new, b"new").unwrap();
        assert!(swap_in(&dir.join("gone"), &new).is_err());
        assert!(new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn offers_only_newer_releases_and_only_when_enabled() {
        let newer = release("v99.0.0", &[]);
        let same = release(&format!("v{CURRENT_VERSION}"), &[]);
        let update = SelfUpdate::new(true);
        update.set_release(Some(&same));
        assert_eq!(update.banner(), Banner::Hidden);
        update.set_release(Some(&newer));
        assert_eq!(
            update.banner(),
            Banner::Available {
                version: "99.0.0".to_string()
            }
        );
        update.dismiss();
        assert_eq!(update.banner(), Banner::Hidden);

        let disabled = SelfUpdate::new(false);
        disabled.set_release(Some(&newer));
        assert_eq!(disabled.banner(), Banner::Hidden);
    }
}
