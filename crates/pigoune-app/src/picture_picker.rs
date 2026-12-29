use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib, pango};

use crate::asset_object::PigouneAssetObject;
use crate::item_thumbnails::ItemThumbnails;
use crate::thumbnails::ThumbnailCache;

const WIDTH: i32 = 660;
const HEIGHT: i32 = 560;
const THUMBNAIL_WIDTH: i32 = 130;
const THUMBNAIL_HEIGHT: i32 = 96;
const MOST_COLUMNS: u32 = 4;
const INSET: i32 = 12;
const FOUND: &str = "found";
const NOTHING: &str = "nothing";

pub type Search = Rc<dyn Fn(&str) -> Vec<PigouneAssetObject>>;

pub struct Request {
    pub title: String,
    pub search: Search,
    pub thumbnails: Rc<ThumbnailCache>,
}

struct Picker {
    dialog: adw::Dialog,
    entry: gtk::SearchEntry,
    stack: gtk::Stack,
    found: gio::ListStore,
    search: Search,
}

pub fn present(
    parent: &impl IsA<gtk::Widget>,
    request: Request,
    on_chosen: impl Fn(PigouneAssetObject) + 'static,
) -> adw::Dialog {
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(gettext("Search the Library"))
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&gettext(
        "Search the Library",
    ))]);
    let found = gio::ListStore::new::<PigouneAssetObject>();
    let grid = grid_of(&found, request.thumbnails);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&grid)
        .build();
    let nothing = adw::StatusPage::builder()
        .icon_name("edit-find-symbolic")
        .title(gettext("No Image Found"))
        .css_classes(["compact"])
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(&scrolled, Some(FOUND));
    stack.add_named(&nothing, Some(NOTHING));
    let note = gtk::Label::builder()
        .label(gettext(
            "A reduced copy is kept with the image: the result does not change if this one is deleted later.",
        ))
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(INSET)
        .margin_top(INSET / 2)
        .margin_bottom(INSET)
        .margin_start(INSET)
        .margin_end(INSET)
        .build();
    content.append(&entry);
    content.append(&stack);
    content.append(&note);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(&request.title)
        .content_width(WIDTH)
        .content_height(HEIGHT)
        .child(&toolbar)
        .build();
    entry.set_key_capture_widget(Some(&dialog));
    let picker = Rc::new(Picker {
        dialog: dialog.clone(),
        entry,
        stack,
        found,
        search: request.search,
    });
    picker.listen(&grid, on_chosen);
    picker.look_for("");
    dialog.present(Some(parent));
    picker.entry.grab_focus();
    let kept_while_open = RefCell::new(Some(picker));
    dialog.connect_closed(move |_| {
        kept_while_open.take();
    });
    dialog
}

impl Picker {
    fn listen(
        self: &Rc<Self>,
        grid: &gtk::GridView,
        on_chosen: impl Fn(PigouneAssetObject) + 'static,
    ) {
        let on_chosen = Rc::new(on_chosen);
        let choose = {
            let picker = Rc::downgrade(self);
            move |position: u32| {
                let Some(picker) = picker.upgrade() else {
                    return;
                };
                let asset = picker.found.item(position).and_downcast();
                if let Some(asset) = asset {
                    picker.dialog.close();
                    on_chosen(asset);
                }
            }
        };
        let choose_first = choose.clone();
        let picker = Rc::downgrade(self);
        self.entry.connect_activate(move |entry| {
            if let Some(picker) = picker.upgrade() {
                picker.look_for(&entry.text());
            }
            choose_first(0);
        });
        grid.connect_activate(move |_, position| choose(position));
        let picker = Rc::downgrade(self);
        self.entry.connect_search_changed(move |entry| {
            if let Some(picker) = picker.upgrade() {
                picker.look_for(&entry.text());
            }
        });
        self.entry.connect_stop_search(glib::clone!(
            #[weak(rename_to = dialog)]
            self.dialog,
            move |_| {
                dialog.close();
            }
        ));
    }

    fn look_for(&self, text: &str) {
        let assets = (self.search)(text);
        self.stack
            .set_visible_child_name(if assets.is_empty() { NOTHING } else { FOUND });
        self.found.splice(0, self.found.n_items(), &assets);
    }
}

fn grid_of(found: &gio::ListStore, cache: Rc<ThumbnailCache>) -> gtk::GridView {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(Some(&tile()));
        }
    });
    let loading = Rc::new(ItemThumbnails::default());
    let shown = loading.clone();
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let picture = item
            .child()
            .and_then(|tile| tile.first_child())
            .and_downcast::<gtk::Picture>();
        let label = item
            .child()
            .and_then(|tile| tile.last_child())
            .and_downcast::<gtk::Label>();
        let asset = item.item().and_downcast::<PigouneAssetObject>();
        if let (Some(picture), Some(label), Some(asset)) = (picture, label, asset) {
            label.set_label(&asset.display_name());
            shown.show(item, &picture, cache.clone());
        }
    });
    factory.connect_unbind(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            loading.abandon(item);
        }
    });
    let grid = gtk::GridView::builder()
        .model(&gtk::NoSelection::new(Some(found.clone())))
        .factory(&factory)
        .min_columns(2)
        .max_columns(MOST_COLUMNS)
        .single_click_activate(true)
        .css_classes(["picture-picker"])
        .build();
    grid.update_property(&[gtk::accessible::Property::Label(&gettext(
        "Images of the Library",
    ))]);
    grid
}

fn tile() -> gtk::Box {
    let picture = gtk::Picture::builder()
        .can_shrink(true)
        .content_fit(gtk::ContentFit::Contain)
        .width_request(THUMBNAIL_WIDTH)
        .height_request(THUMBNAIL_HEIGHT)
        .build();
    let label = gtk::Label::builder()
        .ellipsize(pango::EllipsizeMode::Middle)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes(["caption"])
        .build();
    let tile = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    tile.append(&picture);
    tile.append(&label);
    tile
}
