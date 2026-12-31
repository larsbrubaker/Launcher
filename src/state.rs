//! `LauncherState`: everything the UI reads and every action its buttons take. Lives on the
//! UI thread (`Rc`); worker threads (GitHub refresh, installs) hand results back through
//! `Arc<Mutex<…>>` slots that [`LauncherState::pump`] collects each frame.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::process::Child;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use crate::catalog::{self, AppEntry, Delivery, Section, CATALOG};
use crate::fonts::Fonts;
use crate::github::{self, Cache, RepoInfo};
use crate::install::{self, Job, JobStatus};
use crate::platform::Os;
use crate::self_update::{self, SelfUpdate};
use crate::store::{self, Installed, Paths, Settings, SortMode};
use launcher_kit::details::Shown;

/// What a finished background refresh brings back.
struct RefreshResult {
    cache: Cache,
    errors: Vec<String>,
}

/// The state of one card, derived from everything else.
#[derive(Clone, Debug)]
pub enum CardStatus {
    /// Runs in the browser only.
    WebOnly,
    /// A desktop app that doesn't run on this OS.
    Unsupported,
    Checking,
    /// Not installed; `download` says whether there is one for this system.
    NotInstalled { download: bool },
    Working(JobStatus),
    Installed { update: bool },
}

struct Inner {
    paths: Paths,
    fonts: Fonts,
    settings: RefCell<Settings>,
    cache: RefCell<Cache>,
    jobs: RefCell<HashMap<String, Job>>,
    errors: RefCell<HashMap<String, String>>,
    running: RefCell<HashMap<String, Child>>,
    refresh: RefCell<Option<Arc<Mutex<Option<RefreshResult>>>>>,
    notice: RefCell<Option<String>>,
    section: Cell<Section>,
    search: RefCell<String>,
    show_hidden: Cell<bool>,
    /// The app whose details are open.
    shown: Shown<AppEntry>,
    generation: Cell<u64>,
    self_update: SelfUpdate,
}

#[derive(Clone)]
pub struct LauncherState(Rc<Inner>);

impl LauncherState {
    /// Load settings and cached GitHub data; refresh from GitHub when the cache is stale
    /// (and `online`).
    pub fn new(paths: Paths, fonts: Fonts, online: bool) -> LauncherState {
        let settings = Settings::load(&paths);
        let cache = github::Cache::load(&paths);
        let stale = cache.is_stale();
        let self_update = SelfUpdate::new(online && self_update::allowed());
        let launcher_release = cache
            .repos
            .get(self_update::REPO)
            .map(|i| i.release.clone());
        self_update.set_release(launcher_release.clone().flatten().as_ref());
        let state = LauncherState(Rc::new(Inner {
            paths,
            fonts,
            settings: RefCell::new(settings),
            cache: RefCell::new(cache),
            jobs: RefCell::new(HashMap::new()),
            errors: RefCell::new(HashMap::new()),
            running: RefCell::new(HashMap::new()),
            refresh: RefCell::new(None),
            notice: RefCell::new(None),
            section: Cell::new(Section::Apps),
            search: RefCell::new(String::new()),
            show_hidden: Cell::new(false),
            shown: Shown::default(),
            generation: Cell::new(1),
            self_update,
        }));
        // A cache written before the launcher checked its own release lacks it: refresh.
        let check_self = state.0.self_update.enabled() && launcher_release.is_none();
        if online && (stale || check_self) {
            state.refresh();
        }
        state
    }

    pub fn fonts(&self) -> &Fonts {
        &self.0.fonts
    }

    pub fn paths(&self) -> &Paths {
        &self.0.paths
    }

    /// Bumped on every change the widget tree shows; the `Rebuilder`s key on it.
    pub fn generation(&self) -> u64 {
        self.0.generation.get()
    }

    fn changed(&self) {
        self.0.generation.set(self.0.generation.get() + 1);
        agg_gui::animation::request_draw();
    }

