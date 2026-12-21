//! The list view: a table in the ArtCraft style. A header of letter-spaced column names
//! (click one to sort by it), then one compact row per app: icon and two-tone name, status
//! badge, version (with "→ new" when an update is waiting), last update, and the actions.
//!
//! Columns right of the app name have fixed widths, measured from the row's right edge, so
//! the header and every row line up without sharing a layout pass.

use std::sync::Arc;

use agg_gui::widgets::{FlexColumn, FlexRow, Label, Rebuilder, Spacer};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, Insets, MouseButton, Rect, Size, VAnchor, Widget,
    WidgetBase,
};

use crate::catalog::{AppEntry, Delivery};
use crate::fonts::fa;
use crate::install::Method;
use crate::state::{CardStatus, LauncherState};
use crate::store::{InstallSource, SortMode};
use crate::ui::card;
use crate::ui::kit::{
    self, accent_color, caps, elide, icon_button, outline_button, pretty_date, primary_button,
    text_left, Painted, BUTTON_H,
};

pub const HEADER_H: f64 = 46.0;
pub const ROW_H: f64 = 68.0;
/// Extra height of a row whose "…" actions are open.
pub const MORE_H: f64 = 44.0;
/// The setup consent under a row: the lead-in and buttons, plus one line per tool.
const SETUP_LEAD_H: f64 = 100.0;
const SETUP_LINE_H: f64 = 17.0;

const LEFT: f64 = 16.0;
const RIGHT: f64 = 12.0;
const GAP: f64 = 10.0;
const STATUS_W: f64 = 180.0;
const VERSION_W: f64 = 150.0;
const DATE_W: f64 = 120.0;
const ACTION_W: f64 = 176.0;
const ICON_W: f64 = BUTTON_H + 2.0;
/// Globe, hide and "…" buttons after the main action.
const ICONS: usize = 3;
const ICON_GAP: f64 = 6.0;

/// Left edges of the status, version and updated columns in a row `width` wide.
fn column_x(width: f64) -> [f64; 3] {
    let icons = ICONS as f64 * ICON_W + (ICONS - 1) as f64 * ICON_GAP;
    let actions_x = width - RIGHT - icons - GAP - ACTION_W;
    let date_x = actions_x - GAP - DATE_W;
    let version_x = date_x - GAP - VERSION_W;
    let status_x = version_x - GAP - STATUS_W;
    [status_x, version_x, date_x]
}

/// Height of the row for `entry`.
pub fn row_height(state: &LauncherState, entry: &AppEntry) -> f64 {
    let more = if state.is_expanded(entry.id) { MORE_H } else { 0.0 };
    let setup = state
        .pending_setup(entry.id)
        .map_or(0.0, |steps| SETUP_LEAD_H + SETUP_LINE_H * steps.len() as f64);
    ROW_H + more + setup
}

// ---------------------------------------------------------------------- header

/// The column names; clicking APP, STATUS or UPDATED sorts by that column.
pub fn header(state: &LauncherState) -> Box<dyn Widget> {
    Box::new(TableHeader {
        bounds: Rect::default(),
        children: Vec::new(),
        base: {
            let mut b = WidgetBase::new();
            b.h_anchor = HAnchor::STRETCH;
            b
        },
        state: state.clone(),
    })
}

struct TableHeader {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    state: LauncherState,
}

impl TableHeader {
    /// (label, left x, sort it selects)
    fn columns(&self) -> [(&'static str, f64, Option<SortMode>); 4] {
        let [status_x, version_x, date_x] = column_x(self.bounds.width);
        [
            ("App", LEFT, Some(SortMode::Name)),
            ("Status", status_x, Some(SortMode::InstalledFirst)),
            ("Version", version_x, None),
            ("Updated", date_x, Some(SortMode::RecentlyUpdated)),
        ]
    }
}

impl Widget for TableHeader {
    crate::widget_common!("TableHeader");

