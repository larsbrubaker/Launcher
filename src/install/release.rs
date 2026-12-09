//! Install from a GitHub Release: download this platform's asset, unpack it into
//! `apps/<id>/<version>/`, find the program, and drop older versions.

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
    let staging = app_dir.join(format!("{folder}.staging"));
    remove_dir_if_present(&staging).map_err(|e| e.to_string())?;
    let unpacked = archive::extract(&partial, kind, &staging);
    let _ = std::fs::remove_file(&partial);
    unpacked?;
    reporter.check_cancel()?;

    let final_dir = app_dir.join(&folder);
    remove_dir_if_present(&final_dir).map_err(|e| e.to_string())?;
    std::fs::rename(&staging, &final_dir).map_err(|e| e.to_string())?;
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

/// A cheap, `Fn` view of the reporter's cancel flag for the download loop (which also
/// borrows the reporter mutably for progress).
fn reporter_cancel_flag(reporter: &Reporter) -> impl Fn() -> bool {
    let flag = std::sync::Arc::clone(&reporter.cancel);
    move || flag.load(std::sync::atomic::Ordering::SeqCst)
}
