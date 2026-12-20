use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::IsA;

use crate::asset_object::PigouneAssetObject;
use crate::asset_tile::{content_fit_for, drawn_picture_bounds};
use crate::thumbnails::ThumbnailCache;

const LIST_THUMBNAIL_SIDE: i32 = 48;

mod imp {
    use std::cell::RefCell;

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    use crate::asset_object::PigouneAssetObject;

    #[derive(Default)]
    pub struct PigouneListThumbnail {
        pub picture: gtk::Picture,
        pub asset: RefCell<Option<PigouneAssetObject>>,
        pub loading: RefCell<Option<glib::JoinHandle<()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneListThumbnail {
        const NAME: &'static str = "PigouneListThumbnail";
        type Type = super::PigouneListThumbnail;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for PigouneListThumbnail {
        fn constructed(&self) {
            self.parent_constructed();
            self.picture.set_can_shrink(true);
            self.picture.set_content_fit(gtk::ContentFit::Contain);
            self.picture
                .set_size_request(super::LIST_THUMBNAIL_SIDE, super::LIST_THUMBNAIL_SIDE);
            self.obj().set_child(Some(&self.picture));
        }
    }

    impl WidgetImpl for PigouneListThumbnail {}
    impl BinImpl for PigouneListThumbnail {}
}

glib::wrapper! {
    pub struct PigouneListThumbnail(ObjectSubclass<imp::PigouneListThumbnail>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PigouneListThumbnail {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn show_asset(&self, asset: &PigouneAssetObject, cache: &Rc<ThumbnailCache>) {
        let imp = self.imp();
        self.forget_asset();
        imp.asset.replace(Some(asset.clone()));
        if let Some(texture) = cache.remembered(asset.id()) {
            imp.picture.set_content_fit(content_fit_for(&texture));
            imp.picture.set_paintable(Some(&texture));
            return;
        }
        let id = asset.id();
        let asset = asset.clone();
        let loading = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = thumbnail)]
            self,
            #[strong]
            cache,
            async move {
                if let Some(texture) = asset.thumbnail(&thumbnail).await {
                    cache.remember(id, texture.clone());
                    thumbnail.show_texture(id, &texture);
                }
            }
        ));
        imp.loading.replace(Some(loading));
    }

    pub fn asset(&self) -> Option<PigouneAssetObject> {
        self.imp().asset.borrow().clone()
    }

    pub fn drawn_thumbnail(&self, target: &impl IsA<gtk::Widget>) -> Option<gtk::graphene::Rect> {
        drawn_picture_bounds(&self.imp().picture, target)
    }

    pub fn picture(&self) -> gtk::Picture {
        self.imp().picture.clone()
    }

    pub fn forget_asset(&self) {
        let imp = self.imp();
        if let Some(loading) = imp.loading.take() {
            loading.abort();
        }
        imp.asset.replace(None);
        imp.picture.set_paintable(None::<&gtk::gdk::Paintable>);
    }

    fn show_texture(&self, id: pigoune_core::AssetId, texture: &gtk::gdk::Texture) {
        let imp = self.imp();
        let shown = imp
            .asset
            .borrow()
            .as_ref()
            .is_some_and(|asset| asset.id() == id);
        if shown {
            imp.picture.set_content_fit(content_fit_for(texture));
            imp.picture.set_paintable(Some(texture));
        }
    }
}

impl Default for PigouneListThumbnail {
    fn default() -> Self {
        Self::new()
    }
}
