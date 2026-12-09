//! The card grid: as many equal columns as fit (one in list view), every card in a row the
//! same height, separated by 1-px rules like a printed table.

use agg_gui::{DrawCtx, Event, EventResult, HAnchor, Rect, Size, Widget, WidgetBase};

use crate::ui::kit;

/// Narrowest a grid column gets before the grid drops a column.
pub const MIN_CARD_W: f64 = 330.0;
pub const CARD_H: f64 = 340.0;
pub const LIST_CARD_H: f64 = 280.0;

pub struct CardGrid {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    list: bool,
    columns: usize,
}

impl CardGrid {
    pub fn new(cards: Vec<Box<dyn Widget>>, list: bool) -> CardGrid {
        let mut base = WidgetBase::new();
        base.h_anchor = HAnchor::STRETCH;
        CardGrid {
            bounds: Rect::default(),
            children: cards,
            base,
            list,
            columns: 1,
        }
    }

    fn card_h(&self) -> f64 {
        if self.list {
            LIST_CARD_H
        } else {
            CARD_H
        }
    }
}

/// Columns that fit `width`.
pub fn columns_for(width: f64, list: bool) -> usize {
    if list {
        1
    } else {
        ((width / MIN_CARD_W).floor() as usize).max(1)
    }
}

impl Widget for CardGrid {
    crate::widget_common!("CardGrid");

    fn layout(&mut self, available: Size) -> Size {
        let width = available.width.max(1.0);
        let cols = columns_for(width, self.list);
        self.columns = cols;
        let rows = self.children.len().div_ceil(cols);
        let card_h = self.card_h();
        let height = rows as f64 * card_h + 1.0;
        for (i, child) in self.children.iter_mut().enumerate() {
            let (row, col) = (i / cols, i % cols);
            let x0 = (width * col as f64 / cols as f64).round();
            let x1 = (width * (col + 1) as f64 / cols as f64).round();
            // Y up: row 0 is at the top.
            let y = height - (row + 1) as f64 * card_h;
            let size = Size::new(x1 - x0, card_h);
            child.layout(size);
            child.set_bounds(Rect::new(x0, y, size.width, size.height));
        }
        Size::new(width, height)
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        let v = ctx.visuals();
        let rule = kit::rule(&v);
        let cols = self.columns.max(1);
        // Every card outlines itself; neighbours' shared edges land on the same pixels.
        for (i, child) in self.children.iter().enumerate() {
            let b = child.bounds();
            let (x0, y0) = (b.x, b.y);
            let top = b.y + b.height - 1.0;
            kit::line(ctx, x0, top, x0 + b.width, top, rule);
            kit::line(ctx, x0, y0, x0 + b.width, y0, rule);
            kit::line(ctx, x0, y0, x0, top, rule);
            let last_in_row = i % cols == cols - 1 || i == self.children.len() - 1;
            if last_in_row {
                let x = b.x + b.width - 1.0;
                kit::line(ctx, x, y0, x, top, rule);
            }
        }
    }

    fn on_event(&mut self, _event: &Event) -> EventResult {
        EventResult::Ignored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_width() {
        assert_eq!(columns_for(300.0, false), 1);
        assert_eq!(columns_for(1400.0, false), 4);
        assert_eq!(columns_for(1400.0, true), 1);
    }
}
