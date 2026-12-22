//! The details window: everything the launcher knows about one app, over the dimmed catalog.
//! It is as tall as its content, up to the window's height, and then the middle scrolls.
use crate::card::{self, Action, Buttons, Fixed, Look, Tone};
use crate::fonts::{fa, Fonts};
use crate::kit::{self, text_left, text_line, Painted};
use crate::Catalog;
use agg_gui::widgets::{Container, FlexColumn, FlexRow, Label, Rebuilder, ScrollView};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, Insets, Key, Rect, Size, VAnchor, Widget,
    WidgetBase,
};
use std::{
    cell::Cell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    sync::Arc,
};

/// What the details add to an app's [`Look`]. Leave out what isn't known; nothing is shown for it.
#[derive(Clone, Default)]
pub struct Details {
    pub headline: String,
    /// Who makes it.
    pub by: String,
    /// Needs the user's attention, above everything else: why an update failed, or a question.
    pub notice: Option<Notice>,
    pub parts: Vec<Part>,
    /// Over the facts and tools: "On this PC" unless the host says otherwise.
    pub facts_title: Option<&'static str>,
    /// Name and value: versions, dates, sizes, the folder.
    pub facts: Vec<(&'static str, String)>,
    /// What can be done with this PC's copy.
    pub tools: Vec<Action>,
    /// Pages that open in the browser.
    pub links: Vec<Action>,
}

#[derive(Clone)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub tone: Tone,
    pub actions: Vec<Action>,
}

/// A headed part of the text.
#[derive(Clone)]
pub struct Part {
    pub title: String,
    pub body: Body,
}

#[derive(Clone)]
pub enum Body {
    Text(String),
    /// A title and a sentence each.
    Features(Vec<(String, String)>),
}

impl Part {
    pub fn text(title: impl Into<String>, text: impl Into<String>) -> Part {
        Part {
            title: title.into(),
            body: Body::Text(text.into()),
        }
    }
}

/// Which app's details are open. The host keeps it, so it can open them too.
pub struct Shown<E: 'static> {
    entry: Cell<Option<&'static E>>,
    scroll: Rc<Cell<f64>>,
}

impl<E> Default for Shown<E> {
    fn default() -> Self {
        Shown {
            entry: Cell::new(None),
            scroll: Rc::default(),
        }
    }
}

impl<E> Shown<E> {
    pub fn open(&self, entry: &'static E) {
        self.entry.set(Some(entry));
        self.scroll.set(0.0);
        agg_gui::animation::request_draw();
    }
    pub fn close(&self) {
        self.entry.set(None);
        agg_gui::animation::request_draw();
    }
    pub fn entry(&self) -> Option<&'static E> {
        self.entry.get()
    }
}

const WIDTH: f64 = 880.0;
/// Kept between the panel and the window's edges.
const MARGIN: f64 = 32.0;
const SIDE: f64 = 24.0;
const FACTS_W: f64 = 290.0;
const HEADER_H: f64 = 116.0;
const FOOTER_H: f64 = 50.0;

/// The layer the details open in. Nothing behind it can be used until it closes.
pub(crate) struct Sheet<C: Catalog> {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    state: C,
}

impl<C: Catalog> Sheet<C> {
    pub(crate) fn new(state: &C) -> Sheet<C> {
        let (s, v) = (state.clone(), state.clone());
        let content = Rebuilder::new(
            move || {
                let mut h = DefaultHasher::new();
                if let Some(e) = v.shown().entry() {
                    std::ptr::from_ref(e).hash(&mut h);
                    v.entry_version(e).hash(&mut h);
                }
                h.finish()
            },
            move || match s.shown().entry() {
                Some(e) => Box::new(Page::new(&s, e)),
                None => Box::new(FlexRow::new().with_fit_width(true)),
            },
        );
        Sheet {
            bounds: Rect::default(),
            children: vec![Box::new(content)],
            base: WidgetBase::new(),
            state: state.clone(),
        }
    }
    fn showing(&self) -> bool {
        self.state.shown().entry().is_some()
    }
}

impl<C: Catalog> Widget for Sheet<C> {
    crate::widget_common!("DetailsSheet");

