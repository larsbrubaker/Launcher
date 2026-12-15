//! One app card: a version strip with the GitHub link, the icon and two-tone name, a status
//! badge, the description, and the action row (Install / Open / Update / progress), with an
//! optional row of secondary actions behind the "…" button. While a source build waits for
//! the user's yes to set up its build tools, the description gives way to what would be
//! installed and the action row to "Install & build" / "Not now".
//!
//! Each card is its own `Rebuilder` keyed on [`LauncherState::card_version`], so a change to
//! one app rebuilds only its card; live progress is painted by [`progress_line`] without
//! rebuilding at all.

use std::sync::Arc;

use agg_gui::widgets::{FlexColumn, FlexRow, Label, Rebuilder, Spacer};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, Insets, Rect, Size, VAnchor, Widget, WidgetBase,
};

use crate::catalog::{AppEntry, Delivery};
use crate::fonts::fa;
use crate::install::toolchain::Setup;
use crate::install::Method;
use crate::platform::Os;
use crate::state::{CardStatus, LauncherState};
use crate::store::InstallSource;
use crate::ui::kit::{
    self, accent_color, caps, elide, fill_rect, icon_button, line, outline_button, pretty_date,
    primary_button, text_centered, text_left, Painted, BUTTON_H,
};

/// Height of the version strip at the top of a card.
const STRIP_H: f64 = 38.0;
const PAD: f64 = 18.0;

/// A card for `entry` that rebuilds itself when the app's state changes.
pub fn card(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let version_state = state.clone();
    let build_state = state.clone();
    Box::new(
        Rebuilder::new(
            move || version_state.card_version(entry),
            move || Box::new(CardFrame::new(build_card(&build_state, entry))),
        )
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH),
    )
}

fn build_card(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let status = state.status(entry);
    let list = state.list_view();
    let mut column = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH);

    column = column.add(version_strip(state, entry, &status));
    column = column.add(Box::new(
        FlexRow::new()
            .with_gap(14.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_margin(Insets::from_sides(PAD, PAD, 18.0, 0.0))
            .add(app_icon(entry, &font))
            .add_flex(name_block(entry, &font), 1.0),
    ));
    if let Some(badge) = badge_text(state, entry, &status) {
        column = column.add(badge_widget(badge, &font));
    }
    if let Some(setup) = state.pending_setup(entry.id) {
        column = column.add(setup_text(&setup, &font, PAD));
        column = column.add_flex(Box::new(Spacer::new()), 1.0);
        column = column.add(setup_buttons(state, entry.id, &font, PAD));
        return Box::new(column);
    }
    if !list {
        column = column.add(Box::new(
            Label::new(entry.description, Arc::clone(&font))
                .with_font_size(13.0)
                .with_wrap(true)
                .with_h_anchor(HAnchor::STRETCH)
                .with_margin(Insets::from_sides(PAD, PAD, 14.0, 0.0)),
        ));
    }
    if let Some(date) = state
        .repo_info(entry)
        .and_then(|i| i.pushed_at)
        .and_then(|d| pretty_date(&d))
    {
        column = column.add(Box::new(
            Label::new(format!("Last updated: {date}"), Arc::clone(&font))
                .with_font_size(12.0)
                .with_dim(true)
                .with_margin(Insets::from_sides(PAD, PAD, 8.0, 0.0)),
        ));
    }
    if let Some(error) = state.error(entry.id) {
        column = column.add(Box::new(
            Label::new(error, Arc::clone(&font))
                .with_font_size(12.0)
                .with_color(Color::from_rgb8(0xc0, 0x2b, 0x2b))
                .with_wrap(true)
                .with_h_anchor(HAnchor::STRETCH)
                .with_margin(Insets::from_sides(PAD, PAD, 8.0, 0.0)),
        ));
    }
    column = column.add_flex(Box::new(Spacer::new()), 1.0);
    if state.is_expanded(entry.id) {
        column = column.add(more_row(state, entry, PAD));
    }
    column = column.add(action_row(state, entry, &status));
    Box::new(column)
}

// ---------------------------------------------------------------------- top strip

