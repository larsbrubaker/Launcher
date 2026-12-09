//! What the launcher remembers between runs: where it keeps things on disk, which apps are
//! installed (and how), and the user's view settings. One JSON file in the data folder.
//!
//! Layout under the data folder (`%LOCALAPPDATA%\RustAppsLauncher` on Windows,
//! `~/Library/Application Support/RustAppsLauncher` on macOS, `~/.local/share/...` on Linux):
//!
//! ```text
//! launcher.json            this file
//! apps/<id>/<version>/     an installed copy
//! downloads/               release archives while they download
//! src/<repo>/              source checkouts for from-source builds, laid out side by side
//!                          as in the rust-apps superproject (agg-gui beside the app)
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The launcher's folders.
#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// The per-user data folder, or `LAUNCHER_HOME` when set (tests and portable use).
    pub fn default_location() -> Paths {
        if let Some(home) = std::env::var_os("LAUNCHER_HOME") {
            return Paths {
                root: PathBuf::from(home),
            };
        }
        let base = dirs::data_local_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Paths {
            root: base.join("RustAppsLauncher"),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("launcher.json")
    }
    pub fn apps_dir(&self) -> PathBuf {
        self.root.join("apps")
    }
    pub fn app_dir(&self, id: &str) -> PathBuf {
        self.apps_dir().join(id)
    }
    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }
    pub fn src_dir(&self) -> PathBuf {
        self.root.join("src")
    }
    /// Checkout folder for `owner/name`: the repository name alone, so relative paths like
    /// `../agg-gui` resolve between checkouts exactly as in the superproject.
    pub fn checkout_dir(&self, repo: &str) -> PathBuf {
        self.src_dir().join(repo_name(repo))
    }
}

/// `name` of `owner/name`.
pub fn repo_name(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

/// How an installed copy got here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallSource {
    /// Unpacked from a GitHub Release asset.
    Release,
    /// Built locally from the repository's default branch.
    Source,
}

/// One installed app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    /// Display version: the release tag without its `v`, or the crate version of a source
    /// build.
    pub version: String,
    pub source: InstallSource,
    /// The program to start, relative to the install folder.
    pub program: PathBuf,
    /// Install folder relative to `apps/<id>/`.
    pub folder: String,
    /// The release tag (release installs) or the commit built (source installs): what the
    /// update check compares against.
    pub revision: String,
    /// Seconds since the Unix epoch.
    pub installed_at: u64,
}

/// How the grid is ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortMode {
    #[default]
    RecentlyUpdated,
    Name,
    InstalledFirst,
}

impl SortMode {
    pub const ALL: [SortMode; 3] = [
        SortMode::RecentlyUpdated,
        SortMode::Name,
        SortMode::InstalledFirst,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortMode::RecentlyUpdated => "Recently updated",
            SortMode::Name => "Name",
            SortMode::InstalledFirst => "Installed first",
        }
    }
}

/// Everything saved in `launcher.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub installed: BTreeMap<String, Installed>,
    pub hidden: BTreeSet<String>,
    pub sort: SortMode,
    pub list_view: bool,
}

impl Settings {
    /// Read the settings file; a missing or unreadable file gives the defaults.
    pub fn load(paths: &Paths) -> Settings {
        std::fs::read_to_string(paths.settings_file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Write the settings file atomically (temp file, then rename).
    pub fn save(&self, paths: &Paths) -> std::io::Result<()> {
        std::fs::create_dir_all(&paths.root)?;
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let target = paths.settings_file();
        let temp = target.with_extension("json.tmp");
        std::fs::write(&temp, json)?;
        std::fs::rename(&temp, &target)
    }
}

/// Full path of an installed app's program.
pub fn program_path(paths: &Paths, id: &str, installed: &Installed) -> PathBuf {
    paths
        .app_dir(id)
        .join(&installed.folder)
        .join(&installed.program)
}

/// Seconds since the Unix epoch, now.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Remove `dir` and everything in it, if it exists.
pub fn remove_dir_if_present(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_the_file() {
        let dir = std::env::temp_dir().join(format!("launcher-store-test-{}", std::process::id()));
        let paths = Paths { root: dir.clone() };
        let mut settings = Settings::default();
        settings.hidden.insert("antidote".into());
        settings.sort = SortMode::Name;
        settings.installed.insert(
            "hdtreemap".into(),
            Installed {
                version: "0.1.1".into(),
                source: InstallSource::Release,
                program: PathBuf::from("hdtreemap.exe"),
                folder: "0.1.1".into(),
                revision: "v0.1.1".into(),
                installed_at: 5,
            },
        );
        settings.save(&paths).unwrap();
        assert_eq!(Settings::load(&paths), settings);
        remove_dir_if_present(&dir).unwrap();
    }

    #[test]
    fn checkouts_sit_side_by_side() {
        let paths = Paths {
            root: PathBuf::from("/data"),
        };
        assert_eq!(
            paths.checkout_dir("larsbrubaker/agg-gui"),
            PathBuf::from("/data/src/agg-gui")
        );
    }
}