    fn is_visible(&self) -> bool {
        self.showing()
    }
    fn has_active_modal(&self) -> bool {
        self.showing()
    }

    fn layout(&mut self, available: Size) -> Size {
        if !self.showing() {
            return Size::ZERO;
        }
        let room = Size::new(
            (available.width - 2.0 * MARGIN).clamp(0.0, WIDTH),
            (available.height - 2.0 * MARGIN).max(0.0),
        );
        let child = &mut self.children[0];
        let size = child.layout(room);
        child.set_bounds(Rect::new(
            ((available.width - size.width) / 2.0).round(),
            ((available.height - size.height) / 2.0).round(),
            size.width,
            size.height,
        ));
        available
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let all = Rect::new(0.0, 0.0, self.bounds.width, self.bounds.height);
        kit::fill_rect(ctx, all, Color::rgba(0.08, 0.08, 0.08, 0.45));
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        match event {
            Event::KeyDown {
                key: Key::Escape, ..
            } => self.state.shown().close(),
            Event::MouseDown { pos, .. } => {
                let p = self.children[0].bounds();
                let inside =
                    (p.x..p.x + p.width).contains(&pos.x) && (p.y..p.y + p.height).contains(&pos.y);
                if !inside {
                    self.state.shown().close();
                }
            }
            Event::MouseUp { .. }
            | Event::MouseWheel { .. }
            | Event::KeyDown { .. }
            | Event::KeyUp { .. } => {}
            _ => return EventResult::Ignored,
        }
        // What the page didn't use must not reach the catalog behind it.
        EventResult::Consumed
    }
}

/// The white panel: a header, the scrolling middle, and the links.
struct Page {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
}

const MIDDLE: usize = 1;

impl Page {
    fn new<C: Catalog>(state: &C, entry: &'static C::Entry) -> Page {
        let (fonts, look, details) = (state.fonts(), state.look(entry), state.details(entry));
        let s = state.clone();
        let close = move || s.shown().close();
        let middle = ScrollView::new(middle(&details, fonts))
            .horizontal(false)
            .with_offset_cell(Rc::clone(&state.shown().scroll));
        let mut children = vec![
            header(&look, &details, fonts, close),
            Box::new(middle) as Box<dyn Widget>,
        ];
        if !details.links.is_empty() {
            children.push(footer(&details, fonts));
        }
        Page {
            bounds: Rect::default(),
            children,
            base: WidgetBase::new(),
        }
    }
}

impl Widget for Page {
    crate::widget_common!("Details");