fn version_strip(
    state: &LauncherState,
    entry: &'static AppEntry,
    status: &CardStatus,
) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let latest = state
        .repo_info(entry)
        .and_then(|i| i.release)
        .map(|r| r.version().to_string());
    let installed = state.installed(entry.id);
    let text = match (status, &installed) {
        (CardStatus::Installed { update: Some(_) }, Some(i)) => match &latest {
            Some(l) if i.source == InstallSource::Release || l != &i.version => {
                format!("{}  {}  {}", i.version, fa::ARROW_RIGHT, l)
            }
            _ => format!("v{}  ·  new commits", i.version),
        },
        (_, Some(i)) => format!("v{}", i.version),
        (CardStatus::WebOnly, _) => "web".to_string(),
        (CardStatus::Checking, _) => "checking".to_string(),
        _ => match latest {
            Some(l) => format!("v{l}"),
            None => "source".to_string(),
        },
    };
    let color = accent_color(entry.accent);
    let row = FlexRow::new()
        .with_h_anchor(HAnchor::STRETCH)
        .with_min_size(Size::new(0.0, STRIP_H))
        .with_inner_padding(Insets::from_sides(PAD, 6.0, 0.0, 0.0))
        .add_flex(
            Box::new(
                Painted::new(Size::new(0.0, STRIP_H), {
                    let font = Arc::clone(&font);
                    let text = caps(&text);
                    move |ctx, w, h| {
                        ctx.set_fill_color(color);
                        let shown = elide(&font, 11.0, &text, w);
                        text_left(ctx, &font, 11.0, &shown, 0.0, h / 2.0);
                    }
                })
                .stretch(),
            ),
            1.0,
        )
        .add(Box::new(link_button(state, "GitHub", entry.github_url())));
    Box::new(row)
}

/// A borderless "GITHUB ↗" text link.
fn link_button(state: &LauncherState, label: &str, url: String) -> agg_gui::widgets::Button {
    let s = state.clone();
    agg_gui::widgets::Button::new(
        format!("{}  {}", caps(label), fa::EXTERNAL),
        Arc::clone(&state.fonts().ui),
    )
    .with_font_size(10.5)
    .with_ghost()
    .with_active_fn(|| false)
    .with_compact()
    .with_v_anchor(VAnchor::CENTER)
    .on_click(move || s.open_url(&url))
}

// ---------------------------------------------------------------------- identity

/// The rounded accent tile with the app's Font Awesome glyph.
fn app_icon(entry: &'static AppEntry, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
    let font = Arc::clone(font);
    let size = 56.0;
    Box::new(
        Painted::new(Size::new(size, size), move |ctx, w, _h| {
            paint_icon(ctx, &font, entry, 0.0, 0.0, w)
        })
        .with_v_anchor(VAnchor::CENTER),
    )
}

/// The app's icon tile, `size` square, with its lower-left corner at (`x`, `y`).
pub(crate) fn paint_icon(
    ctx: &mut dyn DrawCtx,
    font: &Arc<agg_gui::text::Font>,
    entry: &AppEntry,
    x: f64,
    y: f64,
    size: f64,
) {
    let r = (size * 0.18).round();
    ctx.set_fill_color(Color::rgba(0.0, 0.0, 0.0, 0.10));
    ctx.begin_path();
    ctx.rounded_rect(x + 1.0, y - 2.0, size - 2.0, size - 1.0, r);
    ctx.fill();
    paint_tile(ctx, font, entry, x, y, size, TILE_GLYPH);
}

/// Glyph height over tile side, as the cards draw it.
pub(crate) const TILE_GLYPH: f64 = 0.46;

/// The tile without its drop shadow: the accent square, lighter in its top half, with the
/// entry's glyph in white at `glyph` x `size`. Also the source of each app's exported icon
/// (`crate::icon::app_tile_rgba`).
pub(crate) fn paint_tile(
    ctx: &mut dyn DrawCtx,
    font: &Arc<agg_gui::text::Font>,
    entry: &AppEntry,
    x: f64,
    y: f64,
    size: f64,
    glyph: f64,
) {
    let color = accent_color(entry.accent);
    let lighter = color.lerp(Color::white(), 0.18);
    let r = (size * 0.18).round();
    ctx.set_fill_color(color);
    ctx.begin_path();
    ctx.rounded_rect(x, y, size, size, r);
    ctx.fill();
    ctx.set_fill_color(lighter);
    ctx.begin_path();
    ctx.rounded_rect(x, y + size * 0.5, size, size * 0.5, r);
    ctx.rect(x, y + size * 0.5, size, r);
    ctx.fill();
    ctx.set_fill_color(Color::white());
    text_centered(
        ctx,
        font,
        size * glyph,
        &entry.icon.to_string(),
        x + size / 2.0,
        y + size / 2.0,
    );
}

