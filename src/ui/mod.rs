//! The public catalog on launcher-kit's window: how each app stands, what can be done with it,
//! and its details. The kit draws the cards, the list and the details window.
pub mod banner;
#[cfg(test)]
mod tests;
pub use launcher_kit::{build_root, grid, kit};

use crate::{
    catalog::{AppEntry, Section},
    install::{release::pick_asset, Method},
    platform::Os,
    state::{CardStatus, LauncherState},
    store::{program_path, InstallSource, SortMode},
    Fonts,
};
use agg_gui::widgets::{FlexRow, Rebuilder};
use agg_gui::Widget;
use kit::{primary_button, quiet_button};
use launcher_kit::{
    card::{Action, Look, Tone},
    details::{Details, Notice, Part, Shown},
};
use std::{rc::Rc, sync::Arc};

impl LauncherState {
    fn act(&self, label: impl Into<String>, run: impl Fn(&LauncherState) + 'static) -> Action {
        let s = self.clone();
        Action::new(label, move || run(&s))
    }
    fn main_act(&self, label: impl Into<String>, run: impl Fn(&LauncherState) + 'static) -> Action {
        let s = self.clone();
        Action::main(label, move || run(&s))
    }
    fn link(&self, label: &str, url: impl Into<String>) -> Action {
        let url = url.into();
        self.act(label, move |s| s.open_url(&url))
    }
    /// The latest release's version, when there is a release.
    fn latest(&self, e: &AppEntry) -> Option<String> {
        let release = self.repo_info(e)?.release?;
        Some(release.version().to_owned())
    }

    fn state_text(&self, e: &AppEntry, status: &CardStatus) -> (String, Tone) {
        if self.pending_setup(e.id).is_some() {
            return ("Needs build tools. See Details.".into(), Tone::Offer);
        }
        if self.error(e.id).is_some() && !matches!(status, CardStatus::Working(_)) {
            return ("That didn't work. Details says why.".into(), Tone::Problem);
        }
        let installed = self.installed(e.id);
        let text = match (status, &installed) {
            (CardStatus::Installed { update: Some(_) }, Some(i)) => {
                let text = match self.latest(e) {
                    Some(l) if l != i.version => {
                        format!("Update ready · {}", kit::from_to(&i.version, &l))
                    }
                    _ => format!("Update ready · {} has new commits", i.version),
                };
                return (text, Tone::Offer);
            }
            (CardStatus::Working(_), Some(_)) => return ("Updating".into(), Tone::Offer),
            (CardStatus::Working(_), None) => return ("Installing".into(), Tone::Offer),
            (CardStatus::Installed { .. }, Some(i)) if self.is_running(e.id) => {
                format!("Running · {}", i.version)
            }
            (CardStatus::Installed { .. }, Some(i)) => format!("Installed · {}", i.version),
            (CardStatus::NotInstalled { method }, _) => match (method, self.latest(e)) {
                (Method::Source, _) => "Not installed · builds from source".into(),
                (_, Some(l)) => format!("Not installed · {l}"),
                (_, None) => "Not installed".into(),
            },
            (CardStatus::Unsupported, _) => {
                let platforms = e.native().map(|b| b.platforms).unwrap_or(&[]);
                let names: Vec<&str> = platforms.iter().map(|p| p.label()).collect();
                format!("{} only", names.join(" and "))
            }
            (CardStatus::WebOnly, _) if e.demo_url.is_some() => "Runs in your browser".into(),
            (CardStatus::WebOnly, _) => "Source code".into(),
            _ => "Checking for downloads…".into(),
        };
        (text, Tone::Plain)
    }

    fn actions(&self, e: &'static AppEntry, status: &CardStatus) -> Vec<Action> {
        let id = e.id;
        let demo = |label| e.demo_url.map(|url| self.link(label, url));
        match status {
            CardStatus::Checking => vec![],
            CardStatus::Working(_) => vec![self.act("Cancel", move |s| s.cancel(id))],
            CardStatus::NotInstalled { method } => {
                let method = *method;
                let label = match method {
                    Method::Release => "Install",
                    Method::Source => "Build and install",
                };
                let install = self.main_act(label, move |s| s.install(id, method));
                demo("Try in browser")
                    .into_iter()
                    .chain([install])
                    .collect()
            }
            CardStatus::Installed { update } => {
                let mut actions = vec![self.act("Open", move |s| s.open(id))];
                if let Some(method) = *update {
                    let version = self.latest(e).filter(|_| method == Method::Release);
                    let label = version.map_or("Update".into(), |v| format!("Update to {v}"));
                    actions.push(self.main_act(label, move |s| s.install(id, method)));
                }
                actions
            }
            CardStatus::WebOnly => {
                let source = || self.link("View source", e.github_url());
                vec![demo("Open in browser").unwrap_or_else(source)]
            }
            CardStatus::Unsupported => demo("Open in browser").into_iter().collect(),
        }
    }

