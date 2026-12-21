//! Native launcher shell. Hosts keep ownership of their catalog, persistence,
//! installation policy and network access. No repository or backend is required.
pub mod card;
pub mod fonts;
pub mod grid;
pub mod kit;
use fonts::{fa, Fonts};
use serde::{Deserialize, Serialize};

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

use std::sync::Arc;

use agg_gui::widgets::{ComboBox, FlexColumn, FlexRow, Rebuilder, ScrollView, TextField};
use agg_gui::{HAnchor, Insets, Rect, Size, VAnchor, Widget};

use kit::{
    caps, fill_rect, icon_button, line, outline_button, primary_button, text_left, Painted,
    BUTTON_H,
};

/// A clone is a handle to the same live model. Change grid_version when
/// filtering, sorting or row layout changes. The host can rebuild individual
/// cards independently for progress updates.
pub trait Catalog: Clone + 'static {
    type Entry: 'static;
    fn brand(&self) -> (&'static str, char);
    fn fonts(&self) -> &Fonts;
    fn sections(&self) -> &'static [&'static str];
    fn section_index(&self) -> usize;
    fn select_section(&self, index: usize);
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
    fn card(&self, e: &'static Self::Entry) -> Box<dyn Widget>;
    fn table_header(&self) -> Option<(Box<dyn Widget>, f64)> {
        None
    }
    fn row(&self, e: &'static Self::Entry) -> (Box<dyn Widget>, f64);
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
        "Nothing matches the search"
    }
    fn status_line(&self) -> String;
}

const HEADER_H: f64 = 52.0;
const STATUS_H: f64 = 26.0;
const SIDE: f64 = 20.0;

pub fn build_root(state: &impl Catalog) -> Box<dyn Widget> {
    let v = agg_gui::current_visuals();
    Box::new(
        FlexColumn::new()
            .with_gap(0.0)
            .with_background(kit::paper(&v))
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .add(state.banner())
            .add(header(state))
            .add(toolbar(state))
            .add_flex(cards(state), 1.0)
            .add(status_bar(state)),
    )
}

fn header(state: &impl Catalog) -> Box<dyn Widget> {
    let (brand, icon) = state.brand();
    let font = Arc::clone(&state.fonts().ui);
    Box::new(
        Painted::new(Size::new(0.0, HEADER_H), move |ctx, w, h| {
            let v = ctx.visuals();
            ctx.set_fill_color(v.text_color);
            let mid = h / 2.0;
            let icon_w = text_left(ctx, &font, 20.0, &icon.to_string(), SIDE, mid);
            let word_w = text_left(ctx, &font, 21.0, &caps(brand), SIDE + icon_w + 10.0, mid);
            let divider_x = SIDE + icon_w + 10.0 + word_w + 22.0;
            line(ctx, divider_x, 0.0, divider_x, h, kit::rule(&v));
            ctx.set_fill_color(v.text_dim);
            text_left(ctx, &font, 11.0, &caps("Launcher"), divider_x + 22.0, mid);
            line(ctx, 0.0, 0.0, w, 0.0, kit::rule(&v));
        })
        .stretch(),
    )
}

fn toolbar(state: &impl Catalog) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);

    let tabs = {
        let s = state.clone();
        let v = state.clone();
        Rebuilder::new(
            move || v.section_index() as u64,
            move || {
                let font = Arc::clone(&s.fonts().ui);
                let mut row = FlexRow::new().with_gap(0.0).with_fit_width(true);
                for (section, label) in s.sections().iter().enumerate() {
                    let st = s.clone();
                    let button = if s.section_index() == section {
                        primary_button(label, &font)
                    } else {
                        outline_button(label, &font)
                    };
                    row = row.add(Box::new(
                        button.on_click(move || st.select_section(section)),
                    ));
                }
                Box::new(row)
            },
        )
    };

    let refresh = {
        let s = state.clone();
        icon_button(fa::REFRESH, "Check for updates", &font).on_click(move || s.refresh())
    };

    let modes = state.sort_modes();
    let sort = {
        let s = state.clone();
        let labels: Vec<&str> = modes.iter().map(|m| m.label()).collect();
        let selected = modes.iter().position(|m| *m == state.sort()).unwrap_or(0);
        ComboBox::new(labels, selected, Arc::clone(&font))
            .with_font_size(13.0)
            .with_min_size(Size::new(170.0, BUTTON_H))
            .with_max_size(Size::new(170.0, BUTTON_H))
            .with_v_anchor(VAnchor::CENTER)
            .on_change(move |i| s.set_sort(modes[i]))
    };

    let search = {
        let s = state.clone();
        TextField::new(Arc::clone(&font))
            .with_font_size(13.0)
            .with_placeholder(format!("{}  Search apps", fa::SEARCH))
            .with_min_size(Size::new(220.0, BUTTON_H))
            .with_max_size(Size::new(220.0, BUTTON_H))
            .with_v_anchor(VAnchor::CENTER)
            .on_change(move |t| s.set_search(t))
    };

    let view_toggle = {
        let s = state.clone();
        let v = state.clone();
        Rebuilder::new(
            move || v.list_view() as u64,
            move || {
                let font = Arc::clone(&s.fonts().ui);
                let list = s.list_view();
                let (sg, sl) = (s.clone(), s.clone());
                let grid_button = if list {
                    icon_button(fa::TH_LARGE, "Grid view", &font)
                } else {
                    primary_button(&fa::TH_LARGE.to_string(), &font)
                        .with_tooltip("Grid view")
                        .with_min_size(Size::new(BUTTON_H + 2.0, BUTTON_H))
                };
                let list_button = if list {
                    primary_button(&fa::LIST.to_string(), &font)
                        .with_tooltip("List view")
                        .with_min_size(Size::new(BUTTON_H + 2.0, BUTTON_H))
                } else {
                    icon_button(fa::LIST, "List view", &font)
                };
                Box::new(
                    FlexRow::new()
                        .with_gap(0.0)
                        .with_fit_width(true)
                        .add(Box::new(
                            grid_button.on_click(move || sg.set_list_view(false)),
                        ))
                        .add(Box::new(
                            list_button.on_click(move || sl.set_list_view(true)),
                        )),
                )
            },
        )
    };

    let sort_label_font = Arc::clone(&font);
    let sort_label = Painted::new(Size::new(40.0, BUTTON_H), move |ctx, _w, h| {
        ctx.set_fill_color(ctx.visuals().text_dim);
        text_left(ctx, &sort_label_font, 10.5, &caps("Sort"), 2.0, h / 2.0);
    })
    .with_v_anchor(VAnchor::CENTER);

    Box::new(
        FlexRow::new()
            .with_gap(10.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_inner_padding(Insets::from_sides(SIDE, SIDE, 16.0, 16.0))
            .add(Box::new(tabs))
            .add(Box::new(refresh))
            .add(state.section_actions())
            .add_flex(
                Box::new(Painted::new(Size::new(0.0, 0.0), |_, _, _| {}).stretch()),
                1.0,
            )
            .add(state.batch_actions())
            .add(Box::new(sort_label))
            .add(Box::new(sort))
            .add(Box::new(search))
            .add(Box::new(view_toggle)),
    )
}