    fn layout(&mut self, available: Size) -> Size {
        Size::new(available.width, HEADER_H)
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let v = ctx.visuals();
        let font = Arc::clone(&self.state.fonts().ui);
        let sort = self.state.sort();
        let h = self.bounds.height;
        for (label, x, mode) in self.columns() {
            let active = mode == Some(sort);
            let text = if active {
                format!("{}  {}", caps(label), fa::CARET_DOWN)
            } else {
                caps(label)
            };
            ctx.set_fill_color(if active { v.text_color } else { v.text_dim });
            text_left(ctx, &font, 10.5, &text, x, h / 2.0);
        }
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let Event::MouseDown {
            pos,
            button: MouseButton::Left,
            ..
        } = event
        else {
            return EventResult::Ignored;
        };
        let columns = self.columns();
        for (i, (_, x, mode)) in columns.iter().enumerate() {
            let end = columns.get(i + 1).map_or(f64::MAX, |c| c.1);
            if pos.x >= *x && pos.x < end {
                if let Some(mode) = mode {
                    self.state.set_sort(*mode);
                    return EventResult::Consumed;
                }
            }
        }
        EventResult::Ignored
    }
}

// ---------------------------------------------------------------------- rows

/// One app's row; rebuilds itself when the app's state changes.
pub fn row(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let version_state = state.clone();
    let build_state = state.clone();
    Box::new(
        Rebuilder::new(
            move || version_state.card_version(entry),
            move || build_row(&build_state, entry),
        )
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH),
    )
}

fn build_row(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let status = state.status(entry);
    let main = FlexRow::new()
        .with_gap(GAP)
        .with_h_anchor(HAnchor::STRETCH)
        .with_min_size(Size::new(0.0, ROW_H))
        // Exactly a row tall: the column would otherwise give it the "…" actions' and the
        // setup consent's height as well, pushing them out of the row.
        .with_max_size(Size::new(f64::MAX, ROW_H))
        .with_inner_padding(Insets::from_sides(LEFT, RIGHT, 0.0, 0.0))
        .add_flex(identity(state, entry), 1.0)
        .add(status_cell(state, entry, &status))
        .add(version_cell(state, entry, &status))
        .add(date_cell(state, entry))
        .add(Box::new(Fixed::new(
            ACTION_W,
            action_cell(state, entry, &status),
        )))
        .add(icon_cells(state, entry, &font));
    let mut column = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH)
        .add(Box::new(main));
    if state.is_expanded(entry.id) {
        column = column.add(card::more_row(state, entry, LEFT + 46.0));
    }
    if let Some(setup) = state.pending_setup(entry.id) {
        column = column
            .add(card::setup_text(&setup, &font, LEFT + 46.0))
            .add(card::setup_buttons(state, entry.id, &font, LEFT + 46.0))
            .add_flex(Box::new(Spacer::new()), 1.0);
    }
    Box::new(column)
}

/// Icon, two-tone name, and the tagline (or the last error, in red).
fn identity(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let accent = accent_color(entry.accent);
    let (first, second) = entry.name.split_at(entry.name_split);
    let error = state.error(entry.id);
    let line_text = error.clone().unwrap_or_else(|| entry.tagline.to_string());
    let line_color = error.map(|_| Color::from_rgb8(0xc0, 0x2b, 0x2b));
    Box::new(
        Painted::new(Size::new(0.0, ROW_H), move |ctx, w, h| {
            let v = ctx.visuals();
            let icon = 36.0;
            let iy = (h - icon) / 2.0;
            launcher_kit::card::paint_icon(ctx, &font, &entry.identity(), 0.0, iy, icon);
            let x = icon + 14.0;
            let room = (w - x).max(0.0);
            let name_y = h / 2.0 + 9.0;
            ctx.set_fill_color(v.text_color);
            let first_w = text_left(ctx, &font, 17.0, first, x, name_y);
            ctx.set_fill_color(accent);
            text_left(ctx, &font, 17.0, second, x + first_w, name_y);
            ctx.set_fill_color(line_color.unwrap_or(v.text_dim));
            let shown = elide(&font, 12.5, &line_text, room);
            text_left(ctx, &font, 12.5, &shown, x, h / 2.0 - 10.0);
        })
        .stretch(),
    )
}

