//! The build tools a from-source install needs, found where their installers put them, and
//! set up from inside the launcher once the user agrees.
//!
//! Programs started from Finder, the Dock or the Start menu don't get the PATH a shell profile
//! builds, so `~/.cargo/bin` (where rustup puts cargo) is usually missing from the launcher's
//! PATH even on a machine that builds Rust every day. [`search_path`] adds the folders the
//! installers use, and [`Tools`] runs git and cargo by full path with that PATH, so cargo
//! finds rustc and the linker the same way a terminal would.
//!
//! [`missing`] lists what a build would lack. Each [`Setup`] describes itself for the card's
//! consent panel, and [`run_setup`] installs the ones the user accepted at the start of the
//! install job, before the source build:
//!
//! - [`Setup::XcodeTools`] (macOS): Apple's Command Line Tools, which supply git and the
//!   linker. `xcode-select --install` opens macOS's own install window; the job waits for it.
//! - [`Setup::Rust`]: rustup-init from static.rust-lang.org, checked against the SHA-256
//!   published beside it, run with `-y --no-modify-path --profile minimal`, so it needs no
//!   administrator rights and leaves the user's shell profile alone.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::github;
use crate::install::{command, megabytes, Reporter};
use crate::platform::{Arch, Os};
use crate::store::Paths;

/// A missing piece the launcher can install itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setup {
    /// Apple's Command Line Tools: git, clang and the linker (macOS).
    XcodeTools,
    /// rustup with the stable toolchain.
    Rust,
}

impl Setup {
    /// One line for the consent panel: what is installed, from where, and what it costs.
    pub fn describe(self) -> &'static str {
        match self {
            Setup::XcodeTools => {
                "Apple's Command Line Tools (git and the linker). macOS asks in its own window."
            }
            Setup::Rust => {
                "Rust from rust-lang.org: about 500 MB in your home folder, no admin rights."
            }
        }
    }
}

/// What a source build lacks on this machine: the pieces the launcher can install, or the
/// reason it can't build at all.
pub fn missing() -> Result<Vec<Setup>, String> {
    let os = Os::current();
    let path = search_path();
    let mut setup = Vec::new();
    if os == Os::MacOs {
        // Without the Command Line Tools, /usr/bin/git is a stub that pops up Apple's
        // installer when run, so it is never run before this check passes.
        if !xcode_tools_present() {
            setup.push(Setup::XcodeTools);
        }
    } else if locate("git", &path).is_none() {
        return Err(match os {
            Os::Windows => "Building from source needs Git for Windows (git-scm.com)".to_string(),
            _ => "Building from source needs git: install it with your package manager".to_string(),
        });
    }
    if os == Os::Linux && locate("cc", &path).is_none() {
        return Err(
            "Building from source needs a C compiler and linker: install your distribution's \
             build tools (build-essential, base-devel or gcc)"
                .to_string(),
        );
    }
    if !cargo_works(&path) {
        setup.push(Setup::Rust);
    }
    Ok(setup)
}

/// git and cargo by full path, with the PATH they should run under.
#[derive(Clone, Debug)]
pub struct Tools {
    git: PathBuf,
    cargo: PathBuf,
    path: OsString,
}

impl Tools {
    /// Find git and a working cargo, or say what is missing.
    pub fn find() -> Result<Tools, String> {
        let path = search_path();
        let git = locate("git", &path)
            .ok_or_else(|| "Building from source needs git, which was not found".to_string())?;
        let cargo = locate("cargo", &path)
            .filter(|_| cargo_works(&path))
            .ok_or_else(|| "Building from source needs Rust, which was not found".to_string())?;
        Ok(Tools { git, cargo, path })
    }

    pub fn git(&self) -> Command {
        let mut cmd = command(&self.git);
        cmd.env("PATH", &self.path);
        cmd
    }

    pub fn cargo(&self) -> Command {
        let mut cmd = command(&self.cargo);
        cmd.env("PATH", &self.path);
        cmd
    }
}

/// rustup's bin folder: `$CARGO_HOME/bin`, else `~/.cargo/bin`.
pub fn cargo_bin_dir() -> Option<PathBuf> {
    cargo_bin_dir_from(std::env::var_os("CARGO_HOME"), dirs::home_dir())
}

fn cargo_bin_dir_from(cargo_home: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    match cargo_home.filter(|h| !h.is_empty()) {
        Some(h) => Some(PathBuf::from(h).join("bin")),
        None => home.map(|h| h.join(".cargo").join("bin")),
    }
}

