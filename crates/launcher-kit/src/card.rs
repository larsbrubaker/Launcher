//! One app as the catalog shows it. The host says what an app is, how it stands and what can be
//! done with it (a [`Look`]); this file draws that as a card, and as a row of the list.
use crate::fonts::Fonts;
use crate::kit::{self, accent_color, text_centered, text_left, text_line, Painted, BUTTON_H};
use agg_gui::widgets::{FlexColumn, FlexRow, Spacer};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, IconImage, Insets, Rect, Size, VAnchor, Widget,
    WidgetBase,
};
use std::{rc::Rc, sync::Arc, time::Duration};

#[derive(Clone, Copy)]
pub struct Identity {
    pub name: &'static str,
    /// Where the name's second colour starts, in bytes.
    pub name_split: usize,
    pub tagline: &'static str,
    pub accent: (u8, u8, u8),
    pub icon: char,
}

/// Something the user can do with an app: a button or a link.
#[derive(Clone)]
pub struct Action {
    pub label: String,
    /// Gets something new (a setup, an update), so it is drawn solid.
    pub main: bool,
    pub run: Rc<dyn Fn()>,
}

impl Action {
    pub fn new(label: impl Into<String>, run: impl Fn() + 'static) -> Action {
        Action {
            label: label.into(),
            main: false,
            run: Rc::new(run),
        }
    }
    pub fn main(label: impl Into<String>, run: impl Fn() + 'static) -> Action {
        Action {
            main: true,
            ..Action::new(label, run)
        }
    }
    pub(crate) fn button(&self, font: &Arc<agg_gui::text::Font>) -> agg_gui::widgets::Button {
        let run = Rc::clone(&self.run);
        if self.main {
            kit::primary_button(&self.label, font)
        } else {
            kit::outline_button(&self.label, font)
        }
        .on_click(move || run())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    /// There is something to get.
    Offer,
    Problem,
}

impl Tone {
    pub(crate) fn color(self) -> Option<Color> {
        match self {
            Tone::Plain => None,
            Tone::Offer => Some(kit::blue()),
            Tone::Problem => Some(kit::red()),
        }
    }
    pub(crate) fn font(self, fonts: &Fonts) -> &Arc<agg_gui::text::Font> {
        if self == Tone::Plain {
            &fonts.ui
        } else {
            &fonts.bold
        }
    }
}

/// What is happening now, and how far it is (0 to 1, `None` when that isn't known). Read on every
/// paint, so progress needs no rebuild. `None` once the work is over.
pub type Live = Rc<dyn Fn() -> Option<(String, Option<f64>)>>;

/// Everything a card shows about an app.
#[derive(Clone)]
pub struct Look {
    pub identity: Identity,
    /// The app's own icon; without one the identity's glyph stands on a tile.
    pub picture: Option<IconImage>,
    /// How the app stands, in a few words: "Installed · 1.2".
    pub state: String,
    pub tone: Tone,
    /// Work in progress, shown in place of the first buttons.
    pub live: Option<Live>,
    pub actions: Vec<Action>,
    /// Shown where the buttons would be, when there are none.
    pub note: String,
}

/// The app's icon, `size` square.
pub fn icon(look: &Look, fonts: &Fonts, size: f64) -> Painted {
    let (picture, identity) = (look.picture.clone(), look.identity);
    let font = Arc::clone(&fonts.ui);
    Painted::new(Size::new(size, size), move |ctx, w, h| match &picture {
        Some(picture) => picture.draw_in(ctx, Rect::new(0.0, 0.0, w, h)),
        None => paint_icon(ctx, &font, &identity, 0.0, 0.0, w),
    })
    .with_v_anchor(VAnchor::CENTER)
}

/// The app's icon tile, `size` square, with its lower-left corner at (`x`, `y`).
pub fn paint_icon(
    ctx: &mut dyn DrawCtx,
    font: &Arc<agg_gui::text::Font>,
    entry: &Identity,
    x: f64,
    y: f64,
    size: f64,
) {
    paint_tile(ctx, font, entry, x, y, size, TILE_GLYPH);
}

/// Glyph height over tile side, as the cards draw it.
pub const TILE_GLYPH: f64 = 0.46;

/// The accent square, lighter in its top half, with the entry's glyph in white at `glyph` x
/// `size`. Also the source of each app's exported icon.
pub fn paint_tile(
    ctx: &mut dyn DrawCtx,
    font: &Arc<agg_gui::text::Font>,
    entry: &Identity,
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

/// The two-tone name, drawn smaller where it wouldn't fit.
pub fn wordmark(entry: &Identity, fonts: &Fonts, size: f64, height: f64) -> Painted {
    let (entry, font) = (*entry, Arc::clone(&fonts.bold));
    let accent = kit::readable(accent_color(entry.accent));
    let (first, second) = entry.name.split_at(entry.name_split);
    let full = kit::measure(&font, size, entry.name);
    Painted::new(Size::new(0.0, height), move |ctx, w, h| {
        let size = if full > w { size * w / full } else { size };
        ctx.set_fill_color(ctx.visuals().text_color);
        let first_w = text_left(ctx, &font, size, first, 0.0, h / 2.0);
        ctx.set_fill_color(accent);
        text_left(ctx, &font, size, second, first_w, h / 2.0);
    })
    .stretch()
}

fn state(look: &Look, fonts: &Fonts, size: f64, height: f64) -> Painted {
    let font = look.tone.font(fonts);
    text_line(font, size, height, &look.state, look.tone.color())
}

/// How the buttons sit in the room they get.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Buttons {
    /// Across the whole width, in equal shares: a card.
    Filling,
    /// As wide as their labels, against the right edge: a list row and the details.
    Trailing,
}

/// The work in progress and the app's buttons, or the note that stands in for them.
pub(crate) fn actions(look: &Look, fonts: &Fonts, sit: Buttons) -> Box<dyn Widget> {
    let buttons = look.actions.iter().map(|a| a.button(&fonts.ui));
    if sit == Buttons::Filling && look.live.is_none() {
        if look.actions.is_empty() {
            return Box::new(text_line(&fonts.ui, 13.0, BUTTON_H, &look.note, None));
        }
        let buttons = buttons.map(|b| Box::new(b.with_h_anchor(HAnchor::STRETCH)) as _);
        return Box::new(Shares::new(buttons.collect()));
    }
    let mut row = FlexRow::new()
        .with_gap(GAP)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER);
    row = match &look.live {
        Some(live) => row.add_flex(Box::new(progress(live, fonts)), 1.0),
        None => row.add_flex(crate::gap(), 1.0),
    };
    for button in buttons {
        row = row.add(Box::new(button.with_v_anchor(VAnchor::CENTER)));
    }
    Box::new(row)
}

