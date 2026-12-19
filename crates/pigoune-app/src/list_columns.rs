use std::rc::Rc;

use gettextrs::gettext;
use gtk::glib;
use gtk::prelude::*;

use crate::asset_facts;
use crate::asset_object::PigouneAssetObject;
use crate::list_thumbnail::PigouneListThumbnail;
use crate::thumbnails::ThumbnailCache;

const THUMBNAIL_COLUMN_WIDTH: i32 = 72;
const NAME_COLUMN_WIDTH: i32 = 220;
const TYPE_COLUMN_WIDTH: i32 = 80;
const DIMENSIONS_COLUMN_WIDTH: i32 = 110;
const SIZE_COLUMN_WIDTH: i32 = 90;
const ADDED_COLUMN_WIDTH: i32 = 110;
const FAVORITE_COLUMN_WIDTH: i32 = 80;
const FAVORITE_ICON: &str = "starred-symbolic";
const NOT_FAVORITE_ICON: &str = "non-starred-symbolic";

pub type FavoriteToggled = Rc<dyn Fn(&PigouneAssetObject)>;

pub fn all(
    thumbnails: &Rc<ThumbnailCache>,
    favorite_toggled: &FavoriteToggled,
) -> Vec<gtk::ColumnViewColumn> {
    vec![
        thumbnail_column(thumbnails),
        name_column(),
        text_column(&gettext("Type"), "type", TYPE_COLUMN_WIDTH, 0.0, |asset| {
            asset_facts::format_name(asset.asset().format).to_owned()
        }),
        text_column(
            &gettext("Dimensions"),
            "dimensions",
            DIMENSIONS_COLUMN_WIDTH,
            0.0,
            |asset| asset_facts::list_dimensions_text(asset.asset().dimensions),
        ),
        text_column(&gettext("Size"), "size", SIZE_COLUMN_WIDTH, 1.0, |asset| {
            asset_facts::byte_size_text(asset.asset().byte_size)
        }),
        text_column(
            &gettext("Date Added"),
            "added",
            ADDED_COLUMN_WIDTH,
            0.0,
            |asset| asset_facts::list_date_text(asset.asset().added_at_unix_ms),
        ),
        favorite_column(favorite_toggled),
    ]
}

fn sorting_by_header() -> gtk::CustomSorter {
    gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)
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
            if let Some((thumbnail, asset)) = thumbnail_and_asset(item) {
                thumbnail.show_asset(&asset, &thumbnails);
            }
        }
    ));
    factory.connect_unbind(|_, item| {
        if let Some((thumbnail, _)) = thumbnail_and_asset(item) {
            thumbnail.forget_asset();
        }
    });
    let column = gtk::ColumnViewColumn::new(None, Some(factory));
    column.set_id(Some("thumbnail"));
    column.set_fixed_width(THUMBNAIL_COLUMN_WIDTH);
    column.set_resizable(false);
    column
}

fn thumbnail_and_asset(item: &glib::Object) -> Option<(PigouneListThumbnail, PigouneAssetObject)> {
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
    let column = gtk::ColumnViewColumn::new(Some(&gettext("Name")), Some(factory));
    column.set_id(Some("name"));
    column.set_expand(true);
    column.set_fixed_width(NAME_COLUMN_WIDTH);
    column.set_sorter(Some(&sorting_by_header()));
    column
}

fn text_column(
    title: &str,
    id: &str,
    width: i32,
    alignment: f32,
    text_of: impl Fn(&PigouneAssetObject) -> String + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() {
            let label = gtk::Label::builder()
                .xalign(alignment)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["numeric"])
                .build();
            cell.set_child(Some(&label));
        }
    });
    factory.connect_bind(move |_, item| {
        let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
            return;
        };
        if let (Some(label), Some(asset)) = (
            cell.child().and_downcast::<gtk::Label>(),
            cell.item().and_downcast::<PigouneAssetObject>(),
        ) {
            label.set_label(&text_of(&asset));
        }
    });
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    column.set_id(Some(id));
    column.set_fixed_width(width);
    column.set_sorter(Some(&sorting_by_header()));
    column
}

fn favorite_column(favorite_toggled: &FavoriteToggled) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong]
        favorite_toggled,
        move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
                return;
            };
            let button = gtk::Button::builder()
                .halign(gtk::Align::Start)
                .valign(gtk::Align::Center)
                .css_classes(["flat", "circular"])
                .build();
            cell.property_expression("item")
                .chain_property::<PigouneAssetObject>("favorite")
                .chain_closure::<String>(glib::closure!(
                    |_: Option<glib::Object>, favorite: bool| {
                        if favorite {
                            FAVORITE_ICON
                        } else {
                            NOT_FAVORITE_ICON
                        }
                    }
                ))
                .bind(&button, "icon-name", gtk::Widget::NONE);
            button.connect_clicked(glib::clone!(
                #[weak]
                cell,
                #[strong]
                favorite_toggled,
                move |_| {
                    if let Some(asset) = cell.item().and_downcast::<PigouneAssetObject>() {
                        favorite_toggled(&asset);
                    }
                }
            ));
            cell.set_child(Some(&button));
        }
    ));
    let column = gtk::ColumnViewColumn::new(Some(&gettext("Favorite")), Some(factory));
    column.set_id(Some("favorite"));
    column.set_fixed_width(FAVORITE_COLUMN_WIDTH);
    column
}
