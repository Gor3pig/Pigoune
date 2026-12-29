use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::asset_object::PigouneAssetObject;
use crate::thumbnails::ThumbnailCache;

const STRIP_THUMBNAIL_PIXELS: i32 = 56;

type ChosenCallback = Box<dyn Fn(u32)>;

mod imp {
    use std::cell::{OnceCell, RefCell};
    use std::rc::Rc;

    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::ChosenCallback;
    use crate::item_thumbnails::ItemThumbnails;
    use crate::thumbnails::ThumbnailCache;

    #[derive(Default)]
    pub struct PigounePreviewStrip {
        pub list_view: OnceCell<gtk::ListView>,
        pub selection: OnceCell<gtk::SingleSelection>,
        pub thumbnails: RefCell<Option<Rc<ThumbnailCache>>>,
        pub on_chosen: RefCell<Option<ChosenCallback>>,
        pub loading: ItemThumbnails,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigounePreviewStrip {
        const NAME: &'static str = "PigounePreviewStrip";
        type Type = super::PigounePreviewStrip;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for PigounePreviewStrip {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }
    }

    impl WidgetImpl for PigounePreviewStrip {}
    impl BinImpl for PigounePreviewStrip {}
}

glib::wrapper! {
    pub struct PigounePreviewStrip(ObjectSubclass<imp::PigounePreviewStrip>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PigounePreviewStrip {
    pub fn connect_chosen(&self, callback: impl Fn(u32) + 'static) {
        self.imp().on_chosen.replace(Some(Box::new(callback)));
    }

    pub fn show_items(&self, items: &[PigouneAssetObject], thumbnails: Rc<ThumbnailCache>) {
        let imp = self.imp();
        imp.thumbnails.replace(Some(thumbnails));
        let store = gio::ListStore::new::<PigouneAssetObject>();
        store.extend_from_slice(items);
        if let Some(selection) = imp.selection.get() {
            selection.set_model(Some(&store));
        }
    }

    pub fn clear(&self) {
        if let Some(selection) = self.imp().selection.get() {
            selection.set_model(None::<&gio::ListStore>);
        }
    }

    pub fn count(&self) -> u32 {
        self.imp()
            .selection
            .get()
            .map_or(0, gtk::prelude::ListModelExt::n_items)
    }

    pub fn point_out(&self, position: u32) {
        let imp = self.imp();
        let (Some(selection), Some(list_view)) = (imp.selection.get(), imp.list_view.get()) else {
            return;
        };
        selection.set_selected(position);
        list_view.scroll_to(position, gtk::ListScrollFlags::NONE, None);
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = strip)]
            self,
            move || strip.center_on(position)
        ));
    }

    fn center_on(&self, position: u32) {
        let count = self.count();
        let Some(list_view) = self.imp().list_view.get() else {
            return;
        };
        let Some(adjustment) = list_view.hadjustment() else {
            return;
        };
        if count == 0 {
            return;
        }
        let item_width = adjustment.upper() / f64::from(count);
        let centered = (f64::from(position) + 0.5) * item_width - adjustment.page_size() / 2.0;
        let furthest = (adjustment.upper() - adjustment.page_size()).max(0.0);
        adjustment.set_value(centered.clamp(0.0, furthest));
    }

    fn build(&self) {
        let imp = self.imp();
        let selection = gtk::SingleSelection::builder()
            .autoselect(false)
            .can_unselect(false)
            .build();
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                let picture = gtk::Picture::builder()
                    .can_shrink(true)
                    .content_fit(gtk::ContentFit::Contain)
                    .width_request(STRIP_THUMBNAIL_PIXELS)
                    .height_request(STRIP_THUMBNAIL_PIXELS)
                    .build();
                let frame = gtk::Box::builder()
                    .css_classes(["preview-strip-item"])
                    .build();
                frame.append(&picture);
                item.set_child(Some(&frame));
            }
        });
        factory.connect_bind(glib::clone!(
            #[weak(rename_to = strip)]
            self,
            move |_, item| strip.show_thumbnail(item)
        ));
        factory.connect_unbind(glib::clone!(
            #[weak(rename_to = strip)]
            self,
            move |_, item| {
                if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                    strip.imp().loading.abandon(item);
                }
            }
        ));
        let list_view = gtk::ListView::builder()
            .model(&selection)
            .factory(&factory)
            .orientation(gtk::Orientation::Horizontal)
            .single_click_activate(true)
            .can_focus(false)
            .css_classes(["preview-strip-list"])
            .build();
        list_view.connect_activate(glib::clone!(
            #[weak(rename_to = strip)]
            self,
            move |_, position| {
                if let Some(on_chosen) = strip.imp().on_chosen.borrow().as_ref() {
                    on_chosen(position);
                }
            }
        ));
        let scrolled = gtk::ScrolledWindow::builder()
            .child(&list_view)
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        self.set_child(Some(&scrolled));
        self.add_css_class("preview-strip");
        self.update_property(&[gtk::accessible::Property::Label(&gettext(
            "Thumbnail Strip",
        ))]);
        let _ = imp.list_view.set(list_view);
        let _ = imp.selection.set(selection);
    }

    fn show_thumbnail(&self, item: &glib::Object) {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(picture) = item
            .child()
            .and_then(|frame| frame.first_child())
            .and_downcast::<gtk::Picture>()
        else {
            return;
        };
        if let Some(cache) = self.imp().thumbnails.borrow().clone() {
            self.imp().loading.show(item, &picture, cache);
        }
    }
}
