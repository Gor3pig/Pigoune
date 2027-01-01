use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::glib;
use pigoune_core::{AssetFilter, CollectionId, CollectionPath, MAX_QUERY_WORDS};

use crate::collection_choice::path_label;

const FEW_COLLECTIONS: usize = 12;

type SubmitCallback = Box<dyn Fn(&str, &AssetFilter, Option<CollectionId>) -> Result<(), String>>;

pub struct SmartCollectionDraft<'a> {
    pub title: &'a str,
    pub confirm_label: &'a str,
    pub name: &'a str,
    pub filter: &'a AssetFilter,
    pub within: Option<CollectionId>,
    pub collections: &'a [CollectionPath],
    pub has_unknown_criteria: bool,
}

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;
    use pigoune_core::CollectionId;

    use super::SubmitCallback;
    use crate::filter_choices::PigouneFilterChoices;
    use crate::query_pills::PigouneQueryPills;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/smart-collection-dialog.ui")]
    pub struct PigouneSmartCollectionDialog {
        #[template_child]
        pub name_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub text_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub within_row: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub choices: TemplateChild<PigouneFilterChoices>,
        #[template_child]
        pub text_pills: TemplateChild<PigouneQueryPills>,
        #[template_child]
        pub search_help: TemplateChild<gtk::Label>,
        #[template_child]
        pub hint_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub confirm_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub error_label: TemplateChild<gtk::Label>,
        pub has_unknown_criteria: Cell<bool>,
        pub places: RefCell<Vec<Option<CollectionId>>>,
        pub on_submit: RefCell<Option<SubmitCallback>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneSmartCollectionDialog {
        const NAME: &'static str = "PigouneSmartCollectionDialog";
        type Type = super::PigouneSmartCollectionDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            PigouneFilterChoices::ensure_type();
            PigouneQueryPills::ensure_type();
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneSmartCollectionDialog {}
    impl WidgetImpl for PigouneSmartCollectionDialog {}
    impl AdwDialogImpl for PigouneSmartCollectionDialog {}
}

glib::wrapper! {
    pub struct PigouneSmartCollectionDialog(ObjectSubclass<imp::PigouneSmartCollectionDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl PigouneSmartCollectionDialog {
    pub fn new(
        draft: &SmartCollectionDraft<'_>,
        on_submit: impl Fn(&str, &AssetFilter, Option<CollectionId>) -> Result<(), String> + 'static,
    ) -> Self {
        let dialog: Self = glib::Object::new();
        let imp = dialog.imp();
        dialog.set_title(draft.title);
        imp.confirm_button.set_label(draft.confirm_label);
        imp.name_row.set_text(draft.name);
        imp.text_row.set_text(&draft.filter.text);
        imp.search_help.set_label(
            &gettext(
                "Words joined by “and” must all be found, words joined by “or” are alternatives: click between two words to switch. A hyphen before a word leaves out what contains it, and # before a word looks for that exact tag. Up to {max} words are searched in the name, original file name, tags, collections, note, source, license, author and the text read in images, whatever the case and accents.",
            )
            .replace("{max}", &MAX_QUERY_WORDS.to_string()),
        );
        imp.text_pills.show_query(&draft.filter.text);
        imp.text_pills.connect_query_changed(glib::clone!(
            #[weak]
            dialog,
            move |query| {
                let text_row = &dialog.imp().text_row;
                text_row.set_text(&query);
                text_row.set_position(-1);
            }
        ));
        if draft.has_unknown_criteria {
            imp.has_unknown_criteria.set(true);
            imp.hint_label.set_label(&gettext(
                "This smart collection also uses a filter that this version of Pigoune does not know. It is kept.",
            ));
        }
        dialog.offer_places(draft.within, draft.collections);
        imp.choices.choose(draft.filter);
        imp.choices.connect_changed(glib::clone!(
            #[weak]
            dialog,
            move || dialog.on_changed()
        ));
        imp.on_submit.replace(Some(Box::new(on_submit)));
        dialog.refresh_confirm_button();
        dialog.connect_map(Self::select_whole_name);
        dialog
    }

    fn offer_places(&self, within: Option<CollectionId>, collections: &[CollectionPath]) {
        let imp = self.imp();
        let mut places = vec![None];
        let mut names = vec![gettext("The Whole Library")];
        if let Some(gone) = within.filter(|id| collections.iter().all(|path| path.id != *id)) {
            places.push(Some(gone));
            names.push(gettext("A Deleted Collection"));
        }
        for path in collections {
            places.push(Some(path.id));
            names.push(path_label(path));
        }
        let chosen = places.iter().position(|place| *place == within);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        imp.within_row
            .set_model(Some(&gtk::StringList::new(&names)));
        imp.within_row
            .set_enable_search(collections.len() > FEW_COLLECTIONS);
        imp.within_row
            .set_expression(Some(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                gtk::Expression::NONE,
                "string",
            )));
        imp.within_row
            .set_selected(u32::try_from(chosen.unwrap_or(0)).unwrap_or(0));
        imp.within_row.set_visible(places.len() > 1);
        imp.places.replace(places);
    }

    fn within(&self) -> Option<CollectionId> {
        let imp = self.imp();
        let selected = usize::try_from(imp.within_row.selected()).ok()?;
        imp.places.borrow().get(selected).copied().flatten()
    }

    fn select_whole_name(&self) {
        let name_row = &self.imp().name_row;
        name_row.grab_focus();
        name_row.select_region(0, -1);
    }

    fn filter(&self) -> AssetFilter {
        let imp = self.imp();
        imp.choices.chosen(imp.text_row.text().trim())
    }

    fn has_a_criterion(&self) -> bool {
        self.imp().has_unknown_criteria.get() || self.filter().narrows()
    }

    fn is_complete(&self) -> bool {
        !self.imp().name_row.text().trim().is_empty() && self.has_a_criterion()
    }

    #[template_callback]
    fn on_cancel_clicked(&self) {
        self.close();
    }

    #[template_callback]
    fn on_changed(&self) {
        let imp = self.imp();
        imp.text_pills.show_query(&imp.text_row.text());
        imp.error_label.set_visible(false);
        self.refresh_confirm_button();
    }

    #[template_callback]
    fn on_confirm_clicked(&self) {
        if !self.is_complete() {
            return;
        }
        let imp = self.imp();
        let filter = self.filter();
        let outcome = imp.on_submit.borrow().as_ref().map_or(Ok(()), |on_submit| {
            on_submit(&imp.name_row.text(), &filter, self.within())
        });
        match outcome {
            Ok(()) => {
                self.close();
            }
            Err(message) => {
                imp.error_label.set_label(&message);
                imp.error_label.set_visible(true);
            }
        }
    }

    fn refresh_confirm_button(&self) {
        let imp = self.imp();
        imp.confirm_button.set_sensitive(self.is_complete());
        imp.hint_label
            .set_visible(imp.has_unknown_criteria.get() || !self.filter().narrows());
    }
}

#[must_use]
pub fn free_name(wanted: &str, taken: &[String]) -> String {
    let is_taken = |name: &str| {
        taken
            .iter()
            .any(|existing| existing.trim().to_lowercase() == name.trim().to_lowercase())
    };
    if !is_taken(wanted) {
        return wanted.to_owned();
    }
    (2..=taken.len() + 2)
        .map(|number| format!("{wanted} {number}"))
        .find(|candidate| !is_taken(candidate))
        .unwrap_or_else(|| wanted.to_owned())
}

#[cfg(test)]
mod tests {
    use super::free_name;

    #[test]
    fn a_free_name_is_kept() {
        assert_eq!(free_name("Logos", &[]), "Logos");
    }

    #[test]
    fn a_taken_name_gets_the_first_free_number() {
        let taken = vec!["logos".to_owned(), "Logos 2".to_owned()];
        assert_eq!(free_name("Logos", &taken), "Logos 3");
    }
}
