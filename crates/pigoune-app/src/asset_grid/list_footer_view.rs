use adw::subclass::prelude::*;
use gtk::glib;
use gtk::prelude::*;

use super::PigouneAssetGrid;
use crate::asset_object::PigouneAssetObject;
use crate::list_footer::{FooterFigures, footer_text};

impl PigouneAssetGrid {
    pub(super) fn link_footer(&self) {
        let Some(selection) = self.selection() else {
            return;
        };
        selection.connect_selection_changed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _| grid.refresh_footer_later()
        ));
        selection.connect_items_changed(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move |_, _, _, _| grid.refresh_footer_later()
        ));
    }

    pub(super) fn show_footer(&self, listing: bool) {
        if listing {
            self.refresh_footer();
        } else {
            self.imp().list_footer.set_visible(false);
        }
    }

    fn refresh_footer_later(&self) {
        let imp = self.imp();
        if !self.is_listing() || imp.footer_pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = grid)]
            self,
            move || {
                grid.imp().footer_pending.set(false);
                grid.refresh_footer();
            }
        ));
    }

    fn refresh_footer(&self) {
        let Some(selection) = self.selection() else {
            return;
        };
        let mut figures = FooterFigures::default();
        for position in 0..selection.n_items() {
            let Some(asset) = selection
                .item(position)
                .and_downcast::<PigouneAssetObject>()
            else {
                continue;
            };
            let bytes = asset.asset().byte_size;
            figures.shown += 1;
            figures.shown_bytes += bytes;
            if selection.is_selected(position) {
                figures.selected += 1;
                figures.selected_bytes += bytes;
            }
        }
        let footer = &self.imp().list_footer;
        footer.set_visible(figures.shown > 0 && self.is_listing() && self.show_list_footer());
        footer.set_label(&footer_text(figures));
    }

    pub fn footer_text(&self) -> Option<String> {
        let footer = &self.imp().list_footer;
        footer.is_visible().then(|| footer.label().to_string())
    }
}
