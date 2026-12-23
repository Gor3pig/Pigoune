use std::rc::Rc;

use gettextrs::{gettext, pgettext};
use gtk::glib;
use gtk::prelude::*;

use crate::asset_facts;
use crate::asset_object::PigouneAssetObject;
use crate::list_cell::{PigouneListCell, cells_in, row_of};
use crate::list_layout::{self, default_width};
use crate::list_look::{ListLook, thumbnail_column_width};
use crate::list_pills::PigouneListPills;
use crate::list_relations::RelationsLoader;
use crate::list_thumbnail::PigouneListThumbnail;
use crate::thumbnails::ThumbnailCache;

const FAVORITE_ICON: &str = "starred-symbolic";
const NOT_FAVORITE_ICON: &str = "non-starred-symbolic";

pub type FavoriteToggled = Rc<dyn Fn(&PigouneAssetObject)>;
pub type MakeDraggable = Rc<dyn Fn(&gtk::Widget)>;

#[derive(Clone)]
pub struct RowBehaviour {
    pub favorite_toggled: FavoriteToggled,
    pub make_draggable: MakeDraggable,
    pub look: Rc<ListLook>,
    pub relations: Rc<RelationsLoader>,
}

pub fn all(
    thumbnails: &Rc<ThumbnailCache>,
    behaviour: &RowBehaviour,
) -> Vec<gtk::ColumnViewColumn> {
    vec![
        thumbnail_column(thumbnails, behaviour),
        name_column(behaviour),
        text_column(
            &gettext("Type"),
            list_layout::TYPE,
            default_width(list_layout::TYPE),
            0.0,
            behaviour,
            |asset| asset_facts::format_name(asset.asset().format).to_owned(),
        ),
        text_column(
            &gettext("Dimensions"),
            list_layout::DIMENSIONS,
            default_width(list_layout::DIMENSIONS),
            0.0,
            behaviour,
            |asset| asset_facts::list_dimensions_text(asset.asset().dimensions),
        ),
        text_column(
            &gettext("Size"),
            list_layout::SIZE,
            default_width(list_layout::SIZE),
            1.0,
            behaviour,
            |asset| asset_facts::byte_size_text(asset.asset().byte_size),
        ),
        text_column(
            &gettext("Date Added"),
            list_layout::ADDED,
            default_width(list_layout::ADDED),
            0.0,
            behaviour,
            |asset| asset_facts::list_date_text(asset.asset().added_at_unix_ms),
        ),
        file_date_column(
            &pgettext("file date", "Created"),
            list_layout::CREATED,
            behaviour,
            |asset| asset.asset().file_created_at_unix_ms,
        ),
        file_date_column(
            &pgettext("file date", "Modified"),
            list_layout::MODIFIED,
            behaviour,
            |asset| asset.asset().file_modified_at_unix_ms,
        ),
        relations_column(
            &gettext("Tags"),
            list_layout::TAGS,
            "tags-text",
            behaviour,
            true,
        ),
        relations_column(
            &gettext("Collections"),
            list_layout::COLLECTIONS,
            "collections-text",
            behaviour,
            false,
        ),
        favorite_column(&behaviour.favorite_toggled),
    ]
}

fn file_date_column(
    title: &str,
    id: &str,
    behaviour: &RowBehaviour,
    date_of: impl Fn(&PigouneAssetObject) -> Option<i64> + 'static,
) -> gtk::ColumnViewColumn {
    text_column(title, id, default_width(id), 0.0, behaviour, move |asset| {
        asset_facts::file_date_text(date_of(asset))
    })
}

fn track_asset_of_cell(factory: &gtk::SignalListItemFactory) {
    factory.connect_bind(|_, item| {
        if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>()
            && let Some(wrapper) = cell.child().and_downcast::<PigouneListCell>()
        {
            wrapper.show_asset(cell.item().and_downcast_ref::<PigouneAssetObject>());
        }
    });
    factory.connect_unbind(|_, item| {
        if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>()
            && let Some(wrapper) = cell.child().and_downcast::<PigouneListCell>()
        {
            wrapper.show_asset(None);
        }
    });
}

fn sorting_by_header() -> gtk::CustomSorter {
    gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)
}

