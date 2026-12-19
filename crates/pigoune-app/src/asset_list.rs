use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::asset_sort::SortCriterion;
use crate::list_columns::{self, FavoriteToggled};
use crate::thumbnails::ThumbnailCache;

#[derive(Clone)]
pub struct AssetList {
    scrolled_window: gtk::ScrolledWindow,
    column_view: gtk::ColumnView,
    following_settings: Rc<Cell<bool>>,
}

impl AssetList {
    pub fn new(thumbnails: &Rc<ThumbnailCache>, favorite_toggled: &FavoriteToggled) -> Self {
        let column_view = gtk::ColumnView::builder()
            .show_row_separators(true)
            .tab_behavior(gtk::ListTabBehavior::Item)
            .build();
        column_view.add_css_class("asset-list");
        for column in list_columns::all(thumbnails, favorite_toggled) {
            column_view.append_column(&column);
        }
        let scrolled_window = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .child(&column_view)
            .build();
        scrolled_window.add_css_class("view");
        Self {
            scrolled_window,
            column_view,
            following_settings: Rc::new(Cell::new(false)),
        }
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scrolled_window
    }

    pub fn column_view(&self) -> &gtk::ColumnView {
        &self.column_view
    }

    pub fn show_model(&self, model: Option<&gtk::MultiSelection>) {
        self.column_view.set_model(model);
    }

    pub fn show_sort(&self, criterion: SortCriterion, reversed: bool) {
        let Some(column) = self.column_for(criterion) else {
            return;
        };
        let order = if criterion.is_shown_descending(reversed) {
            gtk::SortType::Descending
        } else {
            gtk::SortType::Ascending
        };
        if self.shows_sort(&column, order) {
            return;
        }
        self.following_settings.set(true);
        self.column_view.sort_by_column(Some(&column), order);
        self.following_settings.set(false);
    }

    pub fn connect_sort_requested(&self, callback: impl Fn(SortCriterion, bool) + 'static) {
        let Some(sorter) = self
            .column_view
            .sorter()
            .and_downcast::<gtk::ColumnViewSorter>()
        else {
            return;
        };
        let following_settings = Rc::clone(&self.following_settings);
        sorter.connect_changed(glib::clone!(
            #[weak]
            sorter,
            move |_, _| {
                if following_settings.get() {
                    return;
                }
                let Some(column) = sorter.primary_sort_column() else {
                    return;
                };
                let criterion =
                    SortCriterion::from_setting(column.id().as_deref().unwrap_or_default());
                let descending = sorter.primary_sort_order() == gtk::SortType::Descending;
                callback(criterion, criterion.is_reversed_when_shown(descending));
            }
        ));
    }

    fn column_for(&self, criterion: SortCriterion) -> Option<gtk::ColumnViewColumn> {
        let wanted = criterion.setting_value();
        self.column_view
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .find(|column| column.id().as_deref() == Some(wanted))
    }

    fn shows_sort(&self, column: &gtk::ColumnViewColumn, order: gtk::SortType) -> bool {
        self.column_view
            .sorter()
            .and_downcast::<gtk::ColumnViewSorter>()
            .is_some_and(|sorter| {
                sorter.n_sort_columns() == 1
                    && sorter.primary_sort_column().as_ref() == Some(column)
                    && sorter.primary_sort_order() == order
            })
    }
}
