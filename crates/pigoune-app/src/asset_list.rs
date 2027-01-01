use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::asset_object::PigouneAssetObject;
use crate::asset_sort::SortCriterion;
use crate::list_cell::{asset_behind, cells_in};
use crate::list_columns::{self, RowBehaviour};
use crate::list_layout::{self, ColumnLayout};
use crate::list_look::thumbnail_column_width;
use crate::list_thumbnail::PigouneListThumbnail;
use crate::thumbnails::ThumbnailCache;

pub type LayoutCallback = Rc<dyn Fn(&[ColumnLayout])>;

const LAYOUT_REPORT_DELAY: Duration = Duration::from_millis(400);

#[derive(Default)]
struct LayoutReporter {
    callback: RefCell<Option<LayoutCallback>>,
    applying: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
}

#[derive(Clone)]
pub struct AssetList {
    scrolled_window: gtk::ScrolledWindow,
    column_view: gtk::ColumnView,
    following_settings: Rc<Cell<bool>>,
    layout_reporter: Rc<LayoutReporter>,
}

impl AssetList {
    pub fn new(thumbnails: &Rc<ThumbnailCache>, behaviour: &RowBehaviour) -> Self {
        let column_view = gtk::ColumnView::builder()
            .show_row_separators(true)
            .tab_behavior(gtk::ListTabBehavior::Item)
            .build();
        column_view.add_css_class("asset-list");
        let layout_reporter = Rc::new(LayoutReporter::default());
        for column in list_columns::all(thumbnails, behaviour) {
            column_view.append_column(&column);
            watch_layout_of(&column, &column_view, &layout_reporter);
        }
        let scrolled_window = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .child(&column_view)
            .build();
        scrolled_window.add_css_class("view");
        make_titles_focusable(&column_view);
        Self {
            scrolled_window,
            column_view,
            following_settings: Rc::new(Cell::new(false)),
            layout_reporter,
        }
    }

    pub fn layout(&self) -> Vec<ColumnLayout> {
        layout_of(&self.column_view)
    }

    pub fn apply_layout(&self, layout: &[ColumnLayout]) {
        let reporter = &self.layout_reporter;
        reporter.applying.set(true);
        for wanted in layout {
            let Some(column) = self.column_with_id(&wanted.id) else {
                continue;
            };
            column.set_visible(wanted.visible);
            if list_layout::can_be_resized(&wanted.id) {
                column.set_fixed_width(wanted.width);
            }
        }
        reporter.applying.set(false);
    }

    pub fn reset_layout(&self) {
        self.apply_layout(&list_layout::defaults());
        schedule_layout_report(&self.layout_reporter, &self.column_view.downgrade());
    }

    pub fn connect_layout_changed(&self, callback: impl Fn(&[ColumnLayout]) + 'static) {
        self.layout_reporter
            .callback
            .replace(Some(Rc::new(callback)));
    }

    pub fn column_with_id(&self, id: &str) -> Option<gtk::ColumnViewColumn> {
        self.column_view
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .find(|column| column.id().as_deref() == Some(id))
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scrolled_window
    }

    pub fn column_view(&self) -> &gtk::ColumnView {
        &self.column_view
    }

    pub fn show_density(&self, density: &str) {
        for class in crate::list_look::DENSITY_CLASSES {
            self.column_view.remove_css_class(class);
        }
        if let Some(class) = crate::list_look::density_class(density) {
            self.column_view.add_css_class(class);
        }
    }

    pub fn show_thumbnail_side(&self, side: i32) {
        let thumbnail_column = self
            .column_view
            .columns()
            .iter::<gtk::ColumnViewColumn>()
            .flatten()
            .find(|column| column.id().as_deref() == Some("thumbnail"));
        if let Some(column) = thumbnail_column {
            column.set_fixed_width(thumbnail_column_width(side));
        }
        let mut cells = Vec::new();
        cells_in(self.column_view.upcast_ref(), &mut cells);
        for thumbnail in cells
            .iter()
            .filter_map(|cell| cell.downcast_ref::<PigouneListThumbnail>())
        {
            thumbnail.set_side(side);
        }
    }

    pub fn shows_relations(&self) -> bool {
        [list_layout::TAGS, list_layout::COLLECTIONS]
            .iter()
            .filter_map(|id| self.column_with_id(id))
            .any(|column| column.is_visible())
    }

    pub fn assets_on_screen(&self) -> Vec<PigouneAssetObject> {
        let mut cells = Vec::new();
        cells_in(self.column_view.upcast_ref(), &mut cells);
        let mut assets: Vec<PigouneAssetObject> = Vec::new();
        for asset in cells.iter().filter_map(asset_behind) {
            if !assets.contains(&asset) {
                assets.push(asset);
            }
        }
        assets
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

    pub fn show_no_sort(&self) {
        self.following_settings.set(true);
        self.column_view
            .sort_by_column(None, gtk::SortType::Ascending);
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

fn layout_of(column_view: &gtk::ColumnView) -> Vec<ColumnLayout> {
    column_view
        .columns()
        .iter::<gtk::ColumnViewColumn>()
        .flatten()
        .filter_map(|column| {
            let id = column.id()?.to_string();
            let width = if list_layout::can_be_resized(&id) {
                column.fixed_width()
            } else {
                0
            };
            Some(ColumnLayout {
                id,
                visible: column.is_visible(),
                width,
            })
        })
        .collect()
}

fn watch_layout_of(
    column: &gtk::ColumnViewColumn,
    column_view: &gtk::ColumnView,
    reporter: &Rc<LayoutReporter>,
) {
    column.connect_visible_notify(glib::clone!(
        #[strong]
        reporter,
        #[weak]
        column_view,
        move |_| schedule_layout_report(&reporter, &column_view.downgrade())
    ));
    column.connect_fixed_width_notify(glib::clone!(
        #[strong]
        reporter,
        #[weak]
        column_view,
        move |_| schedule_layout_report(&reporter, &column_view.downgrade())
    ));
}

fn schedule_layout_report(
    reporter: &Rc<LayoutReporter>,
    column_view: &glib::WeakRef<gtk::ColumnView>,
) {
    if reporter.applying.get() {
        return;
    }
    if let Some(pending) = reporter.timer.take() {
        pending.remove();
    }
    let reporter_later = Rc::clone(reporter);
    let view_later = column_view.clone();
    let timer = glib::timeout_add_local_once(LAYOUT_REPORT_DELAY, move || {
        reporter_later.timer.take();
        let callback = reporter_later.callback.borrow().clone();
        if let (Some(view), Some(callback)) = (view_later.upgrade(), callback) {
            callback(&layout_of(&view));
        }
    });
    reporter.timer.replace(Some(timer));
}

fn make_titles_focusable(column_view: &gtk::ColumnView) {
    let mut child = column_view.first_child();
    while let Some(header) = child {
        if header.css_name() == "header" {
            let mut title = header.first_child();
            while let Some(current) = title {
                current.set_focusable(true);
                title = current.next_sibling();
            }
        }
        child = header.next_sibling();
    }
}
