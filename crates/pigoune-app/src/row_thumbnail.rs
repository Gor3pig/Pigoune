use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use pigoune_core::AssetId;

use crate::shown_thumbnail::ShownThumbnail;
use crate::thumbnails::ThumbnailCache;

const SIDE: i32 = 48;

pub fn blank() -> gtk::Picture {
    gtk::Picture::builder()
        .width_request(SIDE)
        .height_request(SIDE)
        .content_fit(gtk::ContentFit::Contain)
        .can_shrink(true)
        .build()
}

pub fn picture(thumbnail: Option<ShownThumbnail>) -> gtk::Picture {
    let picture = blank();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        picture,
        async move {
            if let Some(thumbnail) = thumbnail
                && let Some(texture) = thumbnail.texture().await
            {
                picture.set_paintable(Some(&texture));
            }
        }
    ));
    picture
}

pub fn load(
    picture: &gtk::Picture,
    id: AssetId,
    thumbnail: Option<ShownThumbnail>,
    cache: &Rc<ThumbnailCache>,
) {
    let picture = picture.downgrade();
    glib::spawn_future_local(glib::clone!(
        #[strong]
        cache,
        async move {
            if let Some(thumbnail) = thumbnail
                && let Some(texture) = thumbnail.texture().await
                && let Some(picture) = picture.upgrade()
            {
                cache.remember(id, texture.clone());
                picture.set_paintable(Some(&texture));
            }
        }
    ));
}