/// What [`actions`] needs beside other things: its buttons' labels, or the progress.
pub(crate) fn actions_width(look: &Look, fonts: &Fonts) -> f64 {
    if look.live.is_some() {
        return 300.0;
    }
    let widths = look
        .actions
        .iter()
        .map(|a| a.button(&fonts.ui).min_size().width);
    // One gap before each: the spare width to their left is part of the row.
    widths.map(|w| w + GAP).sum()
}

/// Between the buttons of one app.
const GAP: f64 = 8.0;

/// Buttons side by side across the whole width: equal, unless a label needs more than its share.
struct Shares {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
}

impl Shares {
    fn new(children: Vec<Box<dyn Widget>>) -> Shares {
        let mut base = WidgetBase::new();
        base.h_anchor = HAnchor::STRETCH;
        Shares {
            bounds: Rect::default(),
            children,
            base,
        }
    }
}

/// `room` split between parts that need at least `needs`, as equally as that allows.
fn shares(room: f64, needs: &[f64]) -> Vec<f64> {
    let mut widths = vec![0.0; needs.len()];
    let mut left: Vec<usize> = (0..needs.len()).collect();
    let mut room = room;
    // Whoever needs more than an equal part gets its need; the others share what remains.
    while !left.is_empty() {
        let equal = room / left.len() as f64;
        match left.iter().position(|&i| needs[i] > equal) {
            Some(at) if left.len() > 1 => {
                let i = left.remove(at);
                widths[i] = needs[i];
                room -= needs[i];
            }
            _ => {
                left.iter().for_each(|&i| widths[i] = equal);
                left.clear();
            }
        }
    }
    widths
}

