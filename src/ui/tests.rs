//! What each app's card and details say and offer, without a window.
use super::*;
use crate::catalog::CATALOG;
use crate::store::{Installed, Paths, Settings};
use agg_gui::Size;
use launcher_kit::Catalog;
use std::path::PathBuf;

/// A launcher whose saved settings and GitHub cache are `settings` and `repos`.
fn launcher(name: &str, settings: Settings, repos: serde_json::Value) -> LauncherState {
    let root = std::env::temp_dir().join(format!("rust-apps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let paths = Paths { root };
    settings.save(&paths).unwrap();
    let mut cache = crate::github::Cache::default();
    for (repo, json) in repos.as_object().unwrap() {
        let mut info = crate::github::parse_repo(json);
        info.release = crate::github::parse_release(&json["release"]);
        cache.repos.insert(repo.clone(), info);
    }
    cache.save(&paths).unwrap();
    let fonts = launcher_kit::fonts::install_theme_and_fonts(1.0).unwrap();
    LauncherState::new(paths, fonts, false)
}

fn copy(id: &str, version: &str) -> Settings {
    let mut settings = Settings::default();
    let installed = Installed {
        version: version.into(),
        source: InstallSource::Release,
        program: PathBuf::from("app.exe"),
        folder: version.into(),
        revision: format!("v{version}"),
        installed_at: 0,
    };
    settings.installed.insert(id.into(), installed);
    settings
}

/// A repository whose release `tag` has a download for this system.
fn released(tag: &str) -> serde_json::Value {
    let os = match Os::current() {
        Os::Windows => "windows-x64.zip",
        Os::MacOs => "macos-universal.zip",
        Os::Linux => "linux-x64.tar.gz",
    };
    serde_json::json!({
        "full_name": "x/y", "pushed_at": "2026-12-01T10:00:00Z", "default_branch": "main",
        "release": {"tag_name": tag, "assets": [
            {"name": format!("app-{os}"), "browser_download_url": "https://github.com/x", "size": 12_300_000}
        ]}
    })
}

/// The first app that runs here and has a web demo.
fn sample() -> &'static AppEntry {
    let here = |e: &&AppEntry| e.supports(Os::current()) && e.demo_url.is_some();
    CATALOG.iter().find(here).unwrap()
}

fn labels(actions: &[Action]) -> Vec<(&str, bool)> {
    actions.iter().map(|a| (a.label.as_str(), a.main)).collect()
}

#[test]
fn a_card_follows_its_app_from_missing_to_updated() {
    let e = sample();
    let repos = || serde_json::json!({ e.repo: released("v1.1.0") });
    let look = |settings| launcher("card", settings, repos()).look(e);

    let missing = look(Settings::default());
    assert_eq!(missing.state, "Not installed · 1.1.0");
    let both = [("Try in browser", false), ("Install", true)];
    assert_eq!(labels(&missing.actions), both);

    let old = look(copy(e.id, "1.0.0"));
    let expected = format!("Update ready · {}", kit::from_to("1.0.0", "1.1.0"));
    assert_eq!(
        (old.state.as_str(), old.tone),
        (expected.as_str(), Tone::Offer)
    );
    let both = [("Open", false), ("Update to 1.1.0", true)];
    assert_eq!(labels(&old.actions), both);

    let current = look(copy(e.id, "1.1.0"));
    assert_eq!(current.state, "Installed · 1.1.0");
    assert_eq!(labels(&current.actions), [("Open", false)]);
}

#[test]
fn an_app_without_a_download_offers_only_the_browser() {
    let e = sample();
    let mut other = released("v1.1.0");
    other["release"]["assets"][0]["name"] = "notes.txt".into();
    for repos in [serde_json::json!({}), serde_json::json!({ e.repo: other })] {
        let look = launcher("none", Settings::default(), repos).look(e);
        assert_eq!(look.state, "No download yet");
        assert_eq!(labels(&look.actions), [("Try in browser", false)]);
    }
}

/// Launchers before 0.2.2 could build an app on this computer.
#[test]
fn a_copy_built_from_source_stays_until_a_download_replaces_it() {
    let e = sample();
    let mut settings = copy(e.id, "1.1.0");
    let built = settings.installed.get_mut(e.id).unwrap();
    (built.source, built.revision) = (InstallSource::Source, "0123abc".into());
    let look = |repos| launcher("built", settings.clone(), repos).look(e);

    let alone = look(serde_json::json!({}));
    assert_eq!(alone.state, "Installed · 1.1.0");
    assert_eq!(labels(&alone.actions), [("Open", false)]);

    let replaced = look(serde_json::json!({ e.repo: released("v1.1.0") }));
    assert_eq!(replaced.tone, Tone::Offer);
    let both = [("Open", false), ("Update to 1.1.0", true)];
    assert_eq!(labels(&replaced.actions), both);
}

#[test]
fn updates_come_first() {
    let e = CATALOG
        .iter()
        .rev()
        .find(|e| e.supports(Os::current()))
        .unwrap();
    let repos = serde_json::json!({ e.repo: released("v2.0.0") });
    let s = launcher("order", copy(e.id, "1.0.0"), repos);
    s.set_sort(SortMode::InstalledFirst);
    s.set_section(e.section);
    assert_eq!(s.visible_entries()[0].id, e.id);
    assert_eq!(s.summary(), "1 update ready");
}

#[test]
fn details_hold_the_facts_and_the_lesser_actions() {
    let e = sample();
    let repos = serde_json::json!({ e.repo: released("v1.1.0") });
    let s = launcher("facts", copy(e.id, "1.0.0"), repos);
    let details = s.details(e);
    let facts: Vec<_> = details.facts.iter().map(|f| (f.0, f.1.as_str())).collect();
    let expected = [
        ("Installed", "1.0.0"),
        ("Installed from", "A release"),
        ("Latest", "1.1.0"),
        ("Last change", "Dec 1, 2026"),
        ("Download", "13 MB"),
    ];
    assert_eq!(facts[..5], expected);
    assert_eq!(facts[5].0, "Folder");
    let tools: Vec<_> = details.tools.iter().map(|t| t.label.as_str()).collect();
    let expected = ["Show in folder", "Uninstall", "Hide from the list"];
    assert_eq!(tools, expected);
    assert_eq!(
        labels(&details.links),
        [("Web demo", false), ("Source code", false)]
    );
    assert!(details.notice.is_none());

    // Hiding it leaves its details open, now offering the way back.
    s.set_hidden(e.id, true);
    assert_eq!(s.details(e).tools.last().unwrap().label, "Stop hiding");
}

#[test]
fn a_failure_is_named_on_the_card_and_explained_in_the_details() {
    let e = sample();
    let s = launcher("failure", copy(e.id, "1.0.0"), serde_json::json!({}));
    // The program isn't there.
    s.open(e.id);
    let look = s.look(e);
    assert_eq!(look.tone, Tone::Problem);
    assert!(look.state.contains("Details"));
    let notice = s.details(e).notice.unwrap();
    assert_eq!(notice.text, s.error(e.id).unwrap());
}

/// Fails if anything under a widget named `within` sticks out of its parent, where it would be
/// cut off. A scrolled page is taller than its view by design.
fn assert_nothing_is_cut_off(w: &dyn agg_gui::Widget, within: &str, inside: bool, what: &str) {
    let inside = inside || w.type_name() == within;
    let (room, scrolls) = (w.bounds(), w.type_name() == "ScrollView");
    for c in w.children() {
        let b = c.bounds();
        if inside && !scrolls && c.is_visible() {
            let fits = b.x >= -0.5
                && b.y >= -0.5
                && b.x + b.width <= room.width + 0.5
                && b.y + b.height <= room.height + 0.5;
            assert!(
                fits,
                "{what}: {} {b:?} in {} {room:?}",
                c.type_name(),
                w.type_name()
            );
        }
        assert_nothing_is_cut_off(c.as_ref(), within, inside, what);
    }
}

#[test]
fn details_close_with_escape_the_button_or_a_click_beside_them() {
    let s = launcher("close", Settings::default(), serde_json::json!({}));
    let mut window = crate::build_app(&s);
    let size = Size::new(1000.0, 700.0);
    let e = sample();
    let (none, left) = (agg_gui::Modifiers::default(), agg_gui::MouseButton::Left);
    let mut open = |act: &mut dyn FnMut(&mut agg_gui::App)| {
        s.shown().open(e);
        window.layout(size);
        window.layout(size);
        act(&mut window);
        s.shown().entry().is_some()
    };
    assert!(!open(&mut |w| w.on_key_down(agg_gui::Key::Escape, none)));
    let mut click = |x, y| {
        open(&mut |w| {
            w.on_mouse_move(x, y);
            w.on_mouse_down(x, y, left, none);
            w.on_mouse_up(x, y, left, none);
        })
    };
    assert!(click(500.0, 350.0), "a click inside keeps them open");
    assert!(!click(20.0, 350.0));
    // The page is as tall as it needs to be, and centred.
    let sheet = |w: &mut agg_gui::App| {
        let mut found = None;
        fn walk(w: &dyn agg_gui::Widget, x: f64, y: f64, found: &mut Option<agg_gui::Rect>) {
            for c in w.children() {
                let b = c.bounds();
                let r = agg_gui::Rect::new(x + b.x, y + b.y, b.width, b.height);
                if c.type_name() == "Details" {
                    *found = Some(r);
                }
                walk(c.as_ref(), r.x, r.y, found);
            }
        }
        walk(w.root(), 0.0, 0.0, &mut found);
        found.unwrap()
    };
    let mut page = agg_gui::Rect::default();
    open(&mut |w| page = sheet(w));
    assert!(page.height < 600.0 && page.width == 880.0, "{page:?}");
    // The cross, at the right end of the header; events count from the top.
    let (x, y) = (
        page.x + page.width - 38.0,
        700.0 - page.y - page.height + 58.0,
    );
    let mut click = |x, y| {
        open(&mut |w| {
            w.on_mouse_move(x, y);
            w.on_mouse_down(x, y, left, none);
            w.on_mouse_up(x, y, left, none);
        })
    };
    assert!(!click(x, y));
}

#[test]
fn every_app_lays_out_as_a_card_a_row_and_its_details() {
    let s = launcher("layout", Settings::default(), serde_json::json!({}));
    let mut window = crate::build_app(&s);
    for section in [Section::Apps, Section::Libraries] {
        s.set_section(section);
        for list in [false, true] {
            s.set_list_view(list);
            window.layout(Size::new(1000.0, 500.0));
            assert_nothing_is_cut_off(window.root(), "CardGrid", false, "catalog");
        }
    }
    for e in CATALOG {
        assert!(!s.look(e).state.is_empty(), "{}", e.id);
        s.shown().open(e);
        window.layout(Size::new(1000.0, 500.0));
        window.layout(Size::new(1000.0, 500.0));
        assert_nothing_is_cut_off(window.root(), "Details", false, e.id);
    }
}

#[test]
fn apps_then_games_each_by_name_unless_updates_come_first() {
    let settings = copy("solitaire", "1.0.0");
    let solitaire = crate::catalog::find("solitaire").unwrap().repo;
    let repos = serde_json::json!({ solitaire: released("v1.1.0") });
    let s = launcher("groups", settings, repos);
    let listed = || -> Vec<(&str, String)> {
        let entries = s.visible_entries().into_iter();
        entries.map(|e| (Catalog::group(&s, e), e.name.to_lowercase())).collect()
    };
    let all = listed();
    assert!(all.is_sorted(), "{all:?}");
    let games: Vec<_> = all.iter().filter(|(g, _)| *g == "Games").map(|(_, n)| n.as_str()).collect();
    assert_eq!(games, ["antidote", "astrorock", "critters", "marbles", "solitaire"]);

    s.set_search("solitaire");
    assert_eq!(listed(), [("Games", "solitaire".to_string())]);
    s.set_search("");
    s.set_sort(SortMode::InstalledFirst);
    assert_eq!(listed()[0], ("", "solitaire".to_string()));

    s.set_hidden("marbles", true);
    assert_eq!(s.hidden_count(), 1, "a hidden game counts on the Apps tab");
}