    /// What needs the user's attention about `e`: a question, or why something failed.
    fn notice_for(&self, e: &AppEntry) -> Option<Notice> {
        let id = e.id;
        if let Some(setup) = self.pending_setup(id) {
            let steps = setup.iter().map(|step| step.describe());
            return Some(Notice {
                title: format!("Building {} needs some tools first", e.name),
                text: steps.collect::<Vec<_>>().join("\n"),
                tone: Tone::Offer,
                actions: vec![
                    self.main_act("Install tools and build", move |s| s.confirm_setup(id)),
                    self.act("Not now", move |s| s.decline_setup(id)),
                ],
            });
        }
        Some(Notice {
            title: "That didn't work".into(),
            text: self.error(id)?,
            tone: Tone::Problem,
            actions: vec![],
        })
    }

    fn tools(&self, e: &'static AppEntry) -> Vec<Action> {
        let id = e.id;
        let mut tools = vec![];
        // Nothing to change under a running install.
        if self.job(id).is_none() {
            if let Some(installed) = self.installed(id) {
                tools.push(self.act("Show in folder", move |s| s.reveal(id)));
                if installed.source == InstallSource::Release && e.native().is_some() {
                    tools.push(self.act("Build from source", move |s| {
                        s.install(id, Method::Source);
                    }));
                }
                tools.push(self.act("Uninstall", move |s| s.uninstall(id)));
            }
            if self.has_build_cache(e) {
                tools.push(self.act("Clear build cache", move |s| s.clear_build_cache(id)));
            }
        }
        let hidden = self.is_hidden(id);
        let label = if hidden {
            "Stop hiding"
        } else {
            "Hide from the list"
        };
        tools.push(self.act(label, move |s| s.set_hidden(id, !hidden)));
        tools
    }
}