/// The two-tone name over the tagline.
fn name_block(entry: &'static AppEntry, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
    let wordmark_font = Arc::clone(font);
    let accent = accent_color(entry.accent);
    let (first, second) = entry.name.split_at(entry.name_split);
    let wordmark = Painted::new(Size::new(0.0, 30.0), move |ctx, w, h| {
        let size = 23.0;
        let full = kit::measure(&wordmark_font, size, entry.name);
        let size = if full > w && full > 0.0 {
            size * w / full
        } else {
            size
        };
        ctx.set_fill_color(ctx.visuals().text_color);
        let first_w = text_left(ctx, &wordmark_font, size, first, 0.0, h / 2.0);
        ctx.set_fill_color(accent);
        text_left(ctx, &wordmark_font, size, second, first_w, h / 2.0);
    })
    .stretch();
    Box::new(
        FlexColumn::new()
            .with_gap(2.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::CENTER)
            .add(Box::new(wordmark))
            .add(Box::new(
                Label::new(entry.tagline, Arc::clone(font))
                    .with_font_size(13.0)
                    .with_dim(true),
            )),
    )
}

// ---------------------------------------------------------------------- badge

pub(crate) fn badge_text(
    state: &LauncherState,
    entry: &AppEntry,
    status: &CardStatus,
) -> Option<String> {
    Some(match status {
        CardStatus::Installed { update: Some(_) } => "Update available".to_string(),
        CardStatus::Installed { .. } if state.is_running(entry.id) => "Running".to_string(),
        CardStatus::Installed { .. } => "Installed".to_string(),
        CardStatus::NotInstalled {
            method: Method::Source,
        } => "Builds from source".to_string(),
        CardStatus::Unsupported => {
            let platforms = entry.native().map(|b| b.platforms).unwrap_or(&[]);
            let names: Vec<&str> = platforms.iter().map(|p| p.label()).collect();
            format!("{} only", names.join(" / "))
        }
        CardStatus::WebOnly if entry.demo_url.is_some() => "Runs in the browser".to_string(),
        _ => return None,
    })
}

fn badge_widget(text: String, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
    let font = Arc::clone(font);
    let badge = Badge::new(&text);
    let width = badge.width(&font);
    Box::new(
        Painted::new(Size::new(width, BADGE_H), move |ctx, w, _h| {
            badge.paint(ctx, &font, 0.0, 0.0, w)
        })
        .with_margin(Insets::from_sides(PAD, PAD, 14.0, 0.0)),
    )
}

pub(crate) const BADGE_H: f64 = 20.0;
const BADGE_FONT: f64 = 9.5;

/// A small outlined capitals label; "Update available" is tinted amber.
pub(crate) struct Badge {
    label: String,
    warm: bool,
}

impl Badge {
    pub(crate) fn new(text: &str) -> Badge {
        Badge {
            label: caps(text),
            warm: text == "Update available",
        }
    }

    fn width(&self, font: &Arc<agg_gui::text::Font>) -> f64 {
        kit::measure(font, BADGE_FONT, &self.label) + 16.0
    }

    /// Paint with the lower-left corner at (`x`, `y`), at most `max_w` wide.
    pub(crate) fn paint(
        &self,
        ctx: &mut dyn DrawCtx,
        font: &Arc<agg_gui::text::Font>,
        x: f64,
        y: f64,
        max_w: f64,
    ) {
        let v = ctx.visuals();
        let w = self.width(font).min(max_w);
        let h = BADGE_H;
        let (fill, stroke, ink) = if self.warm {
            (
                Color::from_rgb8(0xfb, 0xf1, 0xd5),
                Color::from_rgb8(0xc9, 0xa2, 0x3e),
                Color::from_rgb8(0x7a, 0x5a, 0x0a),
            )
        } else {
            (Color::transparent(), kit::rule(&v), v.text_dim)
        };
        fill_rect(ctx, Rect::new(x, y, w, h), fill);
        ctx.set_stroke_color(stroke);
        ctx.set_line_width(1.0);
        ctx.begin_path();
        ctx.rect(x.floor() + 0.5, y.floor() + 0.5, w - 1.0, h - 1.0);
        ctx.stroke();
        ctx.set_fill_color(ink);
        text_centered(ctx, font, BADGE_FONT, &self.label, x + w / 2.0, y + h / 2.0);
    }
}

