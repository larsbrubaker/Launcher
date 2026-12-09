//! Build from source: for apps without a release for this platform.
//!
//! The app and the sibling repositories its Cargo.toml reaches by relative path (agg-gui,
//! agg-rust, …) are shallow-cloned side by side under `src/`, exactly as the rust-apps
//! superproject lays them out, so `../agg-gui/agg-gui` resolves. Each later build fetches
//! the newest commit and resets to it (the checkouts belong to the launcher), and keeps the
//! `target/` folder so rebuilds are incremental. The built program (and the repo's
//! `assets/` folder, which some apps read beside their executable) is copied to
//! `apps/<id>/src-<commit>/`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::catalog::AppEntry;
use crate::github::RepoInfo;
use crate::install::{command, remove_other_versions, tool_available, Reporter};
use crate::platform::Os;
use crate::store::{now_secs, remove_dir_if_present, InstallSource, Installed, Paths};

pub fn install(
    paths: &Paths,
    entry: &AppEntry,
    info: Option<&RepoInfo>,
    reporter: &mut Reporter,
) -> Result<Installed, String> {
    let build = entry
        .native()
        .ok_or_else(|| format!("{} has no desktop version", entry.name))?;
    reporter.report("Checking for git and cargo…", None);
    if !tool_available("git") {
        return Err("Building from source needs git (https://git-scm.com)".to_string());
    }
    if !tool_available("cargo") {
        return Err("Building from source needs Rust (https://rustup.rs)".to_string());
    }

    let mut repos: Vec<&str> = build.siblings.to_vec();
    repos.push(entry.repo);
    for (i, repo) in repos.iter().enumerate() {
        reporter.check_cancel()?;
        let branch = if *repo == entry.repo {
            info.and_then(|i| i.default_branch.as_deref())
        } else {
            None
        };
        let label = format!("Fetching {} ({}/{})", crate::store::repo_name(repo), i + 1, repos.len());
        reporter.report(label, None);
        sync_checkout(paths, repo, branch, reporter)?;
    }

    let checkout = paths.checkout_dir(entry.repo);
    let commit = head_commit(&checkout)?;
    run_cargo_build(&checkout, build.package, reporter)?;
    reporter.check_cancel()?;

    reporter.report("Installing…", None);
    let os = Os::current();
    let bin_name = format!("{}{}", build.bin, os.exe_suffix());
    let built = checkout.join("target").join("release").join(&bin_name);
    if !built.is_file() {
        return Err(format!("cargo finished but {} is missing", built.display()));
    }
    let short = &commit[..commit.len().min(10)];
    let folder = format!("src-{short}");
    let dest = paths.app_dir(entry.id).join(&folder);
    remove_dir_if_present(&dest).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    std::fs::copy(&built, dest.join(&bin_name)).map_err(|e| e.to_string())?;
    let assets = checkout.join("assets");
    if assets.is_dir() {
        copy_dir(&assets, &dest.join("assets")).map_err(|e| e.to_string())?;
    }
    remove_other_versions(paths, entry.id, &folder);
    let version = crate_version(&checkout).unwrap_or_else(|| "dev".to_string());
    Ok(Installed {
        version,
        source: InstallSource::Source,
        program: PathBuf::from(bin_name),
        folder,
        revision: commit,
        installed_at: now_secs(),
    })
}

/// Clone `repo` (shallow, with submodules), or fetch its newest commit and reset to it.
fn sync_checkout(
    paths: &Paths,
    repo: &str,
    branch: Option<&str>,
    reporter: &Reporter,
) -> Result<(), String> {
    let dir = paths.checkout_dir(repo);
    let url = format!("https://github.com/{repo}.git");
    if dir.join(".git").exists() {
        let refspec = branch.unwrap_or("HEAD");
        run_git(&dir, &["fetch", "--depth", "1", "origin", refspec], reporter)?;
        run_git(&dir, &["reset", "--hard", "FETCH_HEAD"], reporter)?;
        run_git(
            &dir,
            &["submodule", "update", "--init", "--recursive", "--depth", "1"],
            reporter,
        )?;
    } else {
        remove_dir_if_present(&dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(paths.src_dir()).map_err(|e| e.to_string())?;
        let target = dir.to_string_lossy().to_string();
        let mut args = vec![
            "clone",
            "--depth",
            "1",
            "--recurse-submodules",
            "--shallow-submodules",
        ];
        if let Some(b) = branch {
            args.extend(["--branch", b]);
        }
        args.extend([url.as_str(), target.as_str()]);
        run_git(&paths.src_dir(), &args, reporter)?;
    }
    Ok(())
}

fn run_git(cwd: &Path, args: &[&str], reporter: &Reporter) -> Result<(), String> {
    let mut cmd = command("git");
    cmd.args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // Drain stderr on its own thread so a chatty git never blocks on a full pipe.
    let reader = child.stderr.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = s.read_to_string(&mut text);
            text
        })
    });
    reporter.track(child);
    let ok = reporter.wait_tracked()?;
    let message = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    if ok {
        return Ok(());
    }
    Err(format!("git {} failed: {}", args[0], last_line(&message)))
}

