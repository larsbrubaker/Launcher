//! The banner at the top of the window that offers a newer launcher: "Launcher <version> is
//! available" with Update and dismiss, then the download's progress, then any failure.
//!
//! It is a `Rebuilder` keyed on [`crate::self_update::SelfUpdate::key`], so the buttons change
//! with the state while the progress text and bar are painted live without rebuilding.

use std::sync::Arc;

use agg_gui::widgets::{FlexRow, Rebuilder};
use agg_gui::{HAnchor, Insets, Rect, Size, VAnchor, Widget};

use crate::fonts::fa;
use crate::self_update::{Banner, CURRENT_VERSION};
use crate::state::LauncherState;
use crate::ui::kit::{self, elide, fill_rect, icon_button, primary_button, text_left};
use crate::ui::kit::{outline_button, Painted, BUTTON_H};

const SIDE: f64 = 20.0;

pub fn banner(state: &LauncherState) -> Box<dyn Widget> {
    let s = state.clone();
    let v = state.clone();
    Box::new(
        Rebuilder::new(move || v.self_update().key(), move || build(&s))
            .with_h_anchor(HAnchor::STRETCH),
    )
}

fn build(state: &LauncherState) -> Box<dyn Widget> {
    let banner = state.self_update().banner();
    if banner == Banner::Hidden {
        return Box::new(FlexRow::new().with_fit_width(true));
    }
    let font = Arc::clone(&state.fonts().ui);
    let mut row = FlexRow::new()
        .with_gap(10.0)
        .with_h_anchor(HAnchor::STRETCH)
        .with_background(agg_gui::Color::from_rgb8(0xe4, 0xe9, 0xf2))
        .with_inner_padding(Insets::from_sides(SIDE, SIDE, 8.0, 8.0))
        .add_flex(message(state), 1.0);
    match banner {
        Banner::Available { .. } => {
            let s = state.clone();
            row = row.add(Box::new(
                primary_button("Update", &font).on_click(move || s.update_launcher()),
            ));
        }
        Banner::Failed { .. } => {
            let s = state.clone();
            row = row.add(Box::new(
                outline_button("Try again", &font).on_click(move || s.update_launcher()),
            ));
        }
        _ => {}
    }
    if !matches!(banner, Banner::Working { .. }) {
        let s = state.clone();
        row = row.add(Box::new(
            icon_button(fa::TIMES, "Hide until the launcher restarts", &font)
                .on_click(move || s.dismiss_launcher_update()),
        ));
    }
    Box::new(row)
}

/// The banner's text, and a progress bar while the update downloads; painted from the live
/// state each frame.
fn message(state: &LauncherState) -> Box<dyn Widget> {
    let s = state.clone();
    let font = Arc::clone(&state.fonts().ui);
    let started = std::time::Instant::now();
    Box::new(
        Painted::new(Size::new(0.0, BUTTON_H), move |ctx, w, h| {
            let v = ctx.visuals();
            let (text, fraction, working) = match s.self_update().banner() {
                Banner::Hidden => return,
                Banner::Available { version } => (
                    format!("Launcher {version} is available (you have {CURRENT_VERSION})"),
                    None,
                    false,
                ),
                Banner::Working { phase, fraction } => {
                    (format!("Updating the launcher: {phase}"), fraction, true)
                }
                Banner::Failed { reason } => {
                    (format!("Launcher update failed: {reason}"), None, false)
                }
                Banner::Info { text } => (text, None, false),
            };
            ctx.set_fill_color(v.text_color);
            let icon_w = text_left(ctx, &font, 15.0, &fa::ROCKET.to_string(), 0.0, h / 2.0);
            let x = icon_w + 10.0;
            let text_y = if working { h - 11.0 } else { h / 2.0 };
            let shown = elide(&font, 13.0, &text, w - x);
            text_left(ctx, &font, 13.0, &shown, x, text_y);
            if !working {
                return;
            }
            let (bar_x, bar_w, bar_h) = (x, w - x, 4.0);
            fill_rect(ctx, Rect::new(bar_x, 4.0, bar_w, bar_h), kit::rule(&v));
            let filled = match fraction {
                Some(f) => Rect::new(bar_x, 4.0, bar_w * f.clamp(0.0, 1.0), bar_h),
                None => {
                    // Indeterminate: a block sliding back and forth.
                    let phase = (started.elapsed().as_secs_f64() * 0.8).fract();
                    let pos = if phase < 0.5 {
                        phase * 2.0
                    } else {
                        2.0 - phase * 2.0
                    };
                    let block = bar_w * 0.25;
                    Rect::new(bar_x + (bar_w - block) * pos, 4.0, block, bar_h)
                }
            };
            fill_rect(ctx, filled, kit::ink());
            agg_gui::animation::request_draw_after(std::time::Duration::from_millis(33));
        })
        .stretch()
        .with_v_anchor(VAnchor::CENTER),
    )
}
