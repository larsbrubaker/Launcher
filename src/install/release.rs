//! Install from a GitHub Release: download this platform's asset, unpack it into
//! `apps/<id>/<version>/`, find the program, and drop older versions.
//!
//! A NativeInstaller setup exe (the family's Windows package, preferred when a release has
//! one) is unpacked by `ni_payload::unpack`, which stages, verifies every file's SHA-256 and
//! swaps the folder in all or nothing. A zip or tar.gz is extracted to `<version>.staging`
//! and renamed into place.

use std::fs::File;
use std::path::Path;

use crate::catalog::AppEntry;
use crate::github::{self, Asset, Release, RepoInfo};
use crate::install::{archive, find_program, megabytes, remove_other_versions, Reporter};
use crate::platform::{asset_score, Arch, ArchiveKind, Os};
use crate::store::{now_secs, remove_dir_if_present, InstallSource, Installed, Paths};

/// The release asset for this machine, if the release has one.
pub fn pick_asset(release: &Release) -> Option<&Asset> {
    let (os, arch) = (Os::current(), Arch::current());
    release
        .assets
        .iter()
        .filter_map(|a| asset_score(&a.name, os, arch).map(|s| (s, a)))
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

pub fn install(
    paths: &Paths,
    entry: &AppEntry,
    info: Option<&RepoInfo>,
    reporter: &mut Reporter,
) -> Result<Installed, String> {
    let build = entry
        .native()
        .ok_or_else(|| format!("{} has no desktop version", entry.name))?;
    let release = info
        .and_then(|i| i.release.as_ref())
        .ok_or_else(|| format!("{} has no release", entry.name))?;
    let asset = pick_asset(release)
        .ok_or_else(|| format!("{} {} has no {} download", entry.name, release.tag, Os::current().label()))?;
    let kind = ArchiveKind::of(&asset.name).ok_or("unknown archive type")?;

    let agent = github::agent();
    let partial = paths.downloads_dir().join(format!("{}.part", asset.name));
    reporter.report(format!("Downloading {}", asset.name), Some(0.0));
    let cancel = reporter_cancel_flag(reporter);
    github::download(
        &agent,
        &asset.url,
        &partial,
        |done, total| {
            let total = total.or((asset.size > 0).then_some(asset.size));
            let text = match total {
                Some(t) => format!("Downloading {} / {}", megabytes(done), megabytes(t)),
                None => format!("Downloading {}", megabytes(done)),
            };
            reporter.report(text, total.map(|t| done as f64 / t.max(1) as f64));
        },
        cancel,
    )
    .inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })?;

    reporter.report("Unpacking…", None);
    let version = release.version().to_string();
    let folder = version.clone();
    let app_dir = paths.app_dir(entry.id);
    let final_dir = app_dir.join(&folder);
    let unpacked = if kind == ArchiveKind::Setup {
        unpack_setup(&partial, &final_dir, reporter)
    } else {
        extract_archive(&partial, kind, &app_dir, &folder, reporter)
    };
    let _ = std::fs::remove_file(&partial);
    unpacked?;
    let program = find_program(&final_dir, build.bin, Os::current())
        .ok_or_else(|| format!("no program named {} in {}", build.bin, asset.name))?;
    let program = program
        .strip_prefix(&final_dir)
        .map_err(|e| e.to_string())?
        .to_path_buf();
    remove_other_versions(paths, entry.id, &folder);
    Ok(Installed {
        version,
        source: InstallSource::Release,
        program,
        folder,
        revision: release.tag.clone(),
        installed_at: now_secs(),
    })
}

/// Unpack a NativeInstaller setup into `dir`, all or nothing, reporting progress.
pub fn unpack_setup(setup: &Path, dir: &Path, reporter: &mut Reporter) -> Result<(), String> {
    let mut file = File::open(setup).map_err(|e| e.to_string())?;
    let cancel = std::sync::Arc::clone(&reporter.cancel);
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    ni_payload::unpack(
        &mut file,
        &ni_payload::RUST_APPS_MAGIC,
        dir,
        &mut |phase, fraction| reporter.report(format!("{phase}…"), Some(fraction)),
        &cancel,
    )
    .map(|_| ())
    .map_err(|e| match e {
        ni_payload::UnpackError::Cancelled => "Cancelled".to_string(),
        other => other.to_string(),
    })
}

/// Extract a zip or tar.gz to `<folder>.staging` in `app_dir`, then rename it to `folder`.
fn extract_archive(
    archive_path: &Path,
    kind: ArchiveKind,
    app_dir: &Path,
    folder: &str,
    reporter: &Reporter,
) -> Result<(), String> {
    let staging = app_dir.join(format!("{folder}.staging"));
    remove_dir_if_present(&staging).map_err(|e| e.to_string())?;
    archive::extract(archive_path, kind, &staging)?;
    reporter.check_cancel()?;
    let final_dir = app_dir.join(folder);
    remove_dir_if_present(&final_dir).map_err(|e| e.to_string())?;
    std::fs::rename(&staging, &final_dir).map_err(|e| e.to_string())
}

/// A cheap, `Fn` view of the reporter's cancel flag for the download loop (which also
/// borrows the reporter mutably for progress).
fn reporter_cancel_flag(reporter: &Reporter) -> impl Fn() -> bool {
    let flag = std::sync::Arc::clone(&reporter.cancel);
    move || flag.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("launcher-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Pack a setup exe the way an app's release build will, with the family magic.
    fn pack_setup(dir: &Path, magic: &ni_payload::Magic) -> std::path::PathBuf {
        let stub = dir.join("stub.bin");
        std::fs::write(&stub, b"stand-in for the setup stub").unwrap();
        let program = dir.join("demo.exe");
        std::fs::write(&program, b"the program").unwrap();
        let asset = dir.join("demo-0.2.0-windows-x86_64-setup.exe");
        let files = vec![
            ("demo.exe".to_string(), program),
            ("assets/readme.txt".to_string(), stub.clone()),
        ];
        ni_payload::pack(&stub, &files, "0.2.0", magic, &asset).unwrap();
        asset
    }

    #[test]
    fn installs_a_family_setup_exe() {
        let dir = scratch("setup");
        let setup = pack_setup(&dir, &ni_payload::RUST_APPS_MAGIC);
        let target = dir.join("apps").join("demo").join("0.2.0");
        let mut reporter = Reporter::detached();
        unpack_setup(&setup, &target, &mut reporter).unwrap();
        assert_eq!(std::fs::read(target.join("demo.exe")).unwrap(), b"the program");
        assert!(target.join("assets").join("readme.txt").is_file());
        assert_eq!(
            find_program(&target, "demo", Os::Windows).as_deref(),
            Some(target.join("demo.exe").as_path())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_a_setup_for_another_product_and_keeps_the_folder() {
        let dir = scratch("setup-foreign");
        let setup = pack_setup(&dir, b"OTHERAPP");
        let target = dir.join("0.2.0");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("keep.txt"), b"old").unwrap();
        let mut reporter = Reporter::detached();
        let err = unpack_setup(&setup, &target, &mut reporter).unwrap_err();
        assert!(err.contains("not a complete setup"), "{err}");
        assert!(target.join("keep.txt").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_unpack_installs_nothing() {
        let dir = scratch("setup-cancel");
        let setup = pack_setup(&dir, &ni_payload::RUST_APPS_MAGIC);
        let target = dir.join("0.2.0");
        let mut reporter = Reporter::detached();
        reporter.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(unpack_setup(&setup, &target, &mut reporter), Err("Cancelled".to_string()));
        assert!(!target.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