impl Widget for Shares {
    crate::widget_common!("Shares");

    fn layout(&mut self, available: Size) -> Size {
        let gaps = GAP * self.children.len().saturating_sub(1) as f64;
        let needs: Vec<f64> = self.children.iter().map(|c| c.min_size().width).collect();
        let mut x = 0.0;
        for (child, width) in self
            .children
            .iter_mut()
            .zip(shares(available.width - gaps, &needs))
        {
            // Whole pixels, or an edge is drawn blurred or cut off.
            let (x0, x1) = (f64::round(x), f64::round(x + width));
            child.layout(Size::new(x1 - x0, BUTTON_H));
            child.set_bounds(Rect::new(x0, 0.0, x1 - x0, BUTTON_H));
            x += width + GAP;
        }
        Size::new(available.width, BUTTON_H)
    }

    fn paint(&mut self, _ctx: &mut dyn DrawCtx) {}

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

/// The work's text over a thin bar.
fn progress(live: &Live, fonts: &Fonts) -> Painted {
    let (live, font) = (Rc::clone(live), Arc::clone(&fonts.ui));
    let started = std::time::Instant::now();
    Painted::new(Size::new(0.0, BUTTON_H), move |ctx, w, h| {
        let Some((text, part)) = live() else {
            return;
        };
        let v = ctx.visuals();
        ctx.set_fill_color(v.text_color);
        let text = kit::elide(&font, 12.0, &text, w);
        text_left(ctx, &font, 12.0, &text, 0.0, h - 11.0);
        let bar = |x, w| Rect::new(x, 5.0, w, 4.0);
        kit::fill_rect(ctx, bar(0.0, w), kit::rule(&v));
        let done = match part {
            Some(part) => bar(0.0, w * part.clamp(0.0, 1.0)),
            None => {
                // How far isn't known: a block sliding back and forth.
                let phase = (started.elapsed().as_secs_f64() * 0.8).fract();
                let at = 1.0 - (phase * 2.0 - 1.0).abs();
                bar(w * 0.75 * at, w * 0.25)
            }
        };
        kit::fill_rect(ctx, done, kit::blue());
        agg_gui::animation::request_draw_after(Duration::from_millis(33));
    })
    .stretch()
}

fn details_link(fonts: &Fonts, open: Rc<dyn Fn()>) -> Box<dyn Widget> {
    Box::new(
        kit::link_button("Details", &fonts.ui)
            .with_v_anchor(VAnchor::CENTER)
            .on_click(move || open()),
    )
}

const PAD: f64 = 16.0;
pub const CARD_ICON: f64 = 60.0;

/// A grid card: icon, name, what the app is for, how it stands, and full-width buttons.
pub fn card(look: &Look, fonts: &Fonts, open: Rc<dyn Fn()>) -> Box<dyn Widget> {
    let title = FlexRow::new()
        .with_gap(8.0)
        .with_h_anchor(HAnchor::STRETCH)
        .add_flex(Box::new(wordmark(&look.identity, fonts, 17.0, 24.0)), 1.0)
        .add(details_link(fonts, open));
    let words = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER)
        .add(Box::new(title))
        .add(Box::new(text_line(
            &fonts.ui,
            13.0,
            19.0,
            look.identity.tagline,
            None,
        )))
        .add(Box::new(state(look, fonts, 12.0, 19.0)));
    let content = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(PAD, PAD, PAD, PAD))
        .add(Box::new(
            FlexRow::new()
                .with_gap(14.0)
                .with_h_anchor(HAnchor::STRETCH)
                .add(Box::new(icon(look, fonts, CARD_ICON)))
                .add_flex(Box::new(words), 1.0),
        ))
        .add_flex(Box::new(Spacer::new()), 1.0)
        .add(actions(look, fonts, Buttons::Filling));
    Box::new(CardFrame::new(Box::new(content)))
}

