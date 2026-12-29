use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::asset_object::PigouneAssetObject;
use crate::thumbnails::ThumbnailCache;

#[derive(Default)]
pub struct ItemThumbnails {
    loading: RefCell<HashMap<gtk::ListItem, glib::JoinHandle<()>>>,
}

impl ItemThumbnails {
    pub fn show(&self, item: &gtk::ListItem, picture: &gtk::Picture, cache: Rc<ThumbnailCache>) {
        let Some(asset) = item.item().and_downcast::<PigouneAssetObject>() else {
            return;
        };
        item.set_accessible_label(&asset.display_name());
        if let Some(texture) = cache.remembered(asset.id()) {
            picture.set_paintable(Some(&texture));
            return;
        }
        picture.set_paintable(None::<&gdk::Paintable>);
        let loading = glib::spawn_future_local(glib::clone!(
            #[strong]
            item,
            #[strong]
            picture,
            async move {
                let Some(texture) = asset.thumbnail(&picture).await else {
                    return;
                };
                cache.remember(asset.id(), texture.clone());
                let still_shown = item
                    .item()
                    .and_downcast::<PigouneAssetObject>()
                    .is_some_and(|shown| shown.id() == asset.id());
                if still_shown {
                    picture.set_paintable(Some(&texture));
                }
            }
        ));
        let previous = self.loading.borrow_mut().insert(item.clone(), loading);
        if let Some(previous) = previous {
            previous.abort();
        }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.loading.borrow().len()
    }

    pub fn abandon(&self, item: &gtk::ListItem) {
        let loading = self.loading.borrow_mut().remove(item);
        if let Some(loading) = loading {
            loading.abort();
        }
    }
}
