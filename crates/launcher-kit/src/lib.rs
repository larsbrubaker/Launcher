//! Native launcher shell. Hosts keep ownership of their catalog, persistence,
//! installation policy and network access. No repository or backend is required.
//!
//! A host implements [`Catalog`]: it says how each app looks ([`card::Look`]) and what there is to
//! know about it ([`details::Details`]), and [`build_root`] draws the window: tabs and search,
//! the grid or list of apps, and the details of the one the user picks.
pub mod card;
pub mod details;
pub mod fonts;
pub mod grid;
pub mod kit;
use fonts::Fonts;
use serde::{Deserialize, Serialize};

/// How the grid is ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortMode {
    RecentlyUpdated,
    #[default]
    Name,
    /// Apps with an update, then the other installed ones, then the rest.
    InstalledFirst,
}

impl SortMode {
    pub const ALL: [SortMode; 3] = [
        SortMode::Name,
        SortMode::RecentlyUpdated,
        SortMode::InstalledFirst,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortMode::RecentlyUpdated => "Recently updated",
            SortMode::Name => "Name",
            SortMode::InstalledFirst => "Updates first",
        }
    }
}

use std::{rc::Rc, sync::Arc};

use agg_gui::widgets::{
    ComboBox, ComboBoxStyle, FlexColumn, FlexRow, Rebuilder, ScrollView, TextField,
};
use agg_gui::{Color, HAnchor, Insets, Rect, Size, VAnchor, Widget};

use card::Look;
use details::{Details, Shown};
use kit::{fill_rect, line, quiet_button, text_left, Painted, SMALL_BUTTON_H};

