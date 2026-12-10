//! The widget tree: a banner offering a newer launcher, a header, the toolbar (Apps / Libraries, refresh, hidden apps, update
//! all, sort, search, grid / list), the scrolling card grid, and a status line.
//!
//! Parts that depend on state sit inside `Rebuilder`s keyed on what they show; the search
//! field and the scroll view stay put so typing and scrolling are never interrupted.

pub mod banner;
pub mod card;
pub mod grid;
pub mod kit;
pub mod table;

use std::sync::Arc;

use agg_gui::widgets::{ComboBox, FlexColumn, FlexRow, Rebuilder, ScrollView, TextField};
use agg_gui::{HAnchor, Insets, Rect, Size, VAnchor, Widget};

use crate::catalog::Section;
use crate::fonts::fa;
use crate::state::LauncherState;
use crate::store::SortMode;
use crate::ui::kit::{
    caps, fill_rect, icon_button, line, outline_button, primary_button, text_left, Painted,
    BUTTON_H,
};

const HEADER_H: f64 = 52.0;
const STATUS_H: f64 = 26.0;
const SIDE: f64 = 20.0;

pub fn build_root(state: &LauncherState) -> Box<dyn Widget> {
    let v = agg_gui::current_visuals();
    Box::new(
        FlexColumn::new()
            .with_gap(0.0)
            .with_background(kit::paper(&v))
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .add(banner::banner(state))
            .add(header(state))
            .add(toolbar(state))
            .add_flex(cards(state), 1.0)
            .add(status_bar(state)),
    )
}

fn header(state: &LauncherState) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    Box::new(
        Painted::new(Size::new(0.0, HEADER_H), move |ctx, w, h| {
            let v = ctx.visuals();
            ctx.set_fill_color(v.text_color);
            let mid = h / 2.0;
            let icon_w = text_left(ctx, &font, 20.0, &fa::ROCKET.to_string(), SIDE, mid);
            let word_w = text_left(
                ctx,
                &font,
                21.0,
                &caps("Rust Apps"),
                SIDE + icon_w + 10.0,
                mid,
            );
            let divider_x = SIDE + icon_w + 10.0 + word_w + 22.0;
            line(ctx, divider_x, 0.0, divider_x, h, kit::rule(&v));
            ctx.set_fill_color(v.text_dim);
            text_left(ctx, &font, 11.0, &caps("Launcher"), divider_x + 22.0, mid);
            line(ctx, 0.0, 0.0, w, 0.0, kit::rule(&v));
        })
        .stretch(),
    )
}

fn toolbar(state: &LauncherState) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);

    let tabs = {
        let s = state.clone();
        let v = state.clone();
        Rebuilder::new(
            move || (v.section() == Section::Apps) as u64,
            move || {
                let font = Arc::clone(&s.fonts().ui);
                let mut row = FlexRow::new().with_gap(0.0).with_fit_width(true);
                for (section, label) in [(Section::Apps, "Apps"), (Section::Libraries, "Libraries")]
                {
                    let st = s.clone();
                    let button = if s.section() == section {
                        primary_button(label, &font)
                    } else {
                        outline_button(label, &font)
                    };
                    row = row.add(Box::new(button.on_click(move || st.set_section(section))));
                }
                Box::new(row)
            },
        )
    };

    let refresh = {
        let s = state.clone();
        icon_button(fa::REFRESH, "Check for updates", &font).on_click(move || s.refresh())
    };

    let hidden = {
        let s = state.clone();
        let v = state.clone();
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
                let button = if s.show_hidden() {
                    primary_button(&label, &font)
                } else {
                    outline_button(&label, &font)
                };
                if count == 0 && !s.show_hidden() {
                    return nothing();
                }
                Box::new(button.on_click(move || st.toggle_show_hidden()))
            },
        )
    };

    let update_all = {
        let s = state.clone();
        let v = state.clone();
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
                Box::new(primary_button(&label, &font).on_click(move || st.update_all()))
            },
        )
    };

    let sort = {
        let s = state.clone();
        let labels: Vec<&str> = SortMode::ALL.iter().map(|m| m.label()).collect();
        let selected = SortMode::ALL
            .iter()
            .position(|m| *m == state.sort())
            .unwrap_or(0);
        ComboBox::new(labels, selected, Arc::clone(&font))
            .with_font_size(13.0)
            .with_min_size(Size::new(170.0, BUTTON_H))
            .with_max_size(Size::new(170.0, BUTTON_H))
            .with_v_anchor(VAnchor::CENTER)
            .on_change(move |i| s.set_sort(SortMode::ALL[i]))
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
            .add(Box::new(hidden))
            .add_flex(
                Box::new(Painted::new(Size::new(0.0, 0.0), |_, _, _| {}).stretch()),
                1.0,
            )
            .add(Box::new(update_all))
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

fn cards(state: &LauncherState) -> Box<dyn Widget> {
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
                let mut rows = vec![table::header(&s)];
                let mut heights = vec![table::HEADER_H];
                for e in entries {
                    heights.push(table::row_height(&s, e));
                    rows.push(table::row(&s, e));
                }
                return Box::new(grid::CardGrid::list(rows, heights));
            }
            let cards = entries.into_iter().map(|e| card::card(&s, e)).collect();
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

fn empty_message(state: &LauncherState) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let text = if state.show_hidden() {
        "No hidden apps here"
    } else {
        "Nothing matches the search"
    };
    Box::new(
        Painted::new(Size::new(0.0, 120.0), move |ctx, w, h| {
            ctx.set_fill_color(ctx.visuals().text_dim);
            kit::text_centered(ctx, &font, 15.0, text, w / 2.0, h / 2.0);
        })
        .stretch(),
    )
}

fn status_bar(state: &LauncherState) -> Box<dyn Widget> {
    let s = state.clone();
    let font = Arc::clone(&state.fonts().ui);
    let folder = state.paths().root.display().to_string();
    Box::new(
        Painted::new(Size::new(0.0, STATUS_H), move |ctx, w, h| {
            let v = ctx.visuals();
            fill_rect(ctx, Rect::new(0.0, 0.0, w, h), kit::paper(&v));
            line(ctx, 0.0, h - 1.0, w, h - 1.0, kit::rule(&v));
            let text = if s.is_refreshing() {
                "Checking GitHub for updates…".to_string()
            } else if let Some(notice) = s.notice() {
                notice
            } else {
                format!("Apps install to {folder}")
            };
            ctx.set_fill_color(v.text_dim);
            let shown = kit::elide(&font, 11.5, &text, w - 2.0 * SIDE);
            text_left(ctx, &font, 11.5, &shown, SIDE, h / 2.0);
        })
        .stretch(),
    )
}