fn thumbnail_column(
    thumbnails: &Rc<ThumbnailCache>,
    behaviour: &RowBehaviour,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong(rename_to = make_draggable)]
        behaviour.make_draggable,
        #[strong(rename_to = look)]
        behaviour.look,
        move |_, item| {
            if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() {
                let thumbnail = PigouneListThumbnail::with_side(look.thumbnail_side.get());
                make_draggable(thumbnail.upcast_ref());
                cell.set_child(Some(&thumbnail));
            }
        }
    ));
    factory.connect_bind(glib::clone!(
        #[strong]
        thumbnails,
        #[strong(rename_to = look)]
        behaviour.look,
        move |_, item| {
            if let Some((thumbnail, asset)) = thumbnail_and_asset(item) {
                thumbnail.show_asset(&asset, &thumbnails);
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    thumbnail,
                    #[strong]
                    look,
                    move || animate_row_on_hover(thumbnail.upcast_ref(), &look)
                ));
            }
        }
    ));
    factory.connect_unbind(|_, item| {
        if let Some((thumbnail, _)) = thumbnail_and_asset(item) {
            thumbnail.forget_asset();
        }
    });
    let column = gtk::ColumnViewColumn::new(None, Some(factory));
    column.set_id(Some(list_layout::THUMBNAIL));
    column.set_fixed_width(thumbnail_column_width(behaviour.look.thumbnail_side.get()));
    column.set_resizable(false);
    column
}

const ROW_HOVER_MARK: &str = "hover-watched";

pub fn animate_row_on_hover(inside_row: &gtk::Widget, look: &Rc<ListLook>) {
    let Some(row) = row_of(inside_row) else {
        return;
    };
    if row.has_css_class(ROW_HOVER_MARK) {
        return;
    }
    row.add_css_class(ROW_HOVER_MARK);
    let hover = gtk::EventControllerMotion::new();
    hover.connect_enter(glib::clone!(
        #[strong]
        look,
        move |controller, _, _| {
            if look.animates_on_hover.get() {
                for_each_thumbnail_of(controller, PigouneListThumbnail::start_animation);
            }
        }
    ));
    hover.connect_leave(|controller| {
        for_each_thumbnail_of(controller, PigouneListThumbnail::stop_animation);
    });
    row.add_controller(hover);
}

fn for_each_thumbnail_of(
    controller: &gtk::EventControllerMotion,
    action: impl Fn(&PigouneListThumbnail),
) {
    let Some(row) = controller.widget() else {
        return;
    };
    let mut cells = Vec::new();
    cells_in(&row, &mut cells);
    for thumbnail in cells
        .iter()
        .filter_map(|cell| cell.downcast_ref::<PigouneListThumbnail>())
    {
        action(thumbnail);
    }
}

fn thumbnail_and_asset(item: &glib::Object) -> Option<(PigouneListThumbnail, PigouneAssetObject)> {
    let cell = item.downcast_ref::<gtk::ColumnViewCell>()?;
    let thumbnail = cell.child().and_downcast::<PigouneListThumbnail>()?;
    let asset = cell.item().and_downcast::<PigouneAssetObject>()?;
    Some((thumbnail, asset))
}

fn name_column(behaviour: &RowBehaviour) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong(rename_to = make_draggable)]
        behaviour.make_draggable,
        move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
                return;
            };
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            cell.property_expression_weak("item")
                .chain_property::<PigouneAssetObject>("display-name")
                .bind(&label, "label", gtk::Widget::NONE);
            label.set_has_tooltip(true);
            label.connect_query_tooltip(|label, _, _, _, tooltip| {
                let truncated = label.layout().is_ellipsized();
                if truncated {
                    tooltip.set_text(Some(&label.label()));
                }
                truncated
            });
            let wrapper = PigouneListCell::holding(&label);
            make_draggable(wrapper.upcast_ref());
            cell.set_child(Some(&wrapper));
        }
    ));
    track_asset_of_cell(&factory);
    let column = gtk::ColumnViewColumn::new(Some(&gettext("Name")), Some(factory));
    column.set_id(Some(list_layout::NAME));
    column.set_expand(true);
    column.set_resizable(true);
    column.set_fixed_width(default_width(list_layout::NAME));
    column.set_sorter(Some(&sorting_by_header()));
    column
}