fn head_commit(dir: &Path) -> Result<String, String> {
    let output = command("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("could not read the checked-out commit".to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// `cargo build --release -p <package>`, reporting cargo's own progress bar ("Building
/// [===>  ] 120/310: …"), which it prints to a pipe when `CARGO_TERM_PROGRESS_WHEN=always`.
fn run_cargo_build(checkout: &Path, package: &str, reporter: &mut Reporter) -> Result<(), String> {
    reporter.report(format!("Building {package}…"), None);
    let mut cmd = command("cargo");
    cmd.args(["build", "--release", "-p", package])
        .current_dir(checkout)
        .env("CARGO_TERM_PROGRESS_WHEN", "always")
        .env("CARGO_TERM_PROGRESS_WIDTH", "100")
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stderr = child.stderr.take();
    reporter.track(child);

    let mut tail: Vec<String> = Vec::new();
    if let Some(mut stderr) = stderr {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        loop {
            let n = match stderr.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &byte in &buf[..n] {
                if byte == b'\n' || byte == b'\r' {
                    let text = String::from_utf8_lossy(&line).trim().to_string();
                    line.clear();
                    if text.is_empty() {
                        continue;
                    }
                    if let Some((done, total, name)) = parse_progress(&text) {
                        reporter.report(
                            format!("Building {done}/{total}: {name}"),
                            Some(done as f64 / total.max(1) as f64),
                        );
                    } else {
                        if let Some(rest) = text.strip_prefix("Compiling ") {
                            reporter.report(format!("Compiling {rest}"), None);
                        }
                        tail.push(text);
                        if tail.len() > 40 {
                            tail.remove(0);
                        }
                    }
                } else {
                    line.push(byte);
                }
            }
        }
    }
    if reporter.wait_tracked()? {
        return Ok(());
    }
    let error = tail
        .iter()
        .find(|l| l.starts_with("error"))
        .or(tail.last())
        .cloned()
        .unwrap_or_else(|| "cargo build failed".to_string());
    Err(error)
}

/// Parse cargo's progress line `Building [=====>   ] 120/310: foo, bar`.
pub fn parse_progress(line: &str) -> Option<(u64, u64, String)> {
    let rest = line.strip_prefix("Building")?.trim_start();
    let after_bar = rest.strip_prefix('[')?.split_once(']')?.1.trim_start();
    let (counts, names) = after_bar.split_once(':').unwrap_or((after_bar, ""));
    let (done, total) = counts.trim().split_once('/')?;
    let names = names.trim();
    let first = names.split(',').next().unwrap_or("").trim().to_string();
    Some((done.parse().ok()?, total.parse().ok()?, first))
}

/// The version in the checkout's Cargo.toml (`[workspace.package]` or `[package]`).
fn crate_version(checkout: &Path) -> Option<String> {
    let text = std::fs::read_to_string(checkout.join("Cargo.toml")).ok()?;
    text.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("version")?.trim_start().strip_prefix('=')?;
        let v = rest.trim().strip_prefix('"')?.split('"').next()?;
        Some(v.to_string())
    })
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn last_line(text: &str) -> &str {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim()
}

/// Remove the app's source checkout and build cache (`src/<repo>/`), which can be large.
/// Shared siblings (agg-gui, …) stay for other apps.
pub fn clear_build_cache(paths: &Paths, entry: &AppEntry) -> std::io::Result<()> {
    remove_dir_if_present(&paths.checkout_dir(entry.repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cargo_progress() {
        assert_eq!(
            parse_progress("Building [=======>     ] 120/310: agg-gui, wgpu"),
            Some((120, 310, "agg-gui".to_string()))
        );
        assert_eq!(
            parse_progress("Building [=>] 3/9"),
            Some((3, 9, String::new()))
        );
        assert_eq!(parse_progress("Compiling foo v1.0"), None);
    }
}