/// A clone is a handle to the same live model. Change `grid_version` when filtering or sorting
/// changes, and `entry_version` when anything but live progress changes about one app.
pub trait Catalog: Clone + 'static {
    type Entry: 'static;
    fn brand(&self) -> (&'static str, char);
    fn fonts(&self) -> &Fonts;
    fn sections(&self) -> &'static [&'static str];
    fn section_index(&self) -> usize;
    fn select_section(&self, index: usize);
    /// The user asked to check for updates.
    fn refresh(&self);
    fn set_search(&self, text: &str);
    fn sort_modes(&self) -> &'static [SortMode] {
        &SortMode::ALL
    }
    fn sort(&self) -> SortMode;
    fn set_sort(&self, sort: SortMode);
    fn list_view(&self) -> bool;
    fn set_list_view(&self, list: bool);
    fn grid_version(&self) -> u64;
    fn visible_entries(&self) -> Vec<&'static Self::Entry>;
    /// The heading `e` is listed under, or "" for none. Neighbours in `visible_entries` with the
    /// same heading share it, so the host orders its entries by group.
    fn group(&self, _e: &'static Self::Entry) -> &'static str {
        ""
    }
    fn entry_version(&self, e: &'static Self::Entry) -> u64;
    fn look(&self, e: &'static Self::Entry) -> Look;
    fn details(&self, e: &'static Self::Entry) -> Details;
    fn shown(&self) -> &Shown<Self::Entry>;
    fn banner(&self) -> Box<dyn Widget> {
        nothing()
    }
    fn section_actions(&self) -> Box<dyn Widget> {
        nothing()
    }
    fn batch_actions(&self) -> Box<dyn Widget> {
        nothing()
    }
    fn empty_message(&self) -> &'static str {
        "No app matches your search"
    }
    /// The one thing to know at a glance: "2 updates ready".
    fn summary(&self) -> String;
    /// The bottom line: when versions were last checked, or what just happened.
    fn status_line(&self) -> String;
    /// The launcher's own version, at the bottom right.
    fn version(&self) -> &'static str;
}

const HEADER_H: f64 = 60.0;
const STATUS_H: f64 = 30.0;
const SIDE: f64 = 20.0;

pub fn build_root(state: &impl Catalog) -> Box<dyn Widget> {
    let v = agg_gui::current_visuals();
    let window = FlexColumn::new()
        .with_gap(0.0)
        .with_background(kit::paper(&v))
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH)
        .add(state.banner())
        .add(header(state))
        .add(toolbar(state))
        .add_flex(entries(state), 1.0)
        .add(status_bar(state));
    Box::new(
        agg_gui::Stack::new()
            .add(Box::new(window))
            .add(Box::new(details::Sheet::new(state))),
    )
}

fn header(state: &impl Catalog) -> Box<dyn Widget> {
    let (brand, icon) = state.brand();
    let fonts = state.fonts().clone();
    let width = 34.0 + kit::measure(&fonts.bold, 18.0, brand);
    let mark = Painted::new(Size::new(width, HEADER_H), move |ctx, _w, h| {
        ctx.set_fill_color(kit::blue());
        text_left(ctx, &fonts.ui, 22.0, &icon.to_string(), 0.0, h / 2.0);
        ctx.set_fill_color(ctx.visuals().text_color);
        text_left(ctx, &fonts.bold, 18.0, brand, 34.0, h / 2.0);
    });
    let tabs = {
        let (s, v) = (state.clone(), state.clone());
        Rebuilder::new(move || v.section_index() as u64, move || tabs(&s))
    };
    let search = {
        let s = state.clone();
        TextField::new(Arc::clone(&state.fonts().ui))
            .with_font_size(13.0)
            .with_placeholder("Search apps")
            .with_min_size(Size::new(280.0, 36.0))
            .with_max_size(Size::new(280.0, 36.0))
            .with_v_anchor(VAnchor::CENTER)
            .on_change(move |t| s.set_search(t))
    };
    let row = FlexRow::new()
        .with_gap(24.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_background(Color::white())
        .with_inner_padding(Insets::from_sides(SIDE, SIDE, 0.0, 0.0))
        .add(Box::new(mark))
        .add(Box::new(tabs))
        .add_flex(gap(), 1.0)
        .add(Box::new(search));
    let edge = Painted::new(Size::new(0.0, 1.0), |ctx, w, h| {
        let rule = kit::rule(&ctx.visuals());
        fill_rect(ctx, Rect::new(0.0, 0.0, w, h), rule)
    });
    Box::new(
        FlexColumn::new()
            .with_gap(0.0)
            .with_h_anchor(HAnchor::STRETCH)
            .add(Box::new(row))
            .add(Box::new(edge.stretch())),
    )
}

/// The sections as words, the open one bold with a line under it.
fn tabs(state: &impl Catalog) -> Box<dyn Widget> {
    let fonts = state.fonts();
    let mut row = FlexRow::new().with_gap(4.0).with_fit_width(true);
    for (section, label) in state.sections().iter().enumerate() {
        let on = state.section_index() == section;
        let s = state.clone();
        let width = kit::tab_width(label, &fonts.ui);
        let button = kit::tab_button(label, on, &fonts.ui)
            .with_min_size(Size::new(width, HEADER_H - 6.0))
            .on_click(move || s.select_section(section));
        let line = Painted::new(Size::new(width, 3.0), move |ctx, w, h| {
            if on {
                fill_rect(ctx, Rect::new(0.0, 0.0, w, h), kit::blue());
            }
        });
        row = row.add(Box::new(
            FlexColumn::new()
                .with_gap(0.0)
                .with_fit_width(true)
                .with_inner_padding(Insets::from_sides(0.0, 0.0, 3.0, 0.0))
                .add(Box::new(button))
                .add(Box::new(line)),
        ));
    }
    Box::new(row)
}

/// Takes up a row's spare width.
pub(crate) fn gap() -> Box<dyn Widget> {
    Box::new(Painted::new(Size::ZERO, |_, _, _| {}).stretch())
}

fn toolbar(state: &impl Catalog) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let summary = {
        let (s, bold) = (state.clone(), Arc::clone(&state.fonts().bold));
        Painted::new(Size::new(0.0, 24.0), move |ctx, w, h| {
            ctx.set_fill_color(ctx.visuals().text_color);
            let text = kit::elide(&bold, 14.0, &s.summary(), w);
            text_left(ctx, &bold, 14.0, &text, 0.0, h / 2.0);
        })
        .stretch()
        .with_v_anchor(VAnchor::CENTER)
    };
    let refresh = {
        let s = state.clone();
        quiet_button("Check for updates", &font)
            .with_v_anchor(VAnchor::CENTER)
            .on_click(move || s.refresh())
    };
    let modes = state.sort_modes();
    let sort = {
        let s = state.clone();
        let labels: Vec<&str> = modes.iter().map(|m| m.label()).collect();
        let selected = modes.iter().position(|m| *m == state.sort()).unwrap_or(0);
        ComboBox::new(labels, selected, Arc::clone(&font))
            .with_font_size(13.0)
            .with_style(ComboBoxStyle {
                radius: Some(kit::RADIUS),
                height: Some(SMALL_BUTTON_H),
                ..Default::default()
            })
            .with_min_size(Size::new(160.0, SMALL_BUTTON_H))
            .with_max_size(Size::new(160.0, SMALL_BUTTON_H))
            .with_v_anchor(VAnchor::CENTER)
            .on_change(move |i| s.set_sort(modes[i]))
    };
    let view = {
        let (s, v) = (state.clone(), state.clone());
        Rebuilder::new(
            move || v.list_view() as u64,
            move || {
                let st = s.clone();
                let list = s.list_view();
                let label = if list {
                    "Show as cards"
                } else {
                    "Show as list"
                };
                // As wide as the longer label, so nothing moves when it changes.
                let button = quiet_button(label, &s.fonts().ui)
                    .with_min_size(Size::new(124.0, SMALL_BUTTON_H));
                Box::new(button.on_click(move || st.set_list_view(!list)))
            },
        )
        .with_v_anchor(VAnchor::CENTER)
    };
    Box::new(
        FlexRow::new()
            .with_gap(8.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_inner_padding(Insets::from_sides(SIDE, SIDE, 11.0, 11.0))
            .add_flex(Box::new(summary), 1.0)
            .add(state.section_actions())
            .add(state.batch_actions())
            .add(Box::new(sort))
            .add(Box::new(refresh))
            .add(Box::new(view)),
    )
}

/// An empty, zero-size slot for a `Rebuilder` with nothing to show.
fn nothing() -> Box<dyn Widget> {
    Box::new(FlexRow::new().with_fit_width(true))
}

fn entries(state: &impl Catalog) -> Box<dyn Widget> {
    let (s, v) = (state.clone(), state.clone());
    let grid = Rebuilder::new(
        move || v.grid_version(),
        move || {
            let entries = s.visible_entries();
            if entries.is_empty() {
                return empty_message(&s);
            }
            let list = s.list_view();
            let mut column = FlexColumn::new()
                .with_gap(0.0)
                .with_h_anchor(HAnchor::STRETCH);
            for (i, group) in entries.chunk_by(|a, b| s.group(a) == s.group(b)).enumerate() {
                let label = s.group(group[0]);
                if !label.is_empty() {
                    column = column.add(heading(&s, label, i == 0));
                }
                let cells = group.iter().map(|e| entry(&s, e, list)).collect();
                column = column.add(Box::new(if list {
                    grid::CardGrid::list(cells)
                } else {
                    grid::CardGrid::new(cells)
                }));
            }
            Box::new(column)
        },
    )
    .with_h_anchor(HAnchor::STRETCH);
    // ScrollView ignores its content's margin, so the side gutters are column padding.
    let padded = FlexColumn::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(SIDE, SIDE, 0.0, 16.0))
        .add(Box::new(grid));
    Box::new(
        ScrollView::new(Box::new(padded))
            .horizontal(false)
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH),
    )
}

