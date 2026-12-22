//! Building blocks the launcher's widgets share: the `Widget` boilerplate macro, text
//! helpers, the button looks, and [`Painted`], a leaf widget that draws with a closure.

use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::widgets::{Button, ButtonTheme, Label};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, Insets, Rect, Size, VAnchor, Widget, WidgetBase,
};

/// Implements the `Widget` methods every custom widget here shares. The struct needs fields
/// `bounds: Rect`, `children: Vec<Box<dyn Widget>>` and `base: WidgetBase`.
#[macro_export]
macro_rules! widget_common {
    ($name:literal) => {
        fn type_name(&self) -> &'static str {
            $name
        }
        fn as_any(&self) -> Option<&dyn std::any::Any> {
            Some(self)
        }
        fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
            Some(self)
        }
        fn bounds(&self) -> agg_gui::Rect {
            self.bounds
        }
        fn set_bounds(&mut self, bounds: agg_gui::Rect) {
            self.bounds = bounds;
        }
        fn children(&self) -> &[Box<dyn agg_gui::Widget>] {
            &self.children
        }
        fn children_mut(&mut self) -> &mut Vec<Box<dyn agg_gui::Widget>> {
            &mut self.children
        }
        fn margin(&self) -> agg_gui::Insets {
            self.base.margin
        }
        fn h_anchor(&self) -> agg_gui::HAnchor {
            self.base.h_anchor
        }
        fn v_anchor(&self) -> agg_gui::VAnchor {
            self.base.v_anchor
        }
        fn min_size(&self) -> agg_gui::Size {
            self.base.min_size
        }
        fn max_size(&self) -> agg_gui::Size {
            self.base.max_size
        }
        fn widget_base(&self) -> Option<&agg_gui::WidgetBase> {
            Some(&self.base)
        }
        fn widget_base_mut(&mut self) -> Option<&mut agg_gui::WidgetBase> {
            Some(&mut self.base)
        }
    };
}

/// The paper background behind everything.
pub fn paper(v: &agg_gui::Visuals) -> Color {
    if v.is_dark() {
        v.bg_color
    } else {
        Color::from_rgb8(0xf1, 0xf0, 0xec)
    }
}

/// Borders of cards and panels, and the lines under the header and over the status bar.
pub fn rule(v: &agg_gui::Visuals) -> Color {
    if v.is_dark() {
        v.separator
    } else {
        Color::from_rgb8(0xd5, 0xd3, 0xcc)
    }
}

/// Lines between the rows inside a white panel, lighter than its border.
pub fn hairline() -> Color {
    Color::from_rgb8(0xe6, 0xe4, 0xde)
}

pub fn ink() -> Color {
    Color::from_rgb8(0x14, 0x14, 0x14)
}

/// The one accent: links, and buttons that get something the user doesn't have yet.
pub fn blue() -> Color {
    Color::from_rgb8(0x0b, 0x5c, 0xad)
}

/// Something went wrong.
pub fn red() -> Color {
    Color::from_rgb8(0xb0, 0x24, 0x24)
}

/// `color` as text on white: darkened until it reaches the 4.5:1 contrast small text needs.
pub fn readable(color: Color) -> Color {
    fn luminance(c: Color) -> f32 {
        let l = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    }
    let mut c = color;
    while 1.05 / (luminance(c) + 0.05) < 4.5 {
        c = c.lerp(Color::black(), 0.04);
    }
    c
}

pub fn accent_color(rgb: (u8, u8, u8)) -> Color {
    Color::from_rgb8(rgb.0, rgb.1, rgb.2)
}

/// Draw `text` with its left edge at `x`, glyphs centred on `cy`; returns the width.
pub fn text_left(
    ctx: &mut dyn DrawCtx,
    font: &Arc<Font>,
    size: f64,
    text: &str,
    x: f64,
    cy: f64,
) -> f64 {
    ctx.set_font(Arc::clone(font));
    ctx.set_font_size(size);
    match ctx.measure_text(text) {
        Some(m) => {
            ctx.fill_text(text, x, cy - (m.ascent - m.descent) / 2.0);
            m.width
        }
        None => 0.0,
    }
}

/// Draw `text` centred on (`cx`, `cy`).
pub fn text_centered(
    ctx: &mut dyn DrawCtx,
    font: &Arc<Font>,
    size: f64,
    text: &str,
    cx: f64,
    cy: f64,
) {
    ctx.set_font(Arc::clone(font));
    ctx.set_font_size(size);
    if let Some(m) = ctx.measure_text(text) {
        ctx.fill_text(text, cx - m.width / 2.0, cy - (m.ascent - m.descent) / 2.0);
    }
}

/// Width of `text` at `size` (layout passes, no draw context).
pub fn measure(font: &Arc<Font>, size: f64, text: &str) -> f64 {
    agg_gui::measure_text_metrics(font, text, size).width
}

/// `text` cut to fit `width`, with an ellipsis when cut.
pub fn elide(font: &Arc<Font>, size: f64, text: &str, width: f64) -> String {
    if measure(font, size, text) <= width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if measure(font, size, &candidate) <= width {
            return candidate;
        }
    }
    String::new()
}