fn status_cell(state: &LauncherState, entry: &AppEntry, status: &CardStatus) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let badge = card::badge_text(state, entry, status).map(|t| card::Badge::new(&t));
    Box::new(Painted::new(
        Size::new(STATUS_W, ROW_H),
        move |ctx, w, h| {
            if let Some(badge) = &badge {
                badge.paint(ctx, &font, 0.0, (h - card::BADGE_H) / 2.0, w);
            }
        },
    ))
}

fn version_cell(state: &LauncherState, entry: &AppEntry, status: &CardStatus) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let latest = state
        .repo_info(entry)
        .and_then(|i| i.release)
        .map(|r| r.version().to_string());
    let installed = state.installed(entry.id);
    // (current, new, dimmed)
    let (current, new, dim) = match (status, &installed) {
        (CardStatus::Installed { update: Some(_) }, Some(i)) => match &latest {
            Some(l) if i.source == InstallSource::Release || l != &i.version => {
                (i.version.clone(), Some(l.clone()), false)
            }
            _ => (i.version.clone(), Some("new commits".to_string()), false),
        },
        (_, Some(i)) => (i.version.clone(), None, false),
        (CardStatus::WebOnly, _) => ("web".to_string(), None, true),
        _ => (latest.unwrap_or_else(|| "—".to_string()), None, true),
    };
    let accent = Color::from_rgb8(0x1f, 0x5f, 0xd1);
    Box::new(Painted::new(
        Size::new(VERSION_W, ROW_H),
        move |ctx, w, h| {
            let v = ctx.visuals();
            ctx.set_fill_color(if dim { v.text_dim } else { v.text_color });
            let mut x = text_left(ctx, &font, 13.5, &current, 0.0, h / 2.0);
            if let Some(new) = &new {
                ctx.set_fill_color(v.text_color);
                x += 8.0;
                x += text_left(ctx, &font, 10.0, &fa::ARROW_RIGHT.to_string(), x, h / 2.0) + 8.0;
                ctx.set_fill_color(accent);
                let shown = elide(&font, 13.5, new, (w - x).max(0.0));
                text_left(ctx, &font, 13.5, &shown, x, h / 2.0);
            }
        },
    ))
}

fn date_cell(state: &LauncherState, entry: &AppEntry) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let date = state
        .repo_info(entry)
        .and_then(|i| i.pushed_at)
        .and_then(|d| pretty_date(&d))
        .unwrap_or_default();
    Box::new(Painted::new(Size::new(DATE_W, ROW_H), move |ctx, _w, h| {
        ctx.set_fill_color(ctx.visuals().text_dim);
        text_left(ctx, &font, 13.0, &date, 0.0, h / 2.0);
    }))
}

/// The main action: Install, Open, Open + Update, progress + Cancel, or Open in browser.
fn action_cell(
    state: &LauncherState,
    entry: &'static AppEntry,
    status: &CardStatus,
) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let id = entry.id;
    let mut row = FlexRow::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER);
    let on = |f: fn(&LauncherState, &str)| {
        let s = state.clone();
        move || f(&s, id)
    };
    match status {
        CardStatus::Checking => {
            let label = Label::new("Checking for downloads…", Arc::clone(&font)).with_dim(true);
            row = row.add_flex(Box::new(label), 1.0);
        }
        CardStatus::NotInstalled { method } => {
            let label = match method {
                Method::Release => "Install",
                Method::Source => "Build & install",
            };
            let s = state.clone();
            let method = *method;
            row = row.add_flex(
                Box::new(primary_button(label, &font).on_click(move || s.install(id, method))),
                1.0,
            );
        }
        CardStatus::Working(_) => {
            row = row
                .add_flex(card::progress_line(state, entry), 1.0)
                .add(Box::new(
                    icon_button(fa::TIMES, "Cancel", &font).on_click(on(LauncherState::cancel)),
                ));
        }
        CardStatus::Installed {
            update: Some(method),
        } => {
            let s = state.clone();
            let method = *method;
            row = row
                .add_flex(
                    Box::new(outline_button("Open", &font).on_click(on(LauncherState::open))),
                    1.0,
                )
                .add_flex(
                    Box::new(
                        primary_button("Update", &font).on_click(move || s.install(id, method)),
                    ),
                    1.0,
                );
        }
        CardStatus::Installed { update: None } => {
            row = row.add_flex(
                Box::new(outline_button("Open", &font).on_click(on(LauncherState::open))),
                1.0,
            );
        }
        CardStatus::WebOnly => {
            let (label, url) = match entry.demo_url {
                Some(url) => ("Open in browser", url.to_string()),
                None => ("View source", entry.github_url()),
            };
            let s = state.clone();
            row = row.add_flex(
                Box::new(outline_button(label, &font).on_click(move || s.open_url(&url))),
                1.0,
            );
        }
        CardStatus::Unsupported => {
            let font = Arc::clone(&font);
            row = row.add_flex(
                Box::new(
                    Painted::new(Size::new(0.0, BUTTON_H), move |ctx, w, h| {
                        ctx.set_fill_color(ctx.visuals().text_dim);
                        kit::text_centered(
                            ctx,
                            &font,
                            12.0,
                            "Not available on this system",
                            w / 2.0,
                            h / 2.0,
                        );
                    })
                    .stretch(),
                ),
                1.0,
            );
        }
    }
    Box::new(row)
}

