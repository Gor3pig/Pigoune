use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::glib;
use pigoune_core::TextField;

use crate::asset_object::PigouneAssetObject;

pub const CREDITS: [TextField; 3] = [TextField::SourceUrl, TextField::License, TextField::Author];

type CreditsChangedCallback = Box<dyn Fn(&[PigouneAssetObject], TextField, &str)>;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::CreditsChangedCallback;
    use crate::asset_object::PigouneAssetObject;

    #[derive(Default)]
    pub struct PigouneGroupCredits {
        pub rows: OnceCell<[adw::EntryRow; 3]>,
        pub shown: RefCell<[String; 3]>,
        pub group: RefCell<Vec<PigouneAssetObject>>,
        pub saving: Cell<bool>,
        pub showing: Cell<bool>,
        pub typed: Cell<bool>,
        pub on_changed: RefCell<Option<CreditsChangedCallback>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneGroupCredits {
        const NAME: &'static str = "PigouneGroupCredits";
        type Type = super::PigouneGroupCredits;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for PigouneGroupCredits {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }
    }
    impl WidgetImpl for PigouneGroupCredits {}
    impl BinImpl for PigouneGroupCredits {}
}

glib::wrapper! {
    pub struct PigouneGroupCredits(ObjectSubclass<imp::PigouneGroupCredits>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PigouneGroupCredits {
    pub fn connect_changed(
        &self,
        callback: impl Fn(&[PigouneAssetObject], TextField, &str) + 'static,
    ) {
        self.imp().on_changed.replace(Some(Box::new(callback)));
    }

    pub fn rows(&self) -> [adw::EntryRow; 3] {
        self.imp()
            .rows
            .get()
            .cloned()
            .expect("the rows are built at construction")
    }

    pub fn shows(&self, group: &[PigouneAssetObject]) -> bool {
        let known = self.imp().group.borrow();
        known.len() == group.len()
            && known
                .iter()
                .zip(group)
                .all(|(known, asset)| known.id() == asset.id())
    }

    pub fn show(&self, group: &[PigouneAssetObject]) {
        let imp = self.imp();
        let same_group = self.shows(group);
        let being_typed = self.changed_fields();
        imp.group.replace(group.to_vec());
        imp.showing.set(true);
        for (index, row) in self.rows().iter().enumerate() {
            let field = CREDITS[index];
            let shared = shared_text(group.iter().map(|asset| asset.text(field)));
            row.set_title(&title(field, shared.is_some()));
            let text = shared.unwrap_or_default();
            let keeps_typing = same_group && being_typed.iter().any(|(typed, _)| *typed == field);
            if !keeps_typing && row.text() != text {
                row.set_text(&text);
            }
            if row.text().trim() == text {
                forget_typing(row);
            }
            imp.shown.borrow_mut()[index] = text;
        }
        imp.showing.set(false);
        imp.typed.set(!self.changed_fields().is_empty());
    }

    pub fn holds_settled_focus(&self) -> bool {
        self.focus_child().is_some() && !self.imp().typed.get()
    }

    pub fn changed_fields(&self) -> Vec<(TextField, String)> {
        let imp = self.imp();
        if imp.group.borrow().is_empty() {
            return Vec::new();
        }
        let shown = imp.shown.borrow();
        self.rows()
            .iter()
            .enumerate()
            .map(|(index, row)| (index, row.text().trim().to_owned()))
            .filter(|(index, typed)| *typed != shown[*index])
            .map(|(index, typed)| (CREDITS[index], typed))
            .collect()
    }

    pub fn group(&self) -> Vec<PigouneAssetObject> {
        self.imp().group.borrow().clone()
    }

    pub fn save(&self) {
        let imp = self.imp();
        if imp.saving.replace(true) {
            return;
        }
        let group = self.group();
        for (field, typed) in self.changed_fields() {
            if let Some(on_changed) = imp.on_changed.borrow().as_ref() {
                on_changed(&group, field, &typed);
            }
        }
        imp.saving.set(false);
    }

    fn build(&self) {
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let rows = CREDITS.map(|field| {
            let row = adw::EntryRow::builder()
                .use_markup(false)
                .title(title(field, true))
                .build();
            row.connect_changed(glib::clone!(
                #[weak(rename_to = credits)]
                self,
                move |_| {
                    if !credits.imp().showing.get() {
                        credits.imp().typed.set(true);
                    }
                }
            ));
            list.append(&row);
            row
        });
        self.set_child(Some(&list));
        if self.imp().rows.set(rows).is_err() {
            unreachable!("the rows are built once");
        }
    }
}

fn forget_typing(row: &adw::EntryRow) {
    row.set_enable_undo(false);
    row.set_enable_undo(true);
}

fn shared_text(mut texts: impl Iterator<Item = String>) -> Option<String> {
    let first = texts.next().unwrap_or_default();
    texts.all(|text| text == first).then_some(first)
}

fn title(field: TextField, is_shared: bool) -> String {
    let name = crate::asset_details::field_name(field);
    if is_shared {
        name
    } else {
        gettext("{field} (different values)").replace("{field}", &name)
    }
}

#[cfg(test)]
mod tests {
    use super::shared_text;

    fn shared(texts: &[&str]) -> Option<String> {
        shared_text(texts.iter().map(|text| (*text).to_owned()))
    }

    #[test]
    fn a_text_is_shown_only_when_the_whole_group_shares_it() {
        assert_eq!(shared(&["CC0", "CC0"]).as_deref(), Some("CC0"));
        assert_eq!(shared(&["", ""]).as_deref(), Some(""));
        assert_eq!(shared(&["CC0", ""]), None);
        assert_eq!(shared(&["", "CC0"]), None);
        assert_eq!(shared(&[]).as_deref(), Some(""));
    }
}
