use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::glib;
use pigoune_core::{NewName, RenameRule, Side, new_names};

const PREVIEW_ROWS: usize = 200;
const REPLACE_MODE: &str = "replace";
const ADD_MODE: &str = "add";
const BEFORE_SIDE: &str = "before";

type ApplyCallback = Box<dyn Fn(RenameRule)>;

mod imp {
    use std::cell::{Cell, RefCell};

    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::ApplyCallback;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/batch-rename-dialog.ui")]
    pub struct PigouneBatchRenameDialog {
        #[template_child]
        pub mode_toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub find_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub replacement_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub match_case_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub added_text_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub side_toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub number_side_toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub base_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub keep_names_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub separator_row: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub start_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub digits_row: TemplateChild<adw::SpinRow>,
        #[template_child]
        pub status_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub preview_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub confirm_button: TemplateChild<gtk::Button>,
        pub ready: Cell<bool>,
        pub names: RefCell<Vec<String>>,
        pub on_apply: RefCell<Option<ApplyCallback>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneBatchRenameDialog {
        const NAME: &'static str = "PigouneBatchRenameDialog";
        type Type = super::PigouneBatchRenameDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneBatchRenameDialog {}
    impl WidgetImpl for PigouneBatchRenameDialog {}
    impl AdwDialogImpl for PigouneBatchRenameDialog {}
}

glib::wrapper! {
    pub struct PigouneBatchRenameDialog(ObjectSubclass<imp::PigouneBatchRenameDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl PigouneBatchRenameDialog {
    pub fn new(names: Vec<String>, on_apply: impl Fn(RenameRule) + 'static) -> Self {
        let dialog: Self = glib::Object::new();
        let imp = dialog.imp();
        dialog.set_title(
            &ngettext(
                "Rename {} Asset",
                "Rename {} Assets",
                u32::try_from(names.len()).unwrap_or(u32::MAX),
            )
            .replace("{}", &names.len().to_string()),
        );
        imp.names.replace(names);
        imp.on_apply.replace(Some(Box::new(on_apply)));
        imp.ready.set(true);
        dialog.refresh();
        dialog
    }

    pub fn rule(&self) -> RenameRule {
        let imp = self.imp();
        match imp.mode_toggles.active_name().as_deref() {
            Some(REPLACE_MODE) | None => RenameRule::Replace {
                find: imp.find_row.text().to_string(),
                with: imp.replacement_row.text().to_string(),
                match_case: imp.match_case_row.is_active(),
            },
            Some(ADD_MODE) => RenameRule::Add {
                text: imp.added_text_row.text().to_string(),
                side: side_of(&imp.side_toggles),
            },
            Some(_) => RenameRule::Number {
                base: imp.base_row.text().to_string(),
                start: spin_value(&imp.start_row),
                digits: u8::try_from(spin_value(&imp.digits_row)).unwrap_or(1),
                separator: imp.separator_row.text().to_string(),
                side: side_of(&imp.number_side_toggles),
                keep_names: imp.keep_names_row.is_active(),
            },
        }
    }

    #[template_callback]
    fn on_cancel_clicked(&self) {
        self.close();
    }

    #[template_callback]
    fn on_keep_names_toggled(&self) {
        let imp = self.imp();
        imp.base_row.set_sensitive(!imp.keep_names_row.is_active());
        self.on_rule_changed();
    }

    #[template_callback]
    fn on_rule_changed(&self) {
        if self.imp().ready.get() {
            self.refresh();
        }
    }

    #[template_callback]
    fn on_confirm_clicked(&self) {
        if !self.imp().confirm_button.is_sensitive() {
            return;
        }
        self.imp().confirm_button.grab_focus();
        let rule = self.rule();
        let callback = self.imp().on_apply.take();
        if let Some(callback) = callback {
            callback(rule);
        }
        self.close();
    }

    fn refresh(&self) {
        let imp = self.imp();
        let names = imp.names.borrow();
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let outcomes = new_names(&self.rule(), &borrowed);
        let changed = outcomes
            .iter()
            .filter(|outcome| matches!(outcome, NewName::Changed(_)))
            .count();
        let empty = outcomes
            .iter()
            .filter(|outcome| matches!(outcome, NewName::Empty))
            .count();
        self.show_status(changed, empty);
        self.show_preview(&names, &outcomes);
        imp.confirm_button.set_sensitive(changed > 0 && empty == 0);
    }

    fn show_status(&self, changed: usize, empty: usize) {
        let label = &self.imp().status_label;
        label.remove_css_class("error");
        label.remove_css_class("dim-label");
        let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
        let text = if empty > 0 {
            label.add_css_class("error");
            ngettext(
                "{} name would be empty.",
                "{} names would be empty.",
                count(empty),
            )
            .replace("{}", &empty.to_string())
        } else if changed == 0 {
            label.add_css_class("dim-label");
            gettext("No asset would be renamed.")
        } else {
            ngettext(
                "{} asset will be renamed.",
                "{} assets will be renamed.",
                count(changed),
            )
            .replace("{}", &changed.to_string())
        };
        label.set_label(&text);
    }

    fn show_preview(&self, names: &[String], outcomes: &[NewName]) {
        let list = &self.imp().preview_list;
        list.remove_all();
        for (before, outcome) in names.iter().zip(outcomes).take(PREVIEW_ROWS) {
            list.append(&preview_row(before, outcome));
        }
        let hidden = names.len().saturating_sub(PREVIEW_ROWS);
        if hidden > 0 {
            let more = ngettext(
                "And {} more asset",
                "And {} more assets",
                u32::try_from(hidden).unwrap_or(u32::MAX),
            )
            .replace("{}", &hidden.to_string());
            let label = gtk::Label::builder()
                .label(more)
                .xalign(0.0)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(12)
                .margin_end(12)
                .css_classes(["dim-label"])
                .build();
            list.append(
                &gtk::ListBoxRow::builder()
                    .child(&label)
                    .activatable(false)
                    .build(),
            );
        }
    }
}

fn spin_value(row: &adw::SpinRow) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the spin rows only allow whole numbers from 0 to 999999"
    )]
    let value = row.value().round().max(0.0) as u32;
    value
}

fn preview_row(before: &str, outcome: &NewName) -> gtk::ListBoxRow {
    let row = gtk::Box::builder()
        .spacing(12)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .build();
    let old = name_label(before);
    old.add_css_class("dim-label");
    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.add_css_class("dim-label");
    let new = match outcome {
        NewName::Changed(name) => name_label(name),
        NewName::Unchanged => {
            let label = name_label(before);
            label.add_css_class("dim-label");
            label
        }
        NewName::Empty => {
            let label = name_label(&gettext("(empty name)"));
            label.add_css_class("error");
            label
        }
    };
    row.append(&old);
    row.append(&arrow);
    row.append(&new);
    gtk::ListBoxRow::builder()
        .child(&row)
        .activatable(false)
        .build()
}

fn name_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .width_chars(10)
        .build()
}

fn side_of(toggles: &adw::ToggleGroup) -> Side {
    if toggles.active_name().as_deref() == Some(BEFORE_SIDE) {
        Side::Before
    } else {
        Side::After
    }
}