fn text_column(
    title: &str,
    id: &str,
    width: i32,
    alignment: f32,
    behaviour: &RowBehaviour,
    text_of: impl Fn(&PigouneAssetObject) -> String + 'static,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong(rename_to = make_draggable)]
        behaviour.make_draggable,
        move |_, item| {
            if let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() {
                let label = gtk::Label::builder()
                    .xalign(alignment)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(["numeric"])
                    .build();
                let wrapper = PigouneListCell::holding(&label);
                make_draggable(wrapper.upcast_ref());
                cell.set_child(Some(&wrapper));
            }
        }
    ));
    track_asset_of_cell(&factory);
    factory.connect_bind(move |_, item| {
        let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
            return;
        };
        if let (Some(wrapper), Some(asset)) = (
            cell.child().and_downcast::<PigouneListCell>(),
            cell.item().and_downcast::<PigouneAssetObject>(),
        ) && let Some(label) = adw::prelude::BinExt::child(&wrapper).and_downcast::<gtk::Label>()
        {
            label.set_label(&text_of(&asset));
        }
    });
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    column.set_id(Some(id));
    column.set_resizable(true);
    column.set_fixed_width(width);
    column.set_sorter(Some(&sorting_by_header()));
    column
}

fn relations_column(
    title: &str,
    id: &str,
    property: &'static str,
    behaviour: &RowBehaviour,
    as_pills: bool,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong(rename_to = make_draggable)]
        behaviour.make_draggable,
        move |_, item| {
            let Some(cell) = item.downcast_ref::<gtk::ColumnViewCell>() else {
                return;
            };
            if as_pills {
                let pills = PigouneListPills::default();
                cell.property_expression_weak("item")
                    .chain_property::<PigouneAssetObject>("tag-labels")
                    .bind(&pills, "labels", gtk::Widget::NONE);
                let wrapper = PigouneListCell::holding(&pills);
                make_draggable(wrapper.upcast_ref());
                cell.set_child(Some(&wrapper));
                return;
            }
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            cell.property_expression_weak("item")
                .chain_property::<PigouneAssetObject>(property)
                .bind(&label, "label", gtk::Widget::NONE);
            label.set_has_tooltip(true);
            label.connect_query_tooltip(|label, _, _, _, tooltip| {
                let truncated = label.layout().is_ellipsized();
                if truncated {
                    tooltip.set_text(Some(&label.label()));
                }
                truncated
            });
            let wrapper = PigouneListCell::holding(&label);
            make_draggable(wrapper.upcast_ref());
            cell.set_child(Some(&wrapper));
        }
    ));
    track_asset_of_cell(&factory);
    factory.connect_bind(glib::clone!(
        #[strong(rename_to = relations)]
        behaviour.relations,
        move |_, item| {
            if let Some(asset) = item
                .downcast_ref::<gtk::ColumnViewCell>()
                .and_then(|cell| cell.item().and_downcast::<PigouneAssetObject>())
            {
                relations.request(&asset);
            }
        }
    ));
    factory.connect_unbind(glib::clone!(
        #[strong(rename_to = relations)]
        behaviour.relations,
        move |_, item| {
            if let Some(asset) = item
                .downcast_ref::<gtk::ColumnViewCell>()
                .and_then(|cell| cell.item().and_downcast::<PigouneAssetObject>())
            {
                relations.withdraw(&asset);
            }
        }
    ));
    let column = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    column.set_id(Some(id));
    column.set_resizable(true);
    column.set_visible(false);
    column.set_fixed_width(default_width(id));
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
            cell.property_expression_weak("item")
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
            cell.property_expression_weak("item")
                .chain_property::<PigouneAssetObject>("favorite")
                .chain_closure::<String>(glib::closure!(
                    |_: Option<glib::Object>, favorite: bool| {
                        if favorite {
                            gettext("Remove from Favorites")
                        } else {
                            gettext("Add to Favorites")
                        }
                    }
                ))
                .bind(&button, "tooltip-text", gtk::Widget::NONE);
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
            cell.set_child(Some(&PigouneListCell::holding(&button)));
        }
    ));
    track_asset_of_cell(&factory);
    let column = gtk::ColumnViewColumn::new(Some(&gettext("Favorite")), Some(factory));
    column.set_id(Some(list_layout::FAVORITE));
    column.set_resizable(true);
    column.set_fixed_width(default_width(list_layout::FAVORITE));
    column.set_sorter(Some(&sorting_by_header()));
    column
}