const NAME_W: f64 = 180.0;
const STATE_W: f64 = 210.0;
const ACTIONS_W: f64 = 272.0;

/// A row of the list: the card's facts on one line, in columns that line up between rows.
pub fn row(look: &Look, fonts: &Fonts, open: Rc<dyn Fn()>) -> Box<dyn Widget> {
    let column = |width, content| Box::new(Fixed::new(width, content));
    let tagline = text_line(&fonts.ui, 13.0, 20.0, look.identity.tagline, None);
    let name = wordmark(&look.identity, fonts, 15.0, 22.0);
    let content = Box::new(
        FlexRow::new()
            .with_gap(14.0)
            .with_h_anchor(HAnchor::STRETCH)
            .with_v_anchor(VAnchor::STRETCH)
            .with_inner_padding(Insets::from_sides(PAD, PAD, 0.0, 0.0))
            .add(Box::new(icon(look, fonts, 36.0)))
            .add(column(NAME_W, Box::new(name)))
            .add_flex(Box::new(tagline.with_v_anchor(VAnchor::CENTER)), 1.0)
            .add(column(STATE_W, Box::new(state(look, fonts, 13.0, 20.0))))
            .add(column(ACTIONS_W, actions(look, fonts, Buttons::Trailing)))
            .add(details_link(fonts, open)),
    );
    Box::new(CardFrame {
        panel: false,
        ..CardFrame::new(content)
    })
}

/// Fills its grid cell: a white panel with a thin border, or nothing but the content.
pub struct CardFrame {
    panel: bool,
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
}

impl CardFrame {
    pub fn new(content: Box<dyn Widget>) -> CardFrame {
        let mut base = WidgetBase::new();
        base.h_anchor = HAnchor::STRETCH;
        base.v_anchor = VAnchor::STRETCH;
        CardFrame {
            panel: true,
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
        if self.panel {
            kit::panel(ctx, self.bounds.width, self.bounds.height, 6.0);
        }
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

/// Gives its child exactly `width`, whatever the row offers, and centres it vertically.
pub(crate) struct Fixed {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    width: f64,
}

impl Fixed {
    pub(crate) fn new(width: f64, child: Box<dyn Widget>) -> Fixed {
        let mut base = WidgetBase::new();
        base.v_anchor = VAnchor::CENTER;
        Fixed {
            bounds: Rect::default(),
            children: vec![child],
            base,
            width,
        }
    }
    pub(crate) fn at_top(mut self) -> Fixed {
        self.base.v_anchor = VAnchor::TOP;
        self
    }
}

impl Widget for Fixed {
    crate::widget_common!("Fixed");

    fn layout(&mut self, available: Size) -> Size {
        let child = &mut self.children[0];
        let height = child.layout(Size::new(self.width, available.height)).height;
        let size = Size::new(self.width, height.min(available.height));
        child.layout(size);
        child.set_bounds(Rect::new(0.0, 0.0, size.width, size.height));
        size
    }

    fn paint(&mut self, _ctx: &mut dyn DrawCtx) {}

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

#[test]
fn a_long_label_takes_more_than_its_share() {
    assert_eq!(shares(300.0, &[50.0, 80.0]), [150.0, 150.0]);
    assert_eq!(shares(280.0, &[50.0, 170.0]), [110.0, 170.0]);
    assert_eq!(shares(100.0, &[170.0]), [100.0]);
    assert!(shares(100.0, &[]).is_empty());
}
