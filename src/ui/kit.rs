//! Building blocks the launcher's widgets share: the `Widget` boilerplate macro, text
//! helpers, the button looks, and [`Painted`], a leaf widget that draws with a closure.

use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::widgets::{Button, ButtonTheme};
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

/// Grid lines and card borders.
pub fn rule(v: &agg_gui::Visuals) -> Color {
    if v.is_dark() {
        v.separator
    } else {
        Color::from_rgb8(0xc9, 0xc7, 0xc0)
    }
}

pub fn ink() -> Color {
    Color::from_rgb8(0x14, 0x14, 0x14)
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

/// Letter-spaced capitals, the ArtCraft-style label look ("OPEN", "GITHUB").
pub fn caps(text: &str) -> String {
    let upper = text.to_uppercase();
    let mut out = String::with_capacity(upper.len() * 2);
    for (i, c) in upper.chars().enumerate() {
        if i > 0 && c != ' ' {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

/// Height of every action button.
pub const BUTTON_H: f64 = 34.0;
pub const BUTTON_FONT: f64 = 11.5;

/// Outlined, square-cornered secondary button.
pub fn outline_button(label: &str, font: &Arc<Font>) -> Button {
    // Theme first: `with_theme` rebuilds the label in the theme's (white) colour, and
    // `with_subtle` then recolours it to the text colour. A subtle button with no
    // `active_fn` counts as active (accent fill), hence the `|| false`.
    Button::new(caps(label), Arc::clone(font))
        .with_font_size(BUTTON_FONT)
        .with_theme(ButtonTheme {
            border_radius: 0.0,
            ..ButtonTheme::default()
        })
        .with_subtle()
        .with_outlined()
        .with_active_fn(|| false)
        .with_min_size(Size::new(0.0, BUTTON_H))
}

/// Solid black primary button.
pub fn primary_button(label: &str, font: &Arc<Font>) -> Button {
    let ink = ink();
    Button::new(caps(label), Arc::clone(font))
        .with_font_size(BUTTON_FONT)
        .with_theme(ButtonTheme {
            background: ink,
            background_hovered: Color::from_rgb8(0x3a, 0x3a, 0x3a),
            background_pressed: Color::from_rgb8(0x00, 0x00, 0x00),
            label_color: Color::white(),
            border_radius: 0.0,
            focus_ring_color: Color::rgba(0.0, 0.0, 0.0, 0.4),
            focus_ring_width: 2.0,
        })
        .with_min_size(Size::new(0.0, BUTTON_H))
}

/// Square icon-only outlined button. An icon alone does not say what it does, so the tooltip
/// is required.
pub fn icon_button(icon: char, tooltip: &str, font: &Arc<Font>) -> Button {
    Button::new(icon.to_string(), Arc::clone(font))
        .with_tooltip(tooltip)
        .with_font_size(13.0)
        .with_theme(ButtonTheme {
            border_radius: 0.0,
            ..ButtonTheme::default()
        })
        .with_subtle()
        .with_outlined()
        .with_active_fn(|| false)
        .with_compact()
        .with_min_size(Size::new(BUTTON_H + 2.0, BUTTON_H))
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
    fn caps_spaces_letters() {
        assert_eq!(caps("ok"), "O\u{2009}K");
    }
}
