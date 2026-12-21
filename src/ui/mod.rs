//! The public catalog supplies its own cards, table, banner and batch actions.
pub mod banner;
pub mod card;
pub mod table;
pub use launcher_kit::{build_root, grid, kit};

use crate::{
    catalog::{AppEntry, Section},
    state::LauncherState,
    store::SortMode,
    Fonts,
};
use agg_gui::widgets::{FlexRow, Rebuilder};
use agg_gui::Widget;
use kit::{outline_button, primary_button};
use std::sync::Arc;

impl launcher_kit::Catalog for LauncherState {
    type Entry = AppEntry;
    fn brand(&self) -> (&'static str, char) {
        ("Rust Apps", crate::fonts::fa::ROCKET)
    }
    fn fonts(&self) -> &Fonts {
        self.fonts()
    }
    fn sections(&self) -> &'static [&'static str] {
        &["Apps", "Libraries"]
    }
    fn section_index(&self) -> usize {
        usize::from(self.section() == Section::Libraries)
    }
    fn select_section(&self, index: usize) {
        self.set_section(if index == 0 {
            Section::Apps
        } else {
            Section::Libraries
        })
    }
    fn refresh(&self) {
        self.refresh()
    }
    fn set_search(&self, text: &str) {
        self.set_search(text)
    }
    fn sort(&self) -> SortMode {
        self.sort()
    }
    fn set_sort(&self, sort: SortMode) {
        self.set_sort(sort)
    }
    fn list_view(&self) -> bool {
        self.list_view()
    }
    fn set_list_view(&self, list: bool) {
        self.set_list_view(list)
    }
    fn grid_version(&self) -> u64 {
        self.grid_version()
    }
    fn visible_entries(&self) -> Vec<&'static AppEntry> {
        self.visible_entries()
    }
    fn card(&self, e: &'static AppEntry) -> Box<dyn Widget> {
        card::card(self, e)
    }
    fn table_header(&self) -> Option<(Box<dyn Widget>, f64)> {
        Some((table::header(self), table::HEADER_H))
    }
    fn row(&self, e: &'static AppEntry) -> (Box<dyn Widget>, f64) {
        (table::row(self, e), table::row_height(self, e))
    }
    fn banner(&self) -> Box<dyn Widget> {
        banner::banner(self)
    }
    fn empty_message(&self) -> &'static str {
        if self.show_hidden() {
            "No hidden apps here"
        } else {
            "Nothing matches the search"
        }
    }
    fn status_line(&self) -> String {
        if self.is_refreshing() {
            "Checking GitHub for updates…".into()
        } else {
            self.notice()
                .unwrap_or_else(|| format!("Apps install to {}", self.paths().root.display()))
        }
    }
    fn section_actions(&self) -> Box<dyn Widget> {
        let hidden = {
            let s = self.clone();
            let v = self.clone();
            Rebuilder::new(
                move || {
                    (v.hidden_count() as u64) << 2
                        | (v.show_hidden() as u64) << 1
                        | (v.section() == Section::Apps) as u64
                },
                move || {
                    let font = Arc::clone(&s.fonts().ui);
                    let count = s.hidden_count();
                    let st = s.clone();
                    let label = if s.show_hidden() {
                        "Back to list".to_string()
                    } else {
                        format!("Hidden {count}")
                    };
                    let button = if s.show_hidden() {
                        primary_button(&label, &font)
                    } else {
                        outline_button(&label, &font)
                    };
                    if count == 0 && !s.show_hidden() {
                        return nothing();
                    }
                    Box::new(button.on_click(move || st.toggle_show_hidden()))
                },
            )
        };

        Box::new(hidden)
    }
    fn batch_actions(&self) -> Box<dyn Widget> {
        let update_all = {
            let s = self.clone();
            let v = self.clone();
            Rebuilder::new(
                move || v.pending_updates().len() as u64,
                move || {
                    let n = s.pending_updates().len();
                    if n == 0 {
                        return nothing();
                    }
                    let font = Arc::clone(&s.fonts().ui);
                    let label = if n == 1 {
                        "Update 1 app".to_string()
                    } else {
                        format!("Update {n} apps")
                    };
                    let st = s.clone();
                    Box::new(primary_button(&label, &font).on_click(move || st.update_all()))
                },
            )
        };

        Box::new(update_all)
    }
}

/// An empty, zero-size slot for a `Rebuilder` with nothing to show.
fn nothing() -> Box<dyn Widget> {
    Box::new(FlexRow::new().with_fit_width(true))
}