/// A group's name above its cards, set apart from the group before it.
fn heading(state: &impl Catalog, label: &'static str, first: bool) -> Box<dyn Widget> {
    let bold = Arc::clone(&state.fonts().bold);
    let height = if first { 30.0 } else { 54.0 };
    Box::new(
        Painted::new(Size::new(0.0, height), move |ctx, _w, _h| {
            ctx.set_fill_color(ctx.visuals().text_color);
            text_left(ctx, &bold, 16.0, label, 0.0, 18.0);
        })
        .stretch(),
    )
}

/// One app's card or row, which rebuilds itself when that app changes.
fn entry<C: Catalog>(state: &C, e: &'static C::Entry, list: bool) -> Box<dyn Widget> {
    let (s, v) = (state.clone(), state.clone());
    Box::new(
        Rebuilder::new(
            move || v.entry_version(e),
            move || {
                let opener = s.clone();
                let open = Rc::new(move || opener.shown().open(e));
                if list {
                    card::row(&s.look(e), s.fonts(), open)
                } else {
                    card::card(&s.look(e), s.fonts(), open)
                }
            },
        )
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH),
    )
}

fn empty_message(state: &impl Catalog) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let text = state.empty_message();
    Box::new(
        Painted::new(Size::new(0.0, 140.0), move |ctx, w, h| {
            ctx.set_fill_color(ctx.visuals().text_color);
            kit::text_centered(ctx, &font, 15.0, text, w / 2.0, h / 2.0);
        })
        .stretch(),
    )
}