/// Web demo (native apps that have one), hide / unhide, and "…"; empty slots keep the
/// columns aligned.
fn icon_cells(
    state: &LauncherState,
    entry: &'static AppEntry,
    font: &Arc<agg_gui::text::Font>,
) -> Box<dyn Widget> {
    let id = entry.id;
    let blank =
        || -> Box<dyn Widget> { Box::new(Painted::new(Size::new(ICON_W, BUTTON_H), |_, _, _| {})) };
    let globe: Box<dyn Widget> = match (entry.demo_url, &entry.delivery) {
        (Some(url), Delivery::Native(_)) => {
            let s = state.clone();
            Box::new(
                icon_button(fa::GLOBE, "Open the web demo", font).on_click(move || s.open_url(url)),
            )
        }
        _ => blank(),
    };
    let hidden = state.is_hidden(id);
    let s = state.clone();
    let hide = icon_button(
        if hidden { fa::EYE } else { fa::EYE_SLASH },
        if hidden {
            "Show this app"
        } else {
            "Hide this app"
        },
        font,
    )
    .on_click(move || s.set_hidden(id, !hidden));
    let s = state.clone();
    let more = icon_button(fa::ELLIPSIS, "More", font).on_click(move || s.toggle_expanded(id));
    Box::new(
        FlexRow::new()
            .with_gap(ICON_GAP)
            .with_fit_width(true)
            .with_v_anchor(VAnchor::CENTER)
            .add(globe)
            .add(Box::new(hide))
            .add(Box::new(more)),
    )
}

// ---------------------------------------------------------------------- fixed width

/// Gives its child exactly `width`, whatever the row offers.
struct Fixed {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    width: f64,
}

impl Fixed {
    fn new(width: f64, child: Box<dyn Widget>) -> Fixed {
        let mut base = WidgetBase::new();
        base.v_anchor = VAnchor::STRETCH;
        Fixed {
            bounds: Rect::default(),
            children: vec![child],
            base,
            width,
        }
    }
}

impl Widget for Fixed {
    crate::widget_common!("Fixed");

    fn layout(&mut self, available: Size) -> Size {
        let height = available.height.max(BUTTON_H);
        let child = &mut self.children[0];
        let size = child.layout(Size::new(self.width, BUTTON_H));
        let h = size.height.min(height);
        child.set_bounds(Rect::new(0.0, ((height - h) / 2.0).round(), self.width, h));
        Size::new(self.width, height)
    }

    fn paint(&mut self, _ctx: &mut dyn DrawCtx) {}

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_sit_left_to_right() {
        let [s, v, d] = column_x(1400.0);
        assert!(LEFT < s && s < v && v < d && d < 1400.0);
        assert_eq!(v - s, STATUS_W + GAP);
    }
}
