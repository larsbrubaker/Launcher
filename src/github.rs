//! What GitHub knows that the built-in catalog doesn't: each repository's last push and its
//! latest release with the downloadable assets.
//!
//! Unauthenticated API calls are limited to 60 an hour per address. A refresh costs one call
//! per owner (the repository list) plus one per desktop app (its latest release), so results are cached in `github_cache.json` and refreshed at most every
//! [`CACHE_TTL_SECS`] unless the user asks. Set `GITHUB_TOKEN` to lift the limit.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::store::{now_secs, Paths};

/// How long cached GitHub data is used before refreshing on start-up.
pub const CACHE_TTL_SECS: u64 = 15 * 60;

const USER_AGENT: &str = concat!("rust-apps-launcher/", env!("CARGO_PKG_VERSION"));

/// A downloadable file attached to a release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// A repository's latest published release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub assets: Vec<Asset>,
}

impl Release {
    /// The tag as a display version (`v0.1.1` → `0.1.1`).
    pub fn version(&self) -> &str {
        self.tag
            .strip_prefix("studio-v")
            .or_else(|| self.tag.strip_prefix('v'))
            .unwrap_or(&self.tag)
    }
}

/// What the launcher shows and uses about one repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepoInfo {
    /// Last push to any branch, `YYYY-MM-DD`.
    pub pushed_at: Option<String>,
    pub default_branch: Option<String>,
    pub stars: u64,
    pub release: Option<Release>,
}

/// The cache file: repo info by `owner/name`, and when it was fetched.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cache {
    /// Older catalogs may have listed today's desktop apps as web-only,
    /// in which case a recent fetch never looked up their releases.
    pub launcher_version: String,
    pub fetched_at: u64,
    pub repos: BTreeMap<String, RepoInfo>,
}

impl Cache {
    fn file(paths: &Paths) -> std::path::PathBuf {
        paths.root.join("github_cache.json")
    }

    pub fn load(paths: &Paths) -> Cache {
        std::fs::read_to_string(Self::file(paths))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths) -> std::io::Result<()> {
        std::fs::create_dir_all(&paths.root)?;
        let json = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(Self::file(paths), json)
    }

    pub fn is_stale(&self) -> bool {
        self.launcher_version != env!("CARGO_PKG_VERSION")
            || now_secs().saturating_sub(self.fetched_at) > CACHE_TTL_SECS
    }
}

/// An HTTP agent with the headers GitHub wants.
pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(60)))
        .build()
        .into()
}

fn api_get(agent: &ureq::Agent, url: &str) -> Result<Option<serde_json::Value>, String> {
    let mut request = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.is_empty() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
    }
    match request.call() {
        Ok(mut response) => {
            let body = response
                .body_mut()
                .with_config()
                .limit(8 * 1024 * 1024)
                .read_to_string()
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&body)
                .map(Some)
                .map_err(|e| e.to_string())
        }
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => Err(
            "GitHub rate limit reached; try again later or set GITHUB_TOKEN".to_string(),
        ),
        Err(ureq::Error::StatusCode(code)) => Err(format!("GitHub answered {code} for {url}")),
        Err(e) => Err(e.to_string()),
    }
}

/// Parse `GET /repos/{repo}`.
pub fn parse_repo(json: &serde_json::Value) -> RepoInfo {
    RepoInfo {
        pushed_at: json["pushed_at"]
            .as_str()
            .map(|s| s.chars().take(10).collect()),
        default_branch: json["default_branch"].as_str().map(str::to_string),
        stars: json["stargazers_count"].as_u64().unwrap_or(0),
        release: None,
    }
}

/// Parse `GET /repos/{repo}/releases/latest`.
pub fn parse_release(json: &serde_json::Value) -> Option<Release> {
    let tag = json["tag_name"].as_str()?.to_string();
    let assets = json["assets"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    Some(Asset {
                        name: a["name"].as_str()?.to_string(),
                        url: a["browser_download_url"].as_str()?.to_string(),
                        size: a["size"].as_u64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Release { tag, assets })
}

/// Every public repository of `owner`, by lowercase `owner/name`: one paged call instead
/// of one per repository.
pub fn fetch_owner_repos(
    agent: &ureq::Agent,
    owner: &str,
) -> Result<std::collections::HashMap<String, RepoInfo>, String> {
    let mut out = std::collections::HashMap::new();
    for page in 1..=10 {
        let url = format!(
            "https://api.github.com/users/{owner}/repos?per_page=100&type=owner&page={page}"
        );
        let Some(json) = api_get(agent, &url)? else {
            return Err(format!("{owner} was not found on GitHub"));
        };
        let list = json.as_array().cloned().unwrap_or_default();
        for repo in &list {
            if let Some(name) = repo["full_name"].as_str() {
                out.insert(name.to_lowercase(), parse_repo(repo));
            }
        }
        if list.len() < 100 {
            break;
        }
    }
    Ok(out)
}

/// The latest release of `repo`, if it has one.
pub fn fetch_release(agent: &ureq::Agent, repo: &str) -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    Ok(api_get(agent, &url)?.as_ref().and_then(parse_release))
}

/// The commit a remote branch points at, via `git ls-remote` (no API quota).
pub fn remote_head(repo: &str, branch: Option<&str>) -> Option<String> {
    let url = format!("https://github.com/{repo}.git");
    let reference = branch.map_or("HEAD".to_string(), |b| format!("refs/heads/{b}"));
    let output = crate::install::command("git")
        .args(["ls-remote", &url, &reference])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .map(str::to_string)
}

/// Download `url` to `dest`, calling `progress(done, total)` as bytes arrive. Stops with an
/// error when `cancelled()` turns true.
pub fn download(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    mut progress: impl FnMut(u64, Option<u64>),
    cancelled: impl Fn() -> bool,
) -> Result<(), String> {
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = response
        .headers()
        .get("Content-Length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = response.into_body().into_reader();
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    loop {
        if cancelled() {
            return Err("Cancelled".to_string());
        }
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buffer[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(done, total);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_refreshes_recent_web_only_cache() {
        let json = serde_json::json!({
            "fetched_at": now_secs(),
            "repos": {"larsbrubaker/box3d-rust": {"release": null}}
        });
        let mut cache: Cache = serde_json::from_value(json).unwrap();
        assert!(cache.is_stale());
        cache.launcher_version = "0.1.5".into();
        assert!(cache.is_stale());
        cache.launcher_version = env!("CARGO_PKG_VERSION").into();
        assert!(!cache.is_stale());
    }

    #[test]
    fn studio_versions_keep_the_full_tag_for_updates() {
        let release = parse_release(&serde_json::json!({"tag_name":"studio-v0.1.1"})).unwrap();
        assert_eq!(release.version(), "0.1.1");
        assert_eq!(release.tag, "studio-v0.1.1");
    }

    #[test]
    fn parses_release_json() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"tag_name":"v0.1.1","assets":[{"name":"a-windows-x86_64.zip",
            "browser_download_url":"https://x/a.zip","size":42}]}"#,
        )
        .unwrap();
        let release = parse_release(&json).unwrap();
        assert_eq!(release.version(), "0.1.1");
        assert_eq!(release.assets[0].size, 42);
    }

    #[test]
    fn parses_repo_json() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"pushed_at":"2026-12-08T10:00:00Z","default_branch":"main","stargazers_count":7}"#,
        )
        .unwrap();
        let info = parse_repo(&json);
        assert_eq!(info.pushed_at.as_deref(), Some("2026-12-08"));
        assert_eq!(info.default_branch.as_deref(), Some("main"));
        assert_eq!(info.stars, 7);
    }
}