/// The launcher's PATH plus the folders installers put git and cargo in, without repeats.
pub fn search_path() -> OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let mut extra: Vec<PathBuf> = cargo_bin_dir().into_iter().collect();
    match Os::current() {
        Os::MacOs => extra.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from)),
        Os::Linux => extra.push(PathBuf::from("/usr/local/bin")),
        Os::Windows => {
            for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
                if let Some(base) = std::env::var_os(var) {
                    let base = PathBuf::from(base);
                    extra.push(base.join("Git").join("cmd"));
                    extra.push(base.join("Programs").join("Git").join("cmd"));
                }
            }
        }
    }
    for dir in extra {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The first `program` (plus `.exe` on Windows) in the folders of `path`.
pub fn locate(program: &str, path: &OsStr) -> Option<PathBuf> {
    let name = format!("{program}{}", Os::current().exe_suffix());
    std::env::split_paths(path)
        .map(|dir| dir.join(&name))
        .find(|candidate| is_runnable(candidate))
}

fn is_runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Whether cargo runs: a rustup install with no default toolchain has a cargo that doesn't.
fn cargo_works(path: &OsStr) -> bool {
    let Some(cargo) = locate("cargo", path) else {
        return false;
    };
    command(cargo)
        .arg("--version")
        .env("PATH", path)
        .stdin(Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Whether `xcode-select -p` names an installed developer folder.
fn xcode_tools_present() -> bool {
    Command::new("/usr/bin/xcode-select")
        .arg("-p")
        .output()
        .map(|o| {
            o.status.success() && Path::new(String::from_utf8_lossy(&o.stdout).trim()).is_dir()
        })
        .unwrap_or(false)
}

/// Install `steps`, in order, inside an install job.
pub fn run_setup(paths: &Paths, steps: &[Setup], reporter: &mut Reporter) -> Result<(), String> {
    for step in steps {
        reporter.check_cancel()?;
        match step {
            Setup::XcodeTools => install_xcode_tools(reporter)?,
            Setup::Rust => install_rust(paths, reporter)?,
        }
    }
    Ok(())
}

/// Open Apple's installer for the Command Line Tools and wait until they are in place.
fn install_xcode_tools(reporter: &mut Reporter) -> Result<(), String> {
    if xcode_tools_present() {
        return Ok(());
    }
    // Returns at once; macOS shows its own window and installs in the background.
    let _ = Command::new("/usr/bin/xcode-select")
        .arg("--install")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let started = Instant::now();
    let limit = Duration::from_secs(2 * 60 * 60);
    while !xcode_tools_present() {
        reporter.check_cancel()?;
        if started.elapsed() > limit {
            return Err("The Command Line Tools did not finish installing".to_string());
        }
        reporter.report(
            "Waiting for Apple's Command Line Tools installer to finish…",
            None,
        );
        std::thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}

/// Install stable Rust: through rustup when it is already here without a toolchain, else by
/// downloading and running rustup-init.
fn install_rust(paths: &Paths, reporter: &mut Reporter) -> Result<(), String> {
    let path = search_path();
    if cargo_works(&path) {
        return Ok(());
    }
    if let Some(rustup) = locate("rustup", &path) {
        reporter.report("Installing the stable Rust toolchain…", None);
        let mut cmd = command(rustup);
        cmd.args(["default", "stable"]).env("PATH", &path);
        return run_reporting(cmd, reporter, "rustup");
    }
    let triple = rustup_triple(Os::current(), Arch::current());
    let exe = format!("rustup-init{}", Os::current().exe_suffix());
    let url = format!("https://static.rust-lang.org/rustup/dist/{triple}/{exe}");
    let agent = github::agent();
    let expected = fetch_checksum(&agent, &format!("{url}.sha256"))?;
    let init = paths.downloads_dir().join(&exe);
    reporter.report("Downloading rustup…", Some(0.0));
    let cancel = std::sync::Arc::clone(&reporter.cancel);
    github::download(
        &agent,
        &url,
        &init,
        |done, total| {
            let text = match total {
                Some(t) => format!("Downloading rustup {} / {}", megabytes(done), megabytes(t)),
                None => format!("Downloading rustup {}", megabytes(done)),
            };
            reporter.report(text, total.map(|t| done as f64 / t.max(1) as f64));
        },
        move || cancel.load(std::sync::atomic::Ordering::SeqCst),
    )
    .inspect_err(|_| {
        let _ = std::fs::remove_file(&init);
    })?;
    let result = verify_and_run_rustup_init(&init, &expected, &path, reporter);
    let _ = std::fs::remove_file(&init);
    result?;
    if cargo_works(&search_path()) {
        Ok(())
    } else {
        Err("Rust installed, but cargo does not run".to_string())
    }
}

fn verify_and_run_rustup_init(
    init: &Path,
    expected: &str,
    path: &OsStr,
    reporter: &mut Reporter,
) -> Result<(), String> {
    let actual = sha256_file(init)?;
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("The rustup download did not match its published checksum".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(init, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    reporter.report("Installing Rust…", None);
    let mut cmd = command(init);
    cmd.args([
        "-y",
        "--no-modify-path",
        "--profile",
        "minimal",
        "--default-toolchain",
        "stable",
    ])
    .env("PATH", path);
    run_reporting(cmd, reporter, "rustup")
}

/// rustup's name for this platform.
fn rustup_triple(os: Os, arch: Arch) -> &'static str {
    match (os, arch) {
        (Os::MacOs, Arch::Aarch64) => "aarch64-apple-darwin",
        (Os::MacOs, Arch::X86_64) => "x86_64-apple-darwin",
        (Os::Windows, Arch::Aarch64) => "aarch64-pc-windows-msvc",
        (Os::Windows, Arch::X86_64) => "x86_64-pc-windows-msvc",
        (Os::Linux, Arch::Aarch64) => "aarch64-unknown-linux-gnu",
        (Os::Linux, Arch::X86_64) => "x86_64-unknown-linux-gnu",
    }
}

/// The hex digest from a `.sha256` file (`<hex> *./rustup-init`).
fn fetch_checksum(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let text = agent
        .get(url)
        .call()
        .map_err(|e| format!("Could not read the rustup checksum: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_checksum(&text).ok_or_else(|| "The rustup checksum file is not a SHA-256".to_string())
}

fn parse_checksum(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_string())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Run `cmd` under the job (so Cancel stops it), showing its latest line as the phase.
fn run_reporting(mut cmd: Command, reporter: &mut Reporter, name: &str) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("{name}: {e}"))?;
    let stderr = child.stderr.take();
    reporter.track(child);
    let mut last = String::new();
    if let Some(mut stderr) = stderr {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        loop {
            let n = match stderr.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &byte in &buf[..n] {
                if byte != b'\n' && byte != b'\r' {
                    line.push(byte);
                    continue;
                }
                let text = String::from_utf8_lossy(&line).trim().to_string();
                line.clear();
                if let Some(rest) = text.strip_prefix("info: ") {
                    reporter.report(format!("Rust: {rest}"), None);
                }
                if !text.is_empty() {
                    last = text;
                }
            }
        }
    }
    if reporter.wait_tracked()? {
        Ok(())
    } else if last.is_empty() {
        Err(format!("{name} failed"))
    } else {
        Err(format!("{name} failed: {last}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_home_wins_over_the_home_folder() {
        assert_eq!(
            cargo_bin_dir_from(Some("/opt/cargo".into()), Some("/Users/a".into())),
            Some(PathBuf::from("/opt/cargo/bin"))
        );
        assert_eq!(
            cargo_bin_dir_from(None, Some("/Users/a".into())),
            Some(PathBuf::from("/Users/a/.cargo/bin"))
        );
        assert_eq!(
            cargo_bin_dir_from(Some("".into()), Some("/Users/a".into())),
            Some(PathBuf::from("/Users/a/.cargo/bin"))
        );
    }

    #[test]
    fn the_search_path_includes_rustups_folder() {
        let dir = cargo_bin_dir().unwrap();
        let path = search_path();
        assert!(std::env::split_paths(&path).any(|p| p == dir));
    }

    #[test]
    fn locate_finds_an_executable_in_a_listed_folder_only() {
        let dir = std::env::temp_dir().join(format!("launcher-locate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = format!("fake-tool{}", Os::current().exe_suffix());
        let tool = dir.join(&name);
        std::fs::write(&tool, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths([PathBuf::from("/nonexistent"), dir.clone()]).unwrap();
        assert_eq!(locate("fake-tool", &path), Some(tool));
        assert_eq!(locate("fake-tool", OsStr::new("/nonexistent")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_rustups_checksum_file() {
        let hex = "63752a1919a3a4793173ec70f8f212621a7ce38ba6a246095984482f4de20f9f";
        assert_eq!(
            parse_checksum(&format!("{hex} *./rustup-init\n")),
            Some(hex.to_string())
        );
        assert_eq!(parse_checksum("<html>not found</html>"), None);
        assert_eq!(parse_checksum(""), None);
    }

    #[test]
    fn hashes_a_file() {
        let file = std::env::temp_dir().join(format!("launcher-sha-{}", std::process::id()));
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(&file);
    }

    /// Downloads and installs real Rust (a few hundred MB), so it runs only when asked, with
    /// CARGO_HOME and RUSTUP_HOME pointing at a throwaway folder and a PATH without cargo:
    /// `CARGO_HOME=/tmp/x/cargo RUSTUP_HOME=/tmp/x/rustup PATH=/usr/bin:/bin <test binary>
    /// installs_rust_into_cargo_home --ignored`.
    #[test]
    #[ignore]
    fn installs_rust_into_cargo_home() {
        let home = std::env::var_os("CARGO_HOME").expect("set CARGO_HOME to a scratch folder");
        assert!(
            std::env::var_os("RUSTUP_HOME").is_some(),
            "set RUSTUP_HOME too"
        );
        assert!(
            !cargo_works(&search_path()),
            "cargo already runs: nothing to test"
        );
        let paths = Paths {
            root: PathBuf::from(&home).join("launcher"),
        };
        let mut reporter = Reporter::detached();
        run_setup(&paths, &[Setup::Rust], &mut reporter).unwrap();
        assert!(cargo_works(&search_path()));
        assert!(Tools::find().is_ok());
        assert!(!paths.downloads_dir().join("rustup-init").exists());
    }

    #[test]
    fn every_platform_has_a_rustup_triple() {
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            for arch in [Arch::X86_64, Arch::Aarch64] {
                assert!(rustup_triple(os, arch).contains('-'));
            }
        }
    }
}