    fn save_settings(&self) {
        if let Err(e) = self.0.settings.borrow().save(&self.0.paths) {
            self.set_notice(format!("Could not save settings: {e}"));
        }
    }

    // ------------------------------------------------------------------ background work

    /// Re-read every repository from GitHub in the background.
    pub fn refresh(&self) {
        if self.is_refreshing() {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        *self.0.refresh.borrow_mut() = Some(Arc::clone(&slot));
        let check_self = self.0.self_update.enabled();
        std::thread::spawn(move || {
            let agent = github::agent();
            let mut cache = Cache {
                launcher_version: env!("CARGO_PKG_VERSION").to_string(),
                fetched_at: store::now_secs(),
                ..Cache::default()
            };
            let mut errors = Vec::new();
            let mut owners: Vec<&str> = CATALOG
                .iter()
                .filter_map(|e| e.repo.split('/').next())
                .collect();
            owners.dedup();
            let mut listed = HashMap::new();
            for owner in owners {
                match github::fetch_owner_repos(&agent, owner) {
                    Ok(repos) => listed.extend(repos),
                    Err(e) => errors.push(e),
                }
            }
            for entry in CATALOG {
                let Some(mut info) = listed.get(&entry.repo.to_lowercase()).cloned() else {
                    continue;
                };
                if entry.native().is_some() {
                    // After an error (usually the rate limit) stop asking, and leave this
                    // repo out so the merge in `pump` keeps its cached release.
                    if !errors.is_empty() {
                        continue;
                    }
                    match github::fetch_release(&agent, entry.repo) {
                        Ok(release) => info.release = release,
                        Err(e) => {
                            errors.push(e);
                            continue;
                        }
                    }
                }
                cache.repos.insert(entry.repo.to_string(), info);
            }
            if check_self && errors.is_empty() {
                if let Err(e) = self_update::fetch_into(&agent, &listed, &mut cache) {
                    errors.push(e);
                }
            }
            if let Ok(mut s) = slot.lock() {
                *s = Some(RefreshResult {
                    cache,
                    errors,
                });
            }
            agg_gui::animation::signal_async_state_change();
        });
        self.changed();
    }

    pub fn is_refreshing(&self) -> bool {
        self.0.refresh.borrow().is_some()
    }

    /// Collect finished background work. Call once per frame.
    pub fn pump(&self) {
        let mut any = false;
        let finished = self
            .0
            .refresh
            .borrow()
            .as_ref()
            .and_then(|slot| slot.lock().ok().and_then(|mut s| s.take()));
        if let Some(result) = finished {
            *self.0.refresh.borrow_mut() = None;
            {
                let mut cache = self.0.cache.borrow_mut();
                // Keep what we knew about repos this refresh could not reach.
                let mut merged = result.cache;
                for (repo, info) in cache.repos.iter() {
                    merged.repos.entry(repo.clone()).or_insert_with(|| info.clone());
                }
                if !result.errors.is_empty() {
                    merged.fetched_at = cache.fetched_at;
                    merged.launcher_version.clone_from(&cache.launcher_version);
                }
                *cache = merged;
                let _ = cache.save(&self.0.paths);
                let launcher = cache.repos.get(self_update::REPO);
                self.0
                    .self_update
                    .set_release(launcher.and_then(|i| i.release.as_ref()));
            }
            match result.errors.first() {
                Some(e) => self.set_notice(format!("Couldn't refresh from GitHub: {e}")),
                None => *self.0.notice.borrow_mut() = None,
            }
            any = true;
        }

        any |= self.0.self_update.pump();

        let done: Vec<(String, Result<Installed, String>)> = self
            .0
            .jobs
            .borrow()
            .iter()
            .filter_map(|(id, job)| job.snapshot().outcome.map(|o| (id.clone(), o)))
            .collect();
        for (id, outcome) in done {
            self.0.jobs.borrow_mut().remove(&id);
            match outcome {
                Ok(installed) => {
                    self.0.errors.borrow_mut().remove(&id);
                    self.0.settings.borrow_mut().installed.insert(id, installed);
                    self.save_settings();
                }
                Err(e) => {
                    self.0.errors.borrow_mut().insert(id, e);
                }
            }
            any = true;
        }

        let exited: Vec<String> = self
            .0
            .running
            .borrow_mut()
            .iter_mut()
            .filter_map(|(id, child)| (!matches!(child.try_wait(), Ok(None))).then(|| id.clone()))
            .collect();
        for id in exited {
            self.0.running.borrow_mut().remove(&id);
            any = true;
        }
        if !self.0.running.borrow().is_empty() {
            // Notice an app closing without polling every frame.
            agg_gui::animation::request_draw_after(std::time::Duration::from_secs(1));
        }
        if any {
            self.changed();
        }
    }

    // ------------------------------------------------------------------ queries

    pub fn repo_info(&self, entry: &AppEntry) -> Option<RepoInfo> {
        self.0.cache.borrow().repos.get(entry.repo).cloned()
    }

    pub fn installed(&self, id: &str) -> Option<Installed> {
        self.0.settings.borrow().installed.get(id).cloned()
    }

    pub fn job(&self, id: &str) -> Option<Job> {
        self.0.jobs.borrow().get(id).cloned()
    }

    pub fn error(&self, id: &str) -> Option<String> {
        self.0.errors.borrow().get(id).cloned()
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.0.running.borrow().contains_key(id)
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.0.settings.borrow().hidden.contains(id)
    }

    pub fn shown(&self) -> &Shown<AppEntry> {
        &self.0.shown
    }

    pub fn notice(&self) -> Option<String> {
        self.0.notice.borrow().clone()
    }

    pub fn set_notice(&self, text: String) {
        *self.0.notice.borrow_mut() = Some(text);
        self.changed();
    }

    /// Whether an installed app's latest release is another one with a download for this
    /// system. That includes a copy an older launcher built from source: it has no tag.
    pub fn update_for(&self, entry: &AppEntry, installed: &Installed) -> bool {
        let info = self.repo_info(entry);
        let tag = info.as_ref().and_then(|i| i.release.as_ref()).map(|r| &r.tag);
        install::has_download(info.as_ref()) && tag != Some(&installed.revision)
    }

    pub fn status(&self, entry: &AppEntry) -> CardStatus {
        if let Some(job) = self.job(entry.id) {
            return CardStatus::Working(job.snapshot());
        }
        if matches!(entry.delivery, Delivery::Web) {
            return CardStatus::WebOnly;
        }
        if !entry.supports(Os::current()) {
            return CardStatus::Unsupported;
        }
        match self.installed(entry.id) {
            Some(installed) => CardStatus::Installed {
                update: self.update_for(entry, &installed),
            },
            None => {
                let download = install::has_download(self.repo_info(entry).as_ref());
                if !download && self.is_refreshing() {
                    CardStatus::Checking
                } else {
                    CardStatus::NotInstalled { download }
                }
            }
        }
    }

    /// Ids of installed apps with an update waiting.
    pub fn pending_updates(&self) -> Vec<&'static AppEntry> {
        CATALOG
            .iter()
            .filter(|e| self.job(e.id).is_none())
            .filter(|e| {
                self.installed(e.id)
                    .is_some_and(|i| self.update_for(e, &i))
            })
            .collect()
    }

