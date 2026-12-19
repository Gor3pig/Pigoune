use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::asset_object::PigouneAssetObject;
use crate::list_thumbnail::PigouneListThumbnail;
use crate::thumbnails::ThumbnailCache;

const NAME_COLUMN_WIDTH: i32 = 320;

#[derive(Clone)]
pub struct AssetList {
    scrolled_window: gtk::ScrolledWindow,
    column_view: gtk::ColumnView,
}

impl AssetList {
    pub fn new(thumbnails: &Rc<ThumbnailCache>) -> Self {
        let column_view = gtk::ColumnView::builder()
            .show_row_separators(true)
            .tab_behavior(gtk::ListTabBehavior::Item)
            .build();
        column_view.add_css_class("asset-list");
        column_view.append_column(&thumbnail_column(thumbnails));
        column_view.append_column(&name_column());
        let scrolled_window = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&column_view)
            .build();
        scrolled_window.add_css_class("view");
        Self {
            scrolled_window,
            column_view,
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
}

fn thumbnail_column(thumbnails: &Rc<ThumbnailCache>) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() {
            cell.set_child(Some(&PigouneListThumbnail::new()));
        }
    });
    factory.connect_bind(glib::clone!(
        #[strong]
        thumbnails,
        move |_, item| {
            if let Some((thumbnail, asset)) = cell_parts(item) {
                thumbnail.show_asset(&asset, &thumbnails);
            }
        }
    ));
    factory.connect_unbind(|_, item| {
        if let Some((thumbnail, _)) = cell_parts(item) {
            thumbnail.forget_asset();
        }
    });
    let column = gtk::ColumnViewColumn::new(None, Some(factory));
    column.set_fixed_width(72);
    column
}

fn cell_parts(item: &glib::Object) -> Option<(PigouneListThumbnail, PigouneAssetObject)> {
    let cell = item.downcast_ref::<gtk::ColumnViewCell>()?;
    let thumbnail = cell.child().and_downcast::<PigouneListThumbnail>()?;
    let asset = cell.item().and_downcast::<PigouneAssetObject>()?;
    Some((thumbnail, asset))
}

fn name_column() -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
            return;
        };
        let label = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        cell.property_expression("item")
            .chain_property::<PigouneAssetObject>("display-name")
            .bind(&label, "label", gtk::Widget::NONE);
        cell.set_child(Some(&label));
    });
    let column = gtk::ColumnViewColumn::new(Some(&gettextrs::gettext("Name")), Some(factory));
    column.set_expand(true);
    column.set_fixed_width(NAME_COLUMN_WIDTH);
    column
}
