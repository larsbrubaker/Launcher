//! The catalog's body: cards in as many equal columns as fit, or the list's rows in one panel.

use agg_gui::{DrawCtx, Event, EventResult, HAnchor, Rect, Size, Widget, WidgetBase};

use crate::kit;

/// Narrowest a card gets before the grid drops a column.
pub const MIN_CARD_W: f64 = 300.0;
pub const CARD_H: f64 = 154.0;
pub const ROW_H: f64 = 54.0;
const GAP: f64 = 12.0;

pub struct CardGrid {
    bounds: Rect,
    children: Vec<Box<dyn Widget>>,
    base: WidgetBase,
    list: bool,
}

impl CardGrid {
    pub fn new(cards: Vec<Box<dyn Widget>>) -> CardGrid {
        let mut base = WidgetBase::new();
        base.h_anchor = HAnchor::STRETCH;
        CardGrid {
            bounds: Rect::default(),
            children: cards,
            base,
            list: false,
        }
    }

    /// The list view: rows stacked full width.
    pub fn list(rows: Vec<Box<dyn Widget>>) -> CardGrid {
        CardGrid {
            list: true,
            ..Self::new(rows)
        }
    }
}

/// Columns that fit `width`.
pub fn columns_for(width: f64) -> usize {
    (((width + GAP) / (MIN_CARD_W + GAP)).floor() as usize).max(1)
}

impl Widget for CardGrid {
    crate::widget_common!("CardGrid");

    fn layout(&mut self, available: Size) -> Size {
        let width = available.width.max(1.0);
        let (cols, cell_h, gap) = if self.list {
            (1, ROW_H, 0.0)
        } else {
            (columns_for(width), CARD_H, GAP)
        };
        let rows = self.children.len().div_ceil(cols) as f64;
        let height = rows * cell_h + (rows - 1.0).max(0.0) * gap;
        let step = (width + gap) / cols as f64;
        for (i, child) in self.children.iter_mut().enumerate() {
            let (row, col) = ((i / cols) as f64, (i % cols) as f64);
            let x0 = (step * col).round();
            let x1 = (step * (col + 1.0) - gap).round();
            // Y up: row 0 is at the top.
            let y = height - row * (cell_h + gap) - cell_h;
            let size = Size::new(x1 - x0, cell_h);
            child.layout(size);
            child.set_bounds(Rect::new(x0, y, size.width, size.height));
        }
        Size::new(width, height)
    }

    fn paint(&mut self, ctx: &mut dyn DrawCtx) {
        if !self.list {
            return;
        }
        kit::panel(ctx, self.bounds.width, self.bounds.height, 6.0);
        for row in self.children.iter().skip(1) {
            let top = row.bounds().y + ROW_H;
            kit::line(ctx, 1.0, top, self.bounds.width - 1.0, top, kit::hairline());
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
        assert_eq!(columns_for(300.0), 1);
        // The launcher's smallest and normal windows, less the side margins.
        assert_eq!(columns_for(960.0), 3);
        assert_eq!(columns_for(1120.0), 3);
        assert_eq!(columns_for(1400.0), 4);
    }
}