fn status_bar(state: &impl Catalog) -> Box<dyn Widget> {
    let s = state.clone();
    let font = Arc::clone(&state.fonts().ui);
    let version = format!("Launcher {}", state.version());
    let version_w = kit::measure(&font, 12.0, &version);
    Box::new(
        Painted::new(Size::new(0.0, STATUS_H), move |ctx, w, h| {
            let v = ctx.visuals();
            line(ctx, 0.0, h - 1.0, w, h - 1.0, kit::rule(&v));
            ctx.set_fill_color(v.text_dim);
            let version_x = w - SIDE - version_w;
            text_left(ctx, &font, 12.0, &version, version_x, h / 2.0);
            let shown = kit::elide(&font, 12.0, &s.status_line(), version_x - 2.0 * SIDE);
            text_left(ctx, &font, 12.0, &shown, SIDE, h / 2.0);
        })
        .stretch(),
    )
}

/// Filter by name and additional searchable fields, then order the matching
/// entries. The first field is the display name. Timestamps sort newest first. `rank` puts an app
/// under "Updates first": 0 with an update, 1 installed, 2 otherwise.
pub fn visible<'a, T: 'a, const N: usize>(
    entries: impl Iterator<Item = &'a T>,
    query: &str,
    sort: SortMode,
    fields: impl Fn(&'a T) -> [&'a str; N],
    rank: impl Fn(&'a T) -> u8,
    updated: impl Fn(&T) -> String,
) -> Vec<&'a T> {
    let q = query.trim().to_lowercase();
    let mut matches: Vec<_> = entries
        .filter(|e| q.is_empty() || fields(e).iter().any(|f| f.to_lowercase().contains(&q)))
        .collect();
    let name = |e: &'a T| {
        fields(e)
            .first()
            .copied()
            .unwrap_or_default()
            .to_lowercase()
    };
    match sort {
        SortMode::RecentlyUpdated => matches.sort_by_cached_key(|e| std::cmp::Reverse(updated(e))),
        SortMode::Name => matches.sort_by_cached_key(|e| name(e)),
        SortMode::InstalledFirst => matches.sort_by_cached_key(|e| (rank(e), name(e))),
    }
    matches
}

#[test]
fn host_fields_are_searchable_and_updates_come_first() {
    let entries = [
        ("Beta", "test", 1, "03"),
        ("Zulu", "TEST", 0, "01"),
        ("Alpha", "suite", 2, "02"),
    ];
    let filter = |q: &str, sort| {
        visible(
            entries.iter(),
            q,
            sort,
            |e| [e.0, e.1],
            |e| e.2,
            |e| e.3.into(),
        )
        .into_iter()
        .map(|e| e.0)
        .collect::<Vec<_>>()
    };
    assert_eq!(filter(" test ", SortMode::InstalledFirst), ["Zulu", "Beta"]);
    assert_eq!(
        filter("", SortMode::InstalledFirst),
        ["Zulu", "Beta", "Alpha"]
    );
    assert_eq!(filter("", SortMode::Name), ["Alpha", "Beta", "Zulu"]);
    assert_eq!(
        filter("", SortMode::RecentlyUpdated),
        ["Beta", "Alpha", "Zulu"]
    );
}