/// `text` cut from its start to fit `width`: the end of a path tells more than its start.
pub fn elide_start(font: &Arc<Font>, size: f64, text: &str, width: f64) -> String {
    if measure(font, size, text) <= width {
        return text.to_owned();
    }
    for (i, _) in text.char_indices().skip(1) {
        let candidate = format!("…{}", &text[i..]);
        if measure(font, size, &candidate) <= width {
            return candidate;
        }
    }
    String::new()
}

/// Height of a button in a card, and of one in the toolbar or a list row.
pub const BUTTON_H: f64 = 36.0;
pub const SMALL_BUTTON_H: f64 = 34.0;
pub const BUTTON_FONT: f64 = 13.0;
pub const RADIUS: f64 = 4.0;

fn theme(background: Color, hovered: Color, pressed: Color, label: Color) -> ButtonTheme {
    ButtonTheme {
        background,
        background_hovered: hovered,
        background_pressed: pressed,
        label_color: label,
        border_radius: RADIUS,
        focus_ring_color: Color::rgba(0.04, 0.36, 0.68, 0.7),
        focus_ring_width: 2.0,
    }
}

/// Set the button's label in the bold face. Last: other builders make the label anew.
fn bold(mut button: Button) -> Button {
    let label = button.children_mut().first_mut();
    if let Some(label) = label
        .and_then(|c| c.as_any_mut())
        .and_then(|c| c.downcast_mut::<Label>())
    {
        label.set_bold(true);
    }
    button
}

fn outlined(label: &str, font: &Arc<Font>) -> Button {
    // A subtle button with no `active_fn` counts as active (accent fill), hence `|| false`.
    Button::new(label, Arc::clone(font))
        .with_font_size(BUTTON_FONT)
        .with_theme(theme(Color::white(), Color::white(), Color::white(), ink()))
        .with_subtle()
        .with_outlined()
        .with_active_fn(|| false)
}

/// `height` tall, and never too narrow for `label` and some room at its sides.
fn room(label: &str, font: &Arc<Font>, height: f64) -> Size {
    Size::new((measure(font, BUTTON_FONT, label) + 30.0).ceil(), height)
}

/// White, outlined: for what the user can already do, such as opening an installed app.
pub fn outline_button(label: &str, font: &Arc<Font>) -> Button {
    bold(outlined(label, font).with_min_size(room(label, font, BUTTON_H)))
}

/// White, outlined, regular weight: the toolbar's and the details' lesser controls.
pub fn quiet_button(label: &str, font: &Arc<Font>) -> Button {
    outlined(label, font).with_min_size(room(label, font, SMALL_BUTTON_H))
}

/// Solid blue: for getting something new.
pub fn primary_button(label: &str, font: &Arc<Font>) -> Button {
    bold(
        Button::new(label, Arc::clone(font))
            .with_font_size(BUTTON_FONT)
            .with_theme(theme(
                blue(),
                Color::from_rgb8(0x0a, 0x4f, 0x95),
                Color::from_rgb8(0x08, 0x3f, 0x78),
                Color::white(),
            ))
            .with_min_size(room(label, font, BUTTON_H)),
    )
}

/// Blue text with no box until the pointer is over it.
pub fn link_button(label: &str, font: &Arc<Font>) -> Button {
    let tint = |a| Color::rgba(0.04, 0.36, 0.68, a);
    Button::new(label, Arc::clone(font))
        .with_font_size(BUTTON_FONT)
        .with_theme(theme(Color::transparent(), tint(0.08), tint(0.16), blue()))
        .with_compact()
}

/// "0.1 → 0.2", with an arrow the font has.
pub fn from_to(from: &str, to: &str) -> String {
    format!("{from} {} {to}", crate::fonts::fa::LONG_ARROW)
}

/// Room on both sides of a header tab's label.
pub const TAB_PAD: f64 = 16.0;

/// A header tab: plain words, bold for the open one.
pub fn tab_button(label: &str, on: bool, font: &Arc<Font>) -> Button {
    let tint = |a| Color::rgba(0.08, 0.08, 0.08, a);
    let button = Button::new(label, Arc::clone(font))
        .with_font_size(BUTTON_FONT)
        .with_theme(theme(Color::transparent(), tint(0.05), tint(0.1), ink()));
    let width = tab_width(label, font);
    let button = button.with_min_size(Size::new(width, SMALL_BUTTON_H));
    if on {
        bold(button)
    } else {
        button
    }
}

pub fn tab_width(label: &str, font: &Arc<Font>) -> f64 {
    (measure(font, BUTTON_FONT, label) + 2.0 * TAB_PAD).ceil()
}

/// Square icon-only outlined button. An icon alone does not say what it does, so the tooltip
/// is required.
pub fn icon_button(icon: char, tooltip: &str, font: &Arc<Font>) -> Button {
    outlined(&icon.to_string(), font)
        .with_tooltip(tooltip)
        .with_compact()
        .with_min_size(Size::new(BUTTON_H, BUTTON_H))
}

