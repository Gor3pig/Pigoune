use std::rc::Rc;

use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::{IsA, WidgetExt};

use crate::animation;
use crate::asset_object::PigouneAssetObject;
use crate::asset_tile::{content_fit_for, drawn_picture_bounds};
use crate::thumbnails::ThumbnailCache;

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    use crate::asset_object::PigouneAssetObject;

    #[derive(Default)]
    pub struct PigouneListThumbnail {
        pub picture: gtk::Picture,
        pub asset: RefCell<Option<PigouneAssetObject>>,
        pub loading: RefCell<Option<glib::JoinHandle<()>>>,
        pub animation: RefCell<Option<glib::JoinHandle<()>>>,
        pub still: RefCell<Option<gtk::gdk::Texture>>,
        pub side: Cell<i32>,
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

    pub fn with_side(side: i32) -> Self {
        let thumbnail = Self::new();
        thumbnail.set_side(side);
        thumbnail
    }

    pub fn set_side(&self, side: i32) {
        let imp = self.imp();
        imp.side.set(side);
        imp.picture.set_size_request(side, side);
    }

    pub fn start_animation(&self) {
        let imp = self.imp();
        let Some(asset) = imp.asset.borrow().clone() else {
            return;
        };
        let system_allows =
            gtk::Settings::default().is_none_or(|settings| settings.is_gtk_enable_animations());
        if !system_allows || !asset.asset().is_animated || imp.animation.borrow().is_some() {
            return;
        }
        let Some(source) = asset.readable_source() else {
            return;
        };
        let picture = imp.picture.clone();
        let playing = animation::play(source, move |frame| {
            picture.set_paintable(Some(frame));
        });
        imp.animation.replace(Some(playing));
    }

    pub fn stop_animation(&self) {
        let imp = self.imp();
        let Some(playing) = imp.animation.take() else {
            return;
        };
        playing.abort();
        imp.picture.set_paintable(imp.still.borrow().as_ref());
    }

    pub fn show_asset(&self, asset: &PigouneAssetObject, cache: &Rc<ThumbnailCache>) {
        let imp = self.imp();
        self.forget_asset();
        imp.asset.replace(Some(asset.clone()));
        if let Some(texture) = cache.remembered(asset.id()) {
            imp.still.replace(Some(texture.clone()));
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
        if let Some(playing) = imp.animation.take() {
            playing.abort();
        }
        imp.still.replace(None);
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
            imp.still.replace(Some(texture.clone()));
            if imp.animation.borrow().is_some() {
                return;
            }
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
