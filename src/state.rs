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
use crate::install::toolchain::{self, Setup};
use crate::install::{self, Job, JobStatus, Method};
use crate::platform::Os;
use crate::self_update::{self, SelfUpdate};
use crate::store::{self, InstallSource, Installed, Paths, Settings, SortMode};

/// What a finished background refresh brings back.
struct RefreshResult {
    cache: Cache,
    /// Newest commit of each source-installed app's default branch, by app id.
    heads: HashMap<String, String>,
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
    NotInstalled { method: Method },
    Working(JobStatus),
    Installed { update: Option<Method> },
}

struct Inner {
    paths: Paths,
    fonts: Fonts,
    settings: RefCell<Settings>,
    cache: RefCell<Cache>,
    heads: RefCell<HashMap<String, String>>,
    jobs: RefCell<HashMap<String, Job>>,
    errors: RefCell<HashMap<String, String>>,
    /// Build tools a source install asked to set up, waiting for the user's yes, by app id.
    pending_setup: RefCell<HashMap<String, Vec<Setup>>>,
    running: RefCell<HashMap<String, Child>>,
    refresh: RefCell<Option<Arc<Mutex<Option<RefreshResult>>>>>,
    notice: RefCell<Option<String>>,
    section: Cell<Section>,
    search: RefCell<String>,
    show_hidden: Cell<bool>,
    expanded: RefCell<Option<String>>,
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
            heads: RefCell::new(HashMap::new()),
            jobs: RefCell::new(HashMap::new()),
            errors: RefCell::new(HashMap::new()),
            pending_setup: RefCell::new(HashMap::new()),
            running: RefCell::new(HashMap::new()),
            refresh: RefCell::new(None),
            notice: RefCell::new(None),
            section: Cell::new(Section::Apps),
            search: RefCell::new(String::new()),
            show_hidden: Cell::new(false),
            expanded: RefCell::new(None),
            generation: Cell::new(1),
            self_update,
        }));
        // A cache written before the launcher checked its own release lacks it: refresh.
        let check_self = state.0.self_update.enabled() && launcher_release.is_none();
        if online && (stale || check_self || state.has_source_installs()) {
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

    fn has_source_installs(&self) -> bool {
        self.0
            .settings
            .borrow()
            .installed
            .values()
            .any(|i| i.source == InstallSource::Source)
    }

    /// Re-read every repository from GitHub in the background.
    pub fn refresh(&self) {
        if self.is_refreshing() {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        *self.0.refresh.borrow_mut() = Some(Arc::clone(&slot));
        let source_installs: Vec<(String, String)> = self
            .0
            .settings
            .borrow()
            .installed
            .iter()
            .filter(|(_, i)| i.source == InstallSource::Source)
            .filter_map(|(id, _)| catalog::find(id).map(|e| (id.clone(), e.repo.to_string())))
            .collect();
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
            let mut heads = HashMap::new();
            for (id, repo) in source_installs {
                let branch = cache.repos.get(&repo).and_then(|i| i.default_branch.clone());
                if let Some(head) = github::remote_head(&repo, branch.as_deref()) {
                    heads.insert(id, head);
                }
            }
            if let Ok(mut s) = slot.lock() {
                *s = Some(RefreshResult {
                    cache,
                    heads,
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
            self.0.heads.borrow_mut().extend(result.heads);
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
                    if installed.source == InstallSource::Source {
                        self.0.heads.borrow_mut().insert(id.clone(), installed.revision.clone());
                    }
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

    /// The build tools `id`'s source install would set up, while it waits for the user.
    pub fn pending_setup(&self, id: &str) -> Option<Vec<Setup>> {
        self.0.pending_setup.borrow().get(id).cloned()
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.0.running.borrow().contains_key(id)
    }

    pub fn is_hidden(&self, id: &str) -> bool {
        self.0.settings.borrow().hidden.contains(id)
    }

    pub fn is_expanded(&self, id: &str) -> bool {
        self.0.expanded.borrow().as_deref() == Some(id)
    }

    pub fn notice(&self) -> Option<String> {
        self.0.notice.borrow().clone()
    }

    pub fn set_notice(&self, text: String) {
        *self.0.notice.borrow_mut() = Some(text);
        self.changed();
    }

    /// Which update, if any, an installed app has waiting.
    pub fn update_for(&self, entry: &AppEntry, installed: &Installed) -> Option<Method> {
        let info = self.repo_info(entry);
        let method = install::preferred_method(info.as_ref());
        match (installed.source, method) {
            (_, Method::Release) => {
                let tag = info.and_then(|i| i.release).map(|r| r.tag)?;
                (tag != installed.revision).then_some(Method::Release)
            }
            (InstallSource::Source, Method::Source) => {
                let head = self.0.heads.borrow().get(entry.id).cloned()?;
                (head != installed.revision).then_some(Method::Source)
            }
            // Installed from a release that has since lost this platform's asset: keep it.
            (InstallSource::Release, Method::Source) => None,
        }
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
                let method = install::preferred_method(self.repo_info(entry).as_ref());
                if method == Method::Source && self.is_refreshing() {
                    CardStatus::Checking
                } else {
                    CardStatus::NotInstalled { method }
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
                    .is_some_and(|i| self.update_for(e, &i).is_some())
            })
            .collect()
    }

    pub fn hidden_count(&self) -> usize {
        let section = self.section();
        let settings = self.0.settings.borrow();
        CATALOG
            .iter()
            .filter(|e| e.section == section && settings.hidden.contains(e.id))
            .count()
    }

    /// The entries the grid shows, in order.
    pub fn visible_entries(&self) -> Vec<&'static AppEntry> {
        let section = self.section();
        let search = self.0.search.borrow().trim().to_lowercase();
        let show_hidden = self.0.show_hidden.get();
        let settings = self.0.settings.borrow();
        let cache = self.0.cache.borrow();
        let mut list: Vec<&'static AppEntry> = CATALOG
            .iter()
            .filter(|e| e.section == section)
            .filter(|e| show_hidden == settings.hidden.contains(e.id))
            .filter(|e| {
                search.is_empty()
                    || [e.name, e.tagline, e.description, e.repo]
                        .iter()
                        .any(|t| t.to_lowercase().contains(&search))
            })
            .collect();
        let pushed = |e: &AppEntry| {
            cache
                .repos
                .get(e.repo)
                .and_then(|i| i.pushed_at.clone())
                .unwrap_or_default()
        };
        match settings.sort {
            SortMode::RecentlyUpdated => list.sort_by_key(|e| std::cmp::Reverse(pushed(e))),
            SortMode::Name => list.sort_by_key(|e| e.name.to_lowercase()),
            SortMode::InstalledFirst => {
                list.sort_by_key(|e| (!settings.installed.contains_key(e.id), e.name.to_lowercase()))
            }
        }
        list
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
        // A list row grows when its "…" actions open, or while it asks to set up build tools.
        if settings.list_view {
            self.0.expanded.borrow().hash(&mut h);
            let mut asking: Vec<(String, usize)> = self
                .0
                .pending_setup
                .borrow()
                .iter()
                .map(|(id, steps)| (id.clone(), steps.len()))
                .collect();
            asking.sort();
            asking.hash(&mut h);
        }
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
            update.map(|m| m == Method::Release).hash(&mut h);
        }
        if let CardStatus::NotInstalled { method } = &status {
            (*method == Method::Release).hash(&mut h);
        }
        self.installed(entry.id).map(|i| i.revision).hash(&mut h);
        self.error(entry.id).hash(&mut h);
        self.pending_setup(entry.id).hash(&mut h);
        self.is_running(entry.id).hash(&mut h);
        self.is_expanded(entry.id).hash(&mut h);
        self.is_hidden(entry.id).hash(&mut h);
        self.repo_info(entry).map(|i| i.pushed_at).hash(&mut h);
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
        self.0.section.set(section);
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

    pub fn toggle_expanded(&self, id: &str) {
        let mut expanded = self.0.expanded.borrow_mut();
        *expanded = if expanded.as_deref() == Some(id) {
            None
        } else {
            Some(id.to_string())
        };
        drop(expanded);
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
        *self.0.expanded.borrow_mut() = None;
        self.save_settings();
        self.changed();
    }

    /// Install or update `id` by `method`. A source build on a machine without the tools it
    /// needs asks first: the card shows what would be installed until the user answers
    /// ([`confirm_setup`](Self::confirm_setup) or [`decline_setup`](Self::decline_setup)).
    pub fn install(&self, id: &str, method: Method) {
        if method == Method::Source {
            match toolchain::missing() {
                Err(e) => {
                    self.0.errors.borrow_mut().insert(id.to_string(), e);
                    self.changed();
                    return;
                }
                Ok(setup) if !setup.is_empty() => {
                    self.0.errors.borrow_mut().remove(id);
                    self.0.pending_setup.borrow_mut().insert(id.to_string(), setup);
                    *self.0.expanded.borrow_mut() = None;
                    self.changed();
                    return;
                }
                Ok(_) => {}
            }
        }
        self.start_job(id, method, Vec::new());
    }

    /// The user agreed to set up the build tools: install them, then build `id`.
    pub fn confirm_setup(&self, id: &str) {
        let setup = self.0.pending_setup.borrow_mut().remove(id);
        if let Some(setup) = setup {
            self.start_job(id, Method::Source, setup);
        }
    }

    pub fn decline_setup(&self, id: &str) {
        self.0.pending_setup.borrow_mut().remove(id);
        self.changed();
    }

    fn start_job(&self, id: &str, method: Method, setup: Vec<Setup>) {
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
        *self.0.expanded.borrow_mut() = None;
        let job = install::start(&self.0.paths, entry, self.repo_info(entry), method, setup);
        self.0.jobs.borrow_mut().insert(id.to_string(), job);
        self.changed();
    }

    pub fn update_all(&self) {
        for entry in self.pending_updates() {
            if let Some(installed) = self.installed(entry.id) {
                if let Some(method) = self.update_for(entry, &installed) {
                    self.install(entry.id, method);
                }
            }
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
        *self.0.expanded.borrow_mut() = None;
        self.changed();
    }

    pub fn clear_build_cache(&self, id: &str) {
        if let Some(entry) = catalog::find(id) {
            match install::source::clear_build_cache(&self.0.paths, entry) {
                Ok(()) => self.set_notice(format!("Removed the {} build cache", entry.name)),
                Err(e) => self.set_notice(format!("Could not remove the build cache: {e}")),
            }
        }
    }

    pub fn has_build_cache(&self, entry: &AppEntry) -> bool {
        self.0.paths.checkout_dir(entry.repo).exists()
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