/// One line of text, cut with an ellipsis where the room ends. `None` is the theme's dim text.
pub fn text_line(
    font: &Arc<Font>,
    size: f64,
    height: f64,
    text: impl Into<String>,
    color: Option<Color>,
) -> Painted {
    let (font, text) = (Arc::clone(font), text.into());
    let mut cut: Option<(f64, String)> = None;
    Painted::new(Size::new(0.0, height), move |ctx, w, h| {
        if cut.as_ref().is_none_or(|(width, _)| *width != w) {
            cut = Some((w, elide(&font, size, &text, w)));
        }
        let shown = cut.as_ref().map_or("", |(_, t)| t.as_str());
        ctx.set_fill_color(color.unwrap_or(ctx.visuals().text_dim));
        text_left(ctx, &font, size, shown, 0.0, h / 2.0);
    })
    .stretch()
}

/// A rounded, bordered panel over the whole of `w` x `h`.
pub fn panel(ctx: &mut dyn DrawCtx, w: f64, h: f64, radius: f64) {
    let rule = rule(&ctx.visuals());
    ctx.set_fill_color(Color::white());
    ctx.begin_path();
    ctx.rounded_rect(0.0, 0.0, w, h, radius);
    ctx.fill();
    ctx.set_stroke_color(rule);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.rounded_rect(0.5, 0.5, w - 1.0, h - 1.0, radius);
    ctx.stroke();
}

type PaintFn = Box<dyn FnMut(&mut dyn DrawCtx, f64, f64)>;

/// A leaf widget of a fixed height (and a fixed width unless stretched) that draws itself
/// with a closure given the context, width and height.
pub struct Painted {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    size: Size,
    painter: PaintFn,
}

impl Painted {
    pub fn new(size: Size, painter: impl FnMut(&mut dyn DrawCtx, f64, f64) + 'static) -> Painted {
        Painted {
            bounds: Rect::default(),
            children: Vec::new(),
            base: WidgetBase::new(),
            size,
            painter: Box::new(painter),
        }
    }

    pub fn stretch(mut self) -> Painted {
        self.base.h_anchor = HAnchor::STRETCH;
        self
    }

    pub fn with_margin(mut self, m: Insets) -> Painted {
        self.base.margin = m;
        self
    }

    pub fn with_v_anchor(mut self, v: VAnchor) -> Painted {
        self.base.v_anchor = v;
        self
    }
}

impl Widget for Painted {
    widget_common!("Painted");

    fn layout(&mut self, available: Size) -> Size {
        let width = if self.base.h_anchor.is_stretch() {
            available.width
        } else {
            self.size.width.min(available.width)
        };
        Size::new(width, self.size.height)
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let (w, h) = (self.bounds.width, self.bounds.height);
        (self.painter)(ctx, w, h);
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

/// Fill `rect` with `color`.
pub fn fill_rect(ctx: &mut dyn DrawCtx, rect: Rect, color: Color) {
    ctx.set_fill_color(color);
    ctx.begin_path();
    ctx.rect(rect.x, rect.y, rect.width, rect.height);
    ctx.fill();
}

/// A 1-px line from (x0, y0) to (x1, y1), snapped to the pixel centre.
pub fn line(ctx: &mut dyn DrawCtx, x0: f64, y0: f64, x1: f64, y1: f64, color: Color) {
    ctx.set_stroke_color(color);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(x0.floor() + 0.5, y0.floor() + 0.5);
    ctx.line_to(x1.floor() + 0.5, y1.floor() + 0.5);
    ctx.stroke();
}

/// "2026-12-08" → "Dec 8, 2026".
pub fn pretty_date(iso: &str) -> Option<String> {
    let mut parts = iso.split('-');
    let year = parts.next()?;
    let month: usize = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    Some(format!(
        "{} {day}, {year}",
        MONTHS.get(month.checked_sub(1)?)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(pretty_date("2026-12-08").as_deref(), Some("Dec 8, 2026"));
        assert_eq!(pretty_date("2026-13-01"), None);
        assert_eq!(pretty_date("junk"), None);
    }

    #[test]
    fn long_text_keeps_the_end_that_matters() {
        let font = Arc::new(agg_gui::fonts::standard_ui_font());
        let path = r"C:\Program Files\MatterHackers\PrintFarmStation";
        let width = 160.0;
        let start = elide(&font, 13.0, path, width);
        let end = elide_start(&font, 13.0, path, width);
        assert!(start.starts_with("C:") && start.ends_with('…'), "{start}");
        assert!(end.starts_with('…') && end.ends_with("Station"), "{end}");
        for text in [start, end] {
            assert!(measure(&font, 13.0, &text) <= width, "{text}");
        }
        assert_eq!(elide_start(&font, 13.0, "short", width), "short");
    }

    #[test]
    fn light_accents_are_darkened_until_they_can_be_read() {
        let orange = accent_color((240, 122, 30));
        let ink = readable(orange);
        assert!(ink.r < orange.r && ink.r > ink.b, "still orange, darker");
        assert_eq!(readable(blue()), blue(), "dark enough already");
    }
}
