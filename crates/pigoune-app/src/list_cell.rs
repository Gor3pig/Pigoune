use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use crate::asset_object::PigouneAssetObject;
use crate::list_thumbnail::PigouneListThumbnail;

mod imp {
    use std::cell::RefCell;

    use adw::subclass::prelude::*;
    use gtk::glib;

    use crate::asset_object::PigouneAssetObject;

    #[derive(Default)]
    pub struct PigouneListCell {
        pub asset: RefCell<Option<PigouneAssetObject>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneListCell {
        const NAME: &'static str = "PigouneListCell";
        type Type = super::PigouneListCell;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for PigouneListCell {}
    impl WidgetImpl for PigouneListCell {}
    impl BinImpl for PigouneListCell {}
}

glib::wrapper! {
    pub struct PigouneListCell(ObjectSubclass<imp::PigouneListCell>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PigouneListCell {
    pub fn holding(child: &impl IsA<gtk::Widget>) -> Self {
        let cell: Self = glib::Object::new();
        cell.set_child(Some(child));
        cell
    }

    pub fn show_asset(&self, asset: Option<&PigouneAssetObject>) {
        self.imp().asset.replace(asset.cloned());
    }

    pub fn asset(&self) -> Option<PigouneAssetObject> {
        self.imp().asset.borrow().clone()
    }
}

pub fn asset_behind(widget: &gtk::Widget) -> Option<PigouneAssetObject> {
    if let Some(cell) = widget
        .ancestor(PigouneListCell::static_type())
        .and_downcast::<PigouneListCell>()
    {
        return cell.asset();
    }
    widget
        .ancestor(PigouneListThumbnail::static_type())
        .and_downcast::<PigouneListThumbnail>()?
        .asset()
}

pub fn row_of(widget: &gtk::Widget) -> Option<gtk::Widget> {
    let mut current = Some(widget.clone());
    while let Some(candidate) = current {
        if candidate.css_name() == "row" {
            return Some(candidate);
        }
        current = candidate.parent();
    }
    None
}

pub fn cells_in(root: &gtk::Widget, found: &mut Vec<gtk::Widget>) {
    let mut child = root.first_child();
    while let Some(current) = child {
        if current.is::<PigouneListCell>() || current.is::<PigouneListThumbnail>() {
            found.push(current.clone());
        } else {
            cells_in(&current, found);
        }
        child = current.next_sibling();
    }
}