    fn layout(&mut self, available: Size) -> Size {
        let width = available.width;
        let mut heights = vec![HEADER_H, 0.0, FOOTER_H];
        heights.truncate(self.children.len());
        let fixed: f64 = heights.iter().sum();
        let room = (available.height - fixed).max(0.0);
        let middle = &mut self.children[MIDDLE];
        middle.layout(Size::new(width, room));
        heights[MIDDLE] = middle.children()[0].bounds().height.min(room);
        let height = fixed + heights[MIDDLE];
        let mut top = height;
        for (child, h) in self.children.iter_mut().zip(heights) {
            top -= h;
            child.layout(Size::new(width, h));
            child.set_bounds(Rect::new(0.0, top, width, h));
        }
        Size::new(width, height)
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let (w, h) = (self.bounds.width, self.bounds.height);
        kit::panel(ctx, w, h, 8.0);
        let rule = kit::rule(&ctx.visuals());
        let middle = self.children[MIDDLE].bounds();
        kit::line(
            ctx,
            0.0,
            middle.y + middle.height,
            w,
            middle.y + middle.height,
            rule,
        );
        if self.children.len() > MIDDLE + 1 {
            kit::line(ctx, 0.0, middle.y, w, middle.y, rule);
        }
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

fn header(
    look: &Look,
    details: &Details,
    fonts: &Fonts,
    close: impl Fn() + 'static,
) -> Box<dyn Widget> {
    let mut words = FlexColumn::new()
        .with_gap(0.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::CENTER)
        .add(Box::new(card::wordmark(&look.identity, fonts, 25.0, 34.0)));
    if !details.headline.is_empty() {
        let ink = Some(kit::ink());
        words = words.add(Box::new(text_line(
            &fonts.ui,
            14.0,
            22.0,
            &details.headline,
            ink,
        )));
    }
    let by = format!("By {}", details.by);
    words = words.add(Box::new(text_line(&fonts.ui, 13.0, 20.0, by, None)));
    let mut row = FlexRow::new()
        .with_gap(18.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(SIDE, 16.0, 20.0, 20.0))
        .add(Box::new(card::icon(look, fonts, 76.0)))
        .add_flex(Box::new(words), 1.0);
    if look.live.is_some() || !look.actions.is_empty() {
        let buttons = card::actions(look, fonts, Buttons::Trailing);
        let width = card::actions_width(look, fonts);
        row = row.add(Box::new(Fixed::new(width, buttons)));
    } else {
        let note = text_line(&fonts.ui, 13.0, 20.0, &look.state, None);
        row = row.add(Box::new(Fixed::new(140.0, Box::new(note))));
    }
    let times = kit::tab_button(&fa::TIMES.to_string(), false, &fonts.ui)
        .with_font_size(17.0)
        .with_tooltip("Close")
        .with_min_size(Size::new(36.0, 36.0))
        .with_v_anchor(VAnchor::CENTER);
    Box::new(row.add(Box::new(times.on_click(close))))
}

fn middle(details: &Details, fonts: &Fonts) -> Box<dyn Widget> {
    let mut left = FlexColumn::new()
        .with_gap(20.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_v_anchor(VAnchor::TOP);
    if let Some(notice) = &details.notice {
        left = left.add(notice_box(notice, fonts));
    }
    for part in &details.parts {
        left = left.add(part_block(part, fonts));
    }
    let mut row = FlexRow::new()
        .with_gap(36.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(SIDE, SIDE, SIDE, SIDE))
        .add_flex(Box::new(left), 1.0);
    if !details.facts.is_empty() || !details.tools.is_empty() {
        let facts = Fixed::new(FACTS_W, facts_box(details, fonts)).at_top();
        row = row.add(Box::new(facts));
    }
    Box::new(row)
}

fn heading(text: &str, fonts: &Fonts) -> Box<dyn Widget> {
    Box::new(text_line(&fonts.bold, 16.0, 26.0, text, Some(kit::ink())))
}

fn paragraph(text: &str, size: f64, dim: bool, fonts: &Fonts) -> Label {
    Label::new(text, Arc::clone(&fonts.ui))
        .with_font_size(size)
        .with_dim(dim)
        .with_wrap(true)
        .with_line_spacing(1.15)
        .with_h_anchor(HAnchor::STRETCH)
}

fn stack() -> FlexColumn {
    FlexColumn::new()
        .with_gap(4.0)
        .with_h_anchor(HAnchor::STRETCH)
}

fn part_block(part: &Part, fonts: &Fonts) -> Box<dyn Widget> {
    let mut column = stack().add(heading(&part.title, fonts));
    match &part.body {
        Body::Text(text) => column = column.add(Box::new(paragraph(text, 14.0, false, fonts))),
        Body::Features(features) => {
            for (title, text) in features {
                let feature = FlexColumn::new()
                    .with_gap(2.0)
                    .with_h_anchor(HAnchor::STRETCH)
                    .with_inner_padding(Insets::from_sides(0.0, 0.0, 5.0, 7.0))
                    .add(Box::new(
                        paragraph(title, 14.0, false, fonts).with_bold(true),
                    ))
                    .add(Box::new(paragraph(text, 13.0, true, fonts)));
                column = column.add(Box::new(feature)).add(Box::new(rule_line()));
            }
        }
    }
    Box::new(column)
}

fn rule_line() -> Painted {
    Painted::new(Size::new(0.0, 1.0), |ctx, w, h| {
        kit::fill_rect(ctx, Rect::new(0.0, 0.0, w, h), kit::hairline())
    })
    .stretch()
}

fn boxed(fill: Color, content: FlexColumn) -> Box<dyn Widget> {
    Box::new(
        Container::new()
            .with_fit_height(true)
            .with_background(fill)
            .with_corner_radius(6.0)
            .with_inner_padding(Insets::from_sides(18.0, 18.0, 14.0, 16.0))
            .with_h_anchor(HAnchor::STRETCH)
            .add(Box::new(content)),
    )
}

fn notice_box(notice: &Notice, fonts: &Fonts) -> Box<dyn Widget> {
    let fill = match notice.tone {
        Tone::Problem => Color::from_rgb8(0xfb, 0xea, 0xe8),
        _ => Color::from_rgb8(0xe4, 0xee, 0xf8),
    };
    let ink = notice.tone.color().unwrap_or(kit::ink());
    let mut column = stack()
        .with_gap(6.0)
        .add(Box::new(text_line(
            &fonts.bold,
            15.0,
            24.0,
            &notice.title,
            Some(ink),
        )))
        .add(Box::new(paragraph(&notice.text, 13.0, false, fonts)));
    if !notice.actions.is_empty() {
        let mut row = FlexRow::new()
            .with_gap(8.0)
            .with_fit_width(true)
            .with_margin(Insets::from_sides(0.0, 0.0, 6.0, 0.0));
        for action in &notice.actions {
            row = row.add(Box::new(action.button(&fonts.ui)));
        }
        column = column.add(Box::new(row));
    }
    boxed(fill, column)
}

fn facts_box(details: &Details, fonts: &Fonts) -> Box<dyn Widget> {
    let title = details.facts_title.unwrap_or("On this PC");
    let mut column = stack().with_gap(0.0).add(heading(title, fonts));
    for (name, value) in &details.facts {
        column = column.add(Box::new(fact(name, value, fonts)));
    }
    for action in &details.tools {
        let run = Rc::clone(&action.run);
        column = column.add(Box::new(
            kit::quiet_button(&action.label, &fonts.ui)
                .with_h_anchor(HAnchor::STRETCH)
                .with_margin(Insets::from_sides(0.0, 0.0, 10.0, 0.0))
                .on_click(move || run()),
        ));
    }
    boxed(kit::paper(&agg_gui::current_visuals()), column)
}

fn fact(name: &'static str, value: &str, fonts: &Fonts) -> Painted {
    let (ui, bold, value) = (
        Arc::clone(&fonts.ui),
        Arc::clone(&fonts.bold),
        value.to_owned(),
    );
    Painted::new(Size::new(0.0, 33.0), move |ctx, w, h| {
        let v = ctx.visuals();
        ctx.set_fill_color(v.text_dim);
        let name_w = text_left(ctx, &ui, 13.0, name, 0.0, h / 2.0);
        let shown = kit::elide_start(&bold, 13.0, &value, w - name_w - 12.0);
        let x = w - kit::measure(&bold, 13.0, &shown);
        ctx.set_fill_color(v.text_color);
        text_left(ctx, &bold, 13.0, &shown, x, h / 2.0);
        kit::line(ctx, 0.0, 0.0, w, 0.0, kit::rule(&v));
    })
    .stretch()
}

fn footer(details: &Details, fonts: &Fonts) -> Box<dyn Widget> {
    let mut row = FlexRow::new()
        .with_gap(12.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_inner_padding(Insets::from_sides(SIDE - 4.0, SIDE, 12.0, 12.0));
    for link in &details.links {
        let run = Rc::clone(&link.run);
        let button = kit::link_button(&link.label, &fonts.ui);
        row = row.add(Box::new(
            button
                .with_v_anchor(VAnchor::CENTER)
                .on_click(move || run()),
        ));
    }
    let font = Arc::clone(&fonts.ui);
    let note = Painted::new(Size::new(0.0, 26.0), move |ctx, w, h| {
        let text = "Links open in your browser";
        let x = w - kit::measure(&font, 12.0, text);
        ctx.set_fill_color(ctx.visuals().text_dim);
        text_left(ctx, &font, 12.0, text, x, h / 2.0);
    });
    Box::new(row.add_flex(Box::new(note.stretch()), 1.0))
}
