//! Reusable identity tiles, wordmarks and card frame.
use crate::kit::{self, accent_color, line, text_centered, text_left};
use crate::kit::{caps, fill_rect, Painted};
use agg_gui::widgets::{FlexColumn, Label};
use agg_gui::{
    Color, DrawCtx, Event, EventResult, HAnchor, Insets, Rect, Size, VAnchor, Widget, WidgetBase,
};
use std::sync::Arc;

pub const STRIP_H: f64 = 38.0;

#[derive(Clone, Copy)]
pub struct Identity {
    pub name: &'static str,
    pub name_split: usize,
    pub tagline: &'static str,
    pub accent: (u8, u8, u8),
    pub icon: char,
}

/// The rounded accent tile with the app's Font Awesome glyph.
pub fn app_icon(entry: &Identity, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
    let font = Arc::clone(font);
    let entry = *entry;
    let size = 56.0;
    Box::new(
        Painted::new(Size::new(size, size), move |ctx, w, _h| {
            paint_icon(ctx, &font, &entry, 0.0, 0.0, w)
        })
        .with_v_anchor(VAnchor::CENTER),
    )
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
    let r = (size * 0.18).round();
    ctx.set_fill_color(Color::rgba(0.0, 0.0, 0.0, 0.10));
    ctx.begin_path();
    ctx.rounded_rect(x + 1.0, y - 2.0, size - 2.0, size - 1.0, r);
    ctx.fill();
    paint_tile(ctx, font, entry, x, y, size, TILE_GLYPH);
}

/// Glyph height over tile side, as the cards draw it.
pub const TILE_GLYPH: f64 = 0.46;

/// The tile without its drop shadow: the accent square, lighter in its top half, with the
/// entry's glyph in white at `glyph` x `size`. Also the source of each app's exported icon.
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

/// The two-tone name over the tagline.
pub fn name_block(entry: &Identity, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
    let entry = *entry;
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

/// Fills the cell's whole slot and draws the line under the version strip.
pub struct CardFrame {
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

const PAD: f64 = 18.0;
pub fn badge_widget(text: String, font: &Arc<agg_gui::text::Font>) -> Box<dyn Widget> {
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

pub const BADGE_H: f64 = 20.0;
const BADGE_FONT: f64 = 9.5;

/// A small outlined capitals label; "Update available" is tinted amber.
pub struct Badge {
    label: String,
    warm: bool,
}

impl Badge {
    pub fn new(text: &str) -> Badge {
        Badge {
            label: caps(text),
            warm: text == "Update available",
        }
    }

    fn width(&self, font: &Arc<agg_gui::text::Font>) -> f64 {
        kit::measure(font, BADGE_FONT, &self.label) + 16.0
    }

    /// Paint with the lower-left corner at (`x`, `y`), at most `max_w` wide.
    pub fn paint(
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