// ---------------------------------------------------------------------- setup consent

/// What a source build would install first, one line each, under a lead-in.
pub(crate) fn setup_text(
    setup: &[Setup],
    font: &Arc<agg_gui::text::Font>,
    left: f64,
) -> Box<dyn Widget> {
    let mut text = String::from("Building from source first installs:");
    for step in setup {
        text.push_str("\n\u{2022} ");
        text.push_str(step.describe());
    }
    Box::new(
        Label::new(text, Arc::clone(font))
            .with_font_size(12.0)
            .with_wrap(true)
            .with_h_anchor(HAnchor::STRETCH)
            .with_margin(Insets::from_sides(left, PAD, 12.0, 0.0)),
    )
}

/// "Install & build" and "Not now" for a waiting setup.
pub(crate) fn setup_buttons(
    state: &LauncherState,
    id: &'static str,
    font: &Arc<agg_gui::text::Font>,
    left: f64,
) -> Box<dyn Widget> {
    let yes = state.clone();
    let no = state.clone();
    Box::new(
        FlexRow::new()
            .with_gap(8.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_min_size(Size::new(0.0, BUTTON_H))
            .with_margin(Insets::from_sides(left, PAD, 10.0, 18.0))
            .add_flex(
                Box::new(
                    primary_button("Install & build", font)
                        .on_click(move || yes.confirm_setup(id)),
                ),
                1.0,
            )
            .add(Box::new(
                outline_button("Not now", font).on_click(move || no.decline_setup(id)),
            )),
    )
}

// ---------------------------------------------------------------------- actions

fn action_row(
    state: &LauncherState,
    entry: &'static AppEntry,
    status: &CardStatus,
) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let mut row = FlexRow::new()
        .with_gap(8.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_min_size(Size::new(0.0, BUTTON_H))
        .with_margin(Insets::from_sides(PAD, 8.0, 10.0, 18.0));
    let id = entry.id;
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
            row = row.add_flex(progress_line(state, entry), 1.0).add(Box::new(
                outline_button("Cancel", &font).on_click(on(LauncherState::cancel)),
            ));
        }
        CardStatus::Installed { update } => {
            let version = state.installed(id).map(|i| i.version).unwrap_or_default();
            match update {
                Some(method) => {
                    let s = state.clone();
                    let method = *method;
                    row = row
                        .add_flex(
                            Box::new(
                                outline_button(&format!("Open {version}"), &font)
                                    .on_click(on(LauncherState::open)),
                            ),
                            1.0,
                        )
                        .add_flex(
                            Box::new(
                                primary_button("Update", &font)
                                    .on_click(move || s.install(id, method)),
                            ),
                            1.0,
                        );
                }
                None => {
                    row = row.add_flex(
                        Box::new(outline_button("Open", &font).on_click(on(LauncherState::open))),
                        1.0,
                    );
                }
            }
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
            row = row.add_flex(
                Box::new(
                    Label::new(
                        format!("Not available on {} yet", Os::current().label()),
                        Arc::clone(&font),
                    )
                    .with_font_size(12.0)
                    .with_dim(true)
                    .with_v_anchor(VAnchor::CENTER),
                ),
                1.0,
            );
        }
    }
    if let (Some(url), Delivery::Native(_)) = (entry.demo_url, &entry.delivery) {
        let s = state.clone();
        row = row.add(Box::new(
            icon_button(fa::GLOBE, "Open the web demo", &font).on_click(move || s.open_url(url)),
        ));
    }
    row = row.add(Box::new(
        icon_button(fa::ELLIPSIS, "More", &font).on_click(on(LauncherState::toggle_expanded)),
    ));
    Box::new(row)
}