    pub fn hidden_count(&self) -> usize {
        let section = self.section();
        let settings = self.0.settings.borrow();
        CATALOG
            .iter()
            .filter(|e| e.section.tab() == section && settings.hidden.contains(e.id))
            .count()
    }

    /// The entries the grid shows, in order.
    pub fn visible_entries(&self) -> Vec<&'static AppEntry> {
        let section = self.section();
        let settings = self.0.settings.borrow();
        let cache = self.0.cache.borrow();
        let mut entries = launcher_kit::visible(
            CATALOG.iter().filter(|e| {
                e.section.tab() == section && self.show_hidden() == settings.hidden.contains(e.id)
            }),
            &self.0.search.borrow(),
            settings.sort,
            |e| [e.name, e.tagline, e.description, e.repo],
            |e| match settings.installed.get(e.id) {
                Some(i) if self.update_for(e, i) => 0,
                Some(_) => 1,
                None => 2,
            },
            |e| cache.repos.get(e.repo).and_then(|i| i.pushed_at.clone()).unwrap_or_default(),
        );
        if self.grouped() {
            entries.sort_by_key(|e| e.section);
        }
        entries
    }

    /// Whether apps and games are listed under their own headings. "Updates first" is one list,
    /// so that every update is at its top.
    pub fn grouped(&self) -> bool {
        self.section() == Section::Apps && self.sort() != SortMode::InstalledFirst
    }

    /// Changes whenever the set or order of cards changes.
    pub fn grid_version(&self) -> u64 {
        let mut h = DefaultHasher::new();
        let settings = self.0.settings.borrow();
        (self.section() == Section::Apps).hash(&mut h);
        self.0.search.borrow().hash(&mut h);
        self.0.show_hidden.get().hash(&mut h);
        settings.hidden.hash(&mut h);
        (settings.sort as u8).hash(&mut h);
        settings.list_view.hash(&mut h);
        // Updates come first, so the order follows them.
        let updates = self.pending_updates().into_iter().map(|e| e.id);
        updates.collect::<Vec<_>>().hash(&mut h);
        settings.installed.keys().collect::<Vec<_>>().hash(&mut h);
        self.0.cache.borrow().fetched_at.hash(&mut h);
        h.finish()
    }

    /// Changes whenever anything one card shows (other than live progress) changes.
    pub fn card_version(&self, entry: &AppEntry) -> u64 {
        let mut h = DefaultHasher::new();
        let status = self.status(entry);
        std::mem::discriminant(&status).hash(&mut h);
        if let CardStatus::Installed { update } = &status {
            update.hash(&mut h);
        }
        if let CardStatus::NotInstalled { download } = &status {
            download.hash(&mut h);
        }
        self.installed(entry.id).map(|i| i.revision).hash(&mut h);
        self.error(entry.id).hash(&mut h);
        self.is_running(entry.id).hash(&mut h);
        self.is_hidden(entry.id).hash(&mut h);
        let info = self.repo_info(entry);
        let release = info.as_ref().and_then(|i| i.release.as_ref());
        release.map(|r| &r.tag).hash(&mut h);
        info.as_ref().map(|i| &i.pushed_at).hash(&mut h);
        h.finish()
    }

    pub fn section(&self) -> Section {
        self.0.section.get()
    }

    pub fn sort(&self) -> SortMode {
        self.0.settings.borrow().sort
    }

    pub fn list_view(&self) -> bool {
        self.0.settings.borrow().list_view
    }

    pub fn show_hidden(&self) -> bool {
        self.0.show_hidden.get()
    }

    // ------------------------------------------------------------------ actions

    pub fn set_section(&self, section: Section) {
        self.0.section.set(section.tab());
        self.0.show_hidden.set(false);
        self.changed();
    }

    pub fn set_search(&self, text: &str) {
        if *self.0.search.borrow() != text {
            *self.0.search.borrow_mut() = text.to_string();
            self.changed();
        }
    }

    pub fn set_sort(&self, sort: SortMode) {
        self.0.settings.borrow_mut().sort = sort;
        self.save_settings();
        self.changed();
    }

    pub fn set_list_view(&self, list: bool) {
        self.0.settings.borrow_mut().list_view = list;
        self.save_settings();
        self.changed();
    }

    pub fn toggle_show_hidden(&self) {
        self.0.show_hidden.set(!self.0.show_hidden.get());
        self.changed();
    }

    pub fn set_hidden(&self, id: &str, hidden: bool) {
        {
            let mut settings = self.0.settings.borrow_mut();
            if hidden {
                settings.hidden.insert(id.to_string());
            } else {
                settings.hidden.remove(id);
            }
        }
        self.save_settings();
        self.changed();
    }

    /// Install `id`, or update it, from its latest release.
    pub fn install(&self, id: &str) {
        let Some(entry) = catalog::find(id) else {
            return;
        };
        if self.job(id).is_some() {
            return;
        }
        if self.is_running(id) {
            self.0
                .errors
                .borrow_mut()
                .insert(id.to_string(), format!("Close {} before updating it", entry.name));
            self.changed();
            return;
        }
        self.0.errors.borrow_mut().remove(id);
        let job = install::start(&self.0.paths, entry, self.repo_info(entry));
        self.0.jobs.borrow_mut().insert(id.to_string(), job);
        self.changed();
    }

    pub fn update_all(&self) {
        for entry in self.pending_updates() {
            self.install(entry.id);
        }
    }

    pub fn cancel(&self, id: &str) {
        if let Some(job) = self.job(id) {
            job.cancel();
        }
    }

    /// Start an installed app.
    pub fn open(&self, id: &str) {
        let Some(installed) = self.installed(id) else {
            return;
        };
        let program = store::program_path(&self.0.paths, id, &installed);
        match install::launch(&program) {
            Ok(child) => {
                self.0.errors.borrow_mut().remove(id);
                if let Some(child) = child {
                    self.0.running.borrow_mut().insert(id.to_string(), child);
                }
            }
            Err(e) => {
                self.0.errors.borrow_mut().insert(id.to_string(), e);
            }
        }
        self.changed();
    }

    pub fn uninstall(&self, id: &str) {
        if self.is_running(id) {
            self.0
                .errors
                .borrow_mut()
                .insert(id.to_string(), "Close the app before uninstalling it".to_string());
            self.changed();
            return;
        }
        match store::remove_dir_if_present(&self.0.paths.app_dir(id)) {
            Ok(()) => {
                self.0.settings.borrow_mut().installed.remove(id);
                self.0.errors.borrow_mut().remove(id);
                self.save_settings();
            }
            Err(e) => {
                self.0
                    .errors
                    .borrow_mut()
                    .insert(id.to_string(), format!("Could not uninstall: {e}"));
            }
        }
        self.changed();
    }

    /// Show the install folder in the file manager.
    pub fn reveal(&self, id: &str) {
        if let Some(installed) = self.installed(id) {
            let program = store::program_path(&self.0.paths, id, &installed);
            if let Err(e) = opener::reveal(&program) {
                self.set_notice(format!("Could not open the folder: {e}"));
            }
        }
    }

    pub fn open_url(&self, url: &str) {
        if let Err(e) = opener::open_browser(url) {
            self.set_notice(format!("Could not open {url}: {e}"));
        }
    }

    pub fn self_update(&self) -> &SelfUpdate {
        &self.0.self_update
    }

    /// Update the launcher itself. Not while apps install: the launcher closes when it hands
    /// over, which would stop them.
    pub fn update_launcher(&self) {
        if self.0.jobs.borrow().is_empty() {
            self.0.self_update.start(self.0.paths.downloads_dir());
        } else {
            self.0
                .self_update
                .fail("Finish or cancel the running installs first".to_string());
        }
        self.changed();
    }

    pub fn dismiss_launcher_update(&self) {
        self.0.self_update.dismiss();
        self.changed();
    }

    /// Stop every install (window closing).
    pub fn cancel_all(&self) {
        for job in self.0.jobs.borrow().values() {
            job.cancel();
        }
    }
}