/// An empty, zero-size slot for a `Rebuilder` with nothing to show.
fn nothing() -> Box<dyn Widget> {
    Box::new(FlexRow::new().with_fit_width(true))
}

fn cards(state: &impl Catalog) -> Box<dyn Widget> {
    let s = state.clone();
    let v = state.clone();
    let grid = Rebuilder::new(
        move || v.grid_version(),
        move || {
            let entries = s.visible_entries();
            if entries.is_empty() {
                return empty_message(&s);
            }
            if s.list_view() {
                let (rows, heights) = s
                    .table_header()
                    .into_iter()
                    .chain(entries.into_iter().map(|e| s.row(e)))
                    .unzip();
                return Box::new(grid::CardGrid::list(rows, heights));
            }
            let cards = entries.into_iter().map(|e| s.card(e)).collect();
            Box::new(grid::CardGrid::new(cards))
        },
    )
    .with_h_anchor(HAnchor::STRETCH);
    // ScrollView ignores its content's margin, so the side gutters are column padding.
    let padded = FlexColumn::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(SIDE, SIDE, 0.0, SIDE))
        .add(Box::new(grid));
    Box::new(
        ScrollView::new(Box::new(padded))
            .horizontal(false)
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH),
    )
}

fn empty_message(state: &impl Catalog) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let text = state.empty_message();
    Box::new(
        Painted::new(Size::new(0.0, 120.0), move |ctx, w, h| {
            ctx.set_fill_color(ctx.visuals().text_dim);
            kit::text_centered(ctx, &font, 15.0, text, w / 2.0, h / 2.0);
        })
        .stretch(),
    )
}

fn status_bar(state: &impl Catalog) -> Box<dyn Widget> {
    let s = state.clone();
    let font = Arc::clone(&state.fonts().ui);

    Box::new(
        Painted::new(Size::new(0.0, STATUS_H), move |ctx, w, h| {
            let v = ctx.visuals();
            fill_rect(ctx, Rect::new(0.0, 0.0, w, h), kit::paper(&v));
            line(ctx, 0.0, h - 1.0, w, h - 1.0, kit::rule(&v));
            let text = s.status_line();
            ctx.set_fill_color(v.text_dim);
            let shown = kit::elide(&font, 11.5, &text, w - 2.0 * SIDE);
            text_left(ctx, &font, 11.5, &shown, SIDE, h / 2.0);
        })
        .stretch(),
    )
}

/// Filter by name and additional searchable fields, then order the matching
/// entries. The first field is the display name. Timestamps sort newest first.
pub fn visible<'a, T: 'a, const N: usize>(
    entries: impl Iterator<Item = &'a T>,
    query: &str,
    sort: SortMode,
    fields: impl Fn(&'a T) -> [&'a str; N],
    installed: impl Fn(&T) -> bool,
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
        SortMode::InstalledFirst => matches.sort_by_cached_key(|e| (!installed(e), name(e))),
    }
    matches
}

#[test]
fn host_fields_are_searchable_and_installed_apps_stay_first() {
    let entries = [
        ("Beta", "test", false, "03"),
        ("Zulu", "TEST", true, "01"),
        ("Alpha", "suite", false, "02"),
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
    assert_eq!(filter("", SortMode::Name), ["Alpha", "Beta", "Zulu"]);
    assert_eq!(
        filter("", SortMode::RecentlyUpdated),
        ["Beta", "Alpha", "Zulu"]
    );
}