/// Secondary actions shown under the card body after "…".
pub(crate) fn more_row(
    state: &LauncherState,
    entry: &'static AppEntry,
    left: f64,
) -> Box<dyn Widget> {
    let font = Arc::clone(&state.fonts().ui);
    let id = entry.id;
    let mut row = FlexRow::new()
        .with_gap(6.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_margin(Insets::from_sides(left, 8.0, 10.0, 0.0));
    let small = |label: &str, action: Box<dyn FnMut()>| -> Box<dyn Widget> {
        Box::new(
            outline_button(label, &font)
                .with_font_size(10.0)
                .with_min_size(Size::new(0.0, 28.0))
                .on_click(action),
        )
    };
    if let Some(installed) = state.installed(id) {
        let s = state.clone();
        row = row.add(small("Folder", Box::new(move || s.reveal(id))));
        let s = state.clone();
        row = row.add(small("Uninstall", Box::new(move || s.uninstall(id))));
        if installed.source == InstallSource::Release && entry.native().is_some() {
            let s = state.clone();
            row = row.add(small(
                "Build from source",
                Box::new(move || s.install(id, Method::Source)),
            ));
        }
    }
    if state.has_build_cache(entry) {
        let s = state.clone();
        row = row.add(small(
            "Clear build cache",
            Box::new(move || s.clear_build_cache(id)),
        ));
    }
    let hidden = state.is_hidden(id);
    let s = state.clone();
    row = row.add(small(
        if hidden { "Unhide" } else { "Hide" },
        Box::new(move || s.set_hidden(id, !hidden)),
    ));
    Box::new(row)
}

/// The job's phase text over a thin progress bar; repaints itself while the job runs.
pub(crate) fn progress_line(state: &LauncherState, entry: &'static AppEntry) -> Box<dyn Widget> {
    let s = state.clone();
    let font = Arc::clone(&state.fonts().ui);
    let started = std::time::Instant::now();
    Box::new(
        Painted::new(Size::new(0.0, BUTTON_H), move |ctx, w, h| {
            let Some(job) = s.job(entry.id) else {
                return;
            };
            let status = job.snapshot();
            let v = ctx.visuals();
            let accent = accent_color(entry.accent);
            ctx.set_fill_color(v.text_color);
            let text = elide(&font, 11.5, &status.phase, w);
            text_left(ctx, &font, 11.5, &text, 0.0, h - 11.0);
            let bar_h = 4.0;
            fill_rect(ctx, Rect::new(0.0, 4.0, w, bar_h), kit::rule(&v));
            match status.fraction {
                Some(f) => fill_rect(
                    ctx,
                    Rect::new(0.0, 4.0, w * f.clamp(0.0, 1.0), bar_h),
                    accent,
                ),
                None => {
                    // Indeterminate: a block sliding back and forth.
                    let t = started.elapsed().as_secs_f64();
                    let phase = (t * 0.8).fract();
                    let pos = if phase < 0.5 {
                        phase * 2.0
                    } else {
                        2.0 - phase * 2.0
                    };
                    let block = w * 0.25;
                    fill_rect(ctx, Rect::new((w - block) * pos, 4.0, block, bar_h), accent);
                }
            }
            agg_gui::animation::request_draw_after(std::time::Duration::from_millis(33));
        })
        .stretch(),
    )
}

// ---------------------------------------------------------------------- frame

/// Fills the cell's whole slot and draws the line under the version strip.
struct CardFrame {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
}

impl CardFrame {
    fn new(content: Box<dyn Widget>) -> CardFrame {
        let mut base = WidgetBase::new();
        base.h_anchor = HAnchor::STRETCH;
        base.v_anchor = VAnchor::STRETCH;
        CardFrame {
            bounds: Rect::default(),
            children: vec![content],
            base,
        }
    }
}

impl Widget for CardFrame {
    crate::widget_common!("CardFrame");

    fn layout(&mut self, available: Size) -> Size {
        let child = &mut self.children[0];
        child.layout(available);
        child.set_bounds(Rect::new(0.0, 0.0, available.width, available.height));
        available
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let v = ctx.visuals();
        let (w, h) = (self.bounds.width, self.bounds.height);
        line(ctx, 0.0, h - STRIP_H, w, h - STRIP_H, kit::rule(&v));
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}