impl launcher_kit::Catalog for LauncherState {
    type Entry = AppEntry;
    fn brand(&self) -> (&'static str, char) {
        ("Rust Apps", crate::fonts::fa::ROCKET)
    }
    fn fonts(&self) -> &Fonts {
        self.fonts()
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Apps", "Libraries"]
    }
    fn section_index(&self) -> usize {
        usize::from(self.section() == Section::Libraries)
    }
    fn select_section(&self, index: usize) {
        self.set_section(if index == 0 {
            Section::Apps
        } else {
            Section::Libraries
        })
    }
    fn refresh(&self) {
        self.refresh()
    }
    fn set_search(&self, text: &str) {
        self.set_search(text)
    }
    fn sort(&self) -> SortMode {
        self.sort()
    }
    fn set_sort(&self, sort: SortMode) {
        self.set_sort(sort)
    }
    fn list_view(&self) -> bool {
        self.list_view()
    }
    fn set_list_view(&self, list: bool) {
        self.set_list_view(list)
    }
    fn grid_version(&self) -> u64 {
        self.grid_version()
    }
    fn visible_entries(&self) -> Vec<&'static AppEntry> {
        self.visible_entries()
    }
    fn group(&self, e: &'static AppEntry) -> &'static str {
        if self.grouped() {
            e.section.label()
        } else {
            ""
        }
    }
    fn entry_version(&self, e: &'static AppEntry) -> u64 {
        self.card_version(e)
    }
    fn look(&self, e: &'static AppEntry) -> Look {
        let status = self.status(e);
        let (state, tone) = self.state_text(e, &status);
        let s = self.clone();
        Look {
            identity: e.identity(),
            picture: None,
            state,
            tone,
            live: matches!(status, CardStatus::Working(_)).then(|| {
                Rc::new(move || {
                    let job = s.job(e.id)?.snapshot();
                    Some((job.phase, job.fraction))
                }) as _
            }),
            actions: self.actions(e, &status),
            note: match status {
                CardStatus::Unsupported => {
                    format!("Not available on {} yet", Os::current().label())
                }
                _ => String::new(),
            },
        }
    }
    fn details(&self, e: &'static AppEntry) -> Details {
        let info = self.repo_info(e);
        let mut facts = vec![];
        let runs_here = e.supports(Os::current());
        let installed = self.installed(e.id);
        if runs_here {
            let version = installed.as_ref().map(|i| i.version.clone());
            facts.push(("Installed", version.unwrap_or("No".into())));
        }
        if let Some(i) = &installed {
            let from = match i.source {
                InstallSource::Release => "A release",
                InstallSource::Source => "Source code",
            };
            facts.push(("Installed from", from.into()));
        }
        facts.extend(self.latest(e).map(|l| ("Latest", l)));
        let pushed = info.as_ref().and_then(|i| i.pushed_at.as_deref());
        facts.extend(
            pushed
                .and_then(kit::pretty_date)
                .map(|d| ("Last change", d)),
        );
        let release = info.as_ref().and_then(|i| i.release.as_ref());
        if let Some(asset) = release
            .and_then(pick_asset)
            .filter(|a| runs_here && a.size > 0)
        {
            let size = format!("{} MB", (asset.size as f64 / 1e6).ceil());
            facts.push(("Download", size));
        }
        if let Some(i) = &installed {
            let program = program_path(self.paths(), e.id, i);
            facts.extend(
                program
                    .parent()
                    .map(|f| ("Folder", f.display().to_string())),
            );
        }
        let owner = e.repo.split('/').next().unwrap_or_default();
        let demo = e.demo_url.map(|url| self.link("Web demo", url));
        Details {
            headline: e.tagline.into(),
            by: format!("{owner} on GitHub"),
            notice: self.notice_for(e),
            parts: vec![Part::text("About", e.description)],
            facts_title: (!runs_here).then_some("At a glance"),
            facts,
            tools: self.tools(e),
            links: demo
                .into_iter()
                .chain([self.link("Source code", e.github_url())])
                .collect(),
        }
    }
    fn shown(&self) -> &Shown<AppEntry> {
        self.shown()
    }
    fn summary(&self) -> String {
        let n = self.pending_updates().len();
        if self.show_hidden() {
            "Hidden from the list".into()
        } else if self.is_refreshing() {
            "Checking for updates…".into()
        } else if n == 1 {
            "1 update ready".into()
        } else if n > 1 {
            format!("{n} updates ready")
        } else {
            String::new()
        }
    }
    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }
    fn banner(&self) -> Box<dyn Widget> {
        banner::banner(self)
    }
    fn empty_message(&self) -> &'static str {
        if self.show_hidden() {
            "No hidden apps here"
        } else {
            "Nothing matches the search"
        }
    }
    fn status_line(&self) -> String {
        if self.is_refreshing() {
            "Checking GitHub for updates…".into()
        } else {
            self.notice()
                .unwrap_or_else(|| format!("Apps install to {}", self.paths().root.display()))
        }
    }
    fn section_actions(&self) -> Box<dyn Widget> {
        let hidden = {
            let s = self.clone();
            let v = self.clone();
            Rebuilder::new(
                move || {
                    (v.hidden_count() as u64) << 2
                        | (v.show_hidden() as u64) << 1
                        | (v.section() == Section::Apps) as u64
                },
                move || {
                    let font = Arc::clone(&s.fonts().ui);
                    let count = s.hidden_count();
                    let st = s.clone();
                    let label = if s.show_hidden() {
                        "Back to list".to_string()
                    } else {
                        format!("Hidden {count}")
                    };
                    let button = quiet_button(&label, &font);
                    if count == 0 && !s.show_hidden() {
                        return nothing();
                    }
                    Box::new(button.on_click(move || st.toggle_show_hidden()))
                },
            )
        };

        Box::new(hidden)
    }
    fn batch_actions(&self) -> Box<dyn Widget> {
        let update_all = {
            let s = self.clone();
            let v = self.clone();
            Rebuilder::new(
                move || v.pending_updates().len() as u64,
                move || {
                    let n = s.pending_updates().len();
                    if n == 0 {
                        return nothing();
                    }
                    let font = Arc::clone(&s.fonts().ui);
                    let label = if n == 1 {
                        "Update 1 app".to_string()
                    } else {
                        format!("Update {n} apps")
                    };
                    let st = s.clone();
                    Box::new(
                        primary_button(&label, &font)
                            .with_min_size(agg_gui::Size::new(120.0, kit::SMALL_BUTTON_H))
                            .on_click(move || st.update_all()),
                    )
                },
            )
        };

        Box::new(update_all)
    }
}

/// An empty, zero-size slot for a `Rebuilder` with nothing to show.
fn nothing() -> Box<dyn Widget> {
    Box::new(FlexRow::new().with_fit_width(true))
}
