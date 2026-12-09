//! The desktop the launcher runs on, and how release assets are named for it.
//!
//! The rust-apps release workflows (HDTreeMap's `release.yml` is the model) name their
//! packages `<app>-<version>-<os>-<arch>.<ext>`: `windows-x86_64.zip`, `macos-universal.zip`,
//! `linux-x86_64.tar.gz`. Windows releases may also carry a NativeInstaller setup,
//! `<app>-<version>-windows-x86_64-setup.exe`, which is preferred over the zip beside it.
//! [`asset_score`] picks the best match for this machine.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::MacOs => "macOS",
            Os::Linux => "Linux",
        }
    }

    /// Words an asset name uses for this OS.
    fn asset_words(self) -> &'static [&'static str] {
        match self {
            Os::Windows => &["windows", "win64", "win"],
            Os::MacOs => &["macos", "darwin", "mac", "osx"],
            Os::Linux => &["linux"],
        }
    }

    pub fn exe_suffix(self) -> &'static str {
        match self {
            Os::Windows => ".exe",
            _ => "",
        }
    }
}

/// The CPU, as asset names spell it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

impl Arch {
    pub fn current() -> Arch {
        if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::X86_64
        }
    }

    fn asset_words(self) -> &'static [&'static str] {
        match self {
            Arch::X86_64 => &["x86_64", "x64", "amd64"],
            Arch::Aarch64 => &["aarch64", "arm64"],
        }
    }
}

/// Package formats the installer can unpack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    TarGz,
    /// A NativeInstaller setup exe (`…-setup.exe`), unpacked with `ni_payload::unpack`.
    Setup,
}

impl ArchiveKind {
    pub fn of(name: &str) -> Option<ArchiveKind> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".zip") {
            Some(ArchiveKind::Zip)
        } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            Some(ArchiveKind::TarGz)
        } else if lower.ends_with("-setup.exe") {
            Some(ArchiveKind::Setup)
        } else {
            None
        }
    }
}

/// How well a release asset named `name` fits `os`/`arch`: `None` if it is not for this
/// machine (or not a package), higher is better. Among equally good matches a setup exe
/// beats an archive.
pub fn asset_score(name: &str, os: Os, arch: Arch) -> Option<u32> {
    let kind = ArchiveKind::of(name)?;
    let fit = platform_fit(name, os, arch)?;
    Some(fit * 2 + u32::from(kind == ArchiveKind::Setup))
}

/// 3 for this OS and CPU, 2 for a universal build, 1 for one this machine can still run.
fn platform_fit(name: &str, os: Os, arch: Arch) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .collect();
    let has = |w: &str| words.contains(&w);
    if !os.asset_words().iter().any(|w| has(w)) {
        return None;
    }
    let other_arch = match arch {
        Arch::X86_64 => Arch::Aarch64,
        Arch::Aarch64 => Arch::X86_64,
    };
    if arch.asset_words().iter().any(|w| has(w)) {
        Some(3)
    } else if has("universal") {
        Some(2)
    } else if other_arch.asset_words().iter().any(|w| has(w)) {
        // Apple silicon runs x86_64 under Rosetta; Windows on Arm emulates x64.
        (os != Os::Linux && arch == Arch::Aarch64).then_some(1)
    } else {
        Some(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_hdtreemap_style_assets() {
        let win = "hdtreemap-0.1.1-windows-x86_64.zip";
        let mac = "HDTreeMap-0.1.1-macos-universal.zip";
        let linux = "hdtreemap-0.1.1-linux-x86_64.tar.gz";
        assert_eq!(asset_score(win, Os::Windows, Arch::X86_64), Some(6));
        assert_eq!(asset_score(mac, Os::Windows, Arch::X86_64), None);
        assert_eq!(asset_score(mac, Os::MacOs, Arch::Aarch64), Some(4));
        assert_eq!(asset_score(linux, Os::Linux, Arch::X86_64), Some(6));
        assert_eq!(asset_score(linux, Os::Linux, Arch::Aarch64), None);
        assert_eq!(asset_score("source.tar.gz", Os::Linux, Arch::X86_64), None);
        assert_eq!(asset_score("app-windows-x86_64.msi", Os::Windows, Arch::X86_64), None);
    }

    #[test]
    fn prefers_the_setup_exe_beside_the_zip() {
        let zip = "hdtreemap-0.2.0-windows-x86_64.zip";
        let setup = "hdtreemap-0.2.0-windows-x86_64-setup.exe";
        assert_eq!(ArchiveKind::of(setup), Some(ArchiveKind::Setup));
        let (os, arch) = (Os::Windows, Arch::X86_64);
        assert!(asset_score(setup, os, arch) > asset_score(zip, os, arch));
        // Another exe is not a package.
        assert_eq!(asset_score("hdtreemap-windows-x86_64.exe", os, arch), None);
    }

    #[test]
    fn darwin_is_not_mistaken_for_windows() {
        assert_eq!(
            asset_score("x-darwin-arm64.tar.gz", Os::Windows, Arch::X86_64),
            None
        );
    }
}
