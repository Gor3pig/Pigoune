use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::{gettext, pgettext};
use gtk::glib;
use pigoune_core::annotations::{DressingStyle, LONGEST_STYLE_NAME, SavedStyles, style_name};

use crate::removable_pill::removable_pill;

const SPACING: i32 = 6;
const KEEP: &str = "keep";
const DELETE: &str = "delete";
const CANCEL: &str = "cancel";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleEvent {
    Chosen(DressingStyle),
    OwnChosen(String),
    KeepWanted,
    ForgetWanted(String),
}

pub type Notify = Rc<dyn Fn(StyleEvent)>;

pub struct BackdropStyles {
    pills: adw::WrapBox,
    keep: gtk::Button,
    own: RefCell<Vec<(String, gtk::Box)>>,
    notify: Notify,
}

fn label_of(style: DressingStyle) -> String {
    match style {
        DressingStyle::Plain => pgettext("backdrop style", "Plain"),
        DressingStyle::Tutorial => pgettext("backdrop style", "Tutorial"),
        DressingStyle::Announcement => pgettext("backdrop style", "Announcement"),
    }
}

fn pill_button(label: &str) -> gtk::Button {
    let text = gtk::Label::new(Some(label));
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let button = gtk::Button::builder().child(&text).build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

impl BackdropStyles {
    pub fn new(notify: &Notify) -> Self {
        let pills = adw::WrapBox::new();
        pills.set_child_spacing(SPACING);
        pills.set_line_spacing(SPACING);
        for style in DressingStyle::ALL {
            let button = pill_button(&label_of(style));
            button.add_css_class("backdrop-style");
            let notify = notify.clone();
            button.connect_clicked(move |_| notify(StyleEvent::Chosen(style)));
            pills.append(&button);
        }
        let keep = gtk::Button::from_icon_name("list-add-symbolic");
        let title = gettext("Save as a Style…");
        keep.set_tooltip_text(Some(&title));
        keep.update_property(&[gtk::accessible::Property::Label(&title)]);
        keep.add_css_class("circular");
        keep.add_css_class("backdrop-style");
        let wanted = notify.clone();
        keep.connect_clicked(move |_| wanted(StyleEvent::KeepWanted));
        pills.append(&keep);
        Self {
            pills,
            keep,
            own: RefCell::default(),
            notify: notify.clone(),
        }
    }

    pub fn widget(&self) -> &adw::WrapBox {
        &self.pills
    }

    pub fn show(&self, styles: &SavedStyles) {
        let names = styles.names();
        self.keep.set_visible(styles.takes_another());
        if self.own.borrow().iter().map(|(name, _)| name).eq(&names) {
            return;
        }
        for (_, pill) in self.own.take() {
            self.pills.remove(&pill);
        }
        let own = names
            .into_iter()
            .map(|name| {
                let pill = self.own_pill(&name);
                self.pills.append(&pill);
                (name, pill)
            })
            .collect();
        self.own.replace(own);
        let last = self.own.borrow().last().map(|(_, pill)| pill.clone());
        if let Some(last) = last {
            self.pills.reorder_child_after(&self.keep, Some(&last));
        }
    }

    fn own_pill(&self, name: &str) -> gtk::Box {
        let main = pill_button(name);
        let removal = gettext("Delete the Style “{name}”…").replace("{name}", name);
        let parts = removable_pill(&main, &removal, false, None);
        let (notify, chosen) = (self.notify.clone(), name.to_owned());
        main.connect_clicked(move |_| notify(StyleEvent::OwnChosen(chosen.clone())));
        let (notify, unwanted) = (self.notify.clone(), name.to_owned());
        parts
            .remove
            .connect_clicked(move |_| notify(StyleEvent::ForgetWanted(unwanted.clone())));
        parts.pill
    }

    #[cfg(test)]
    pub fn buttons(&self) -> Vec<gtk::Button> {
        let mut found = Vec::new();
        let mut next = self.pills.first_child();
        while let Some(child) = next {
            next = child.next_sibling();
            let button = child
                .downcast_ref::<gtk::Button>()
                .cloned()
                .or_else(|| child.first_child().and_downcast());
            found.extend(button);
        }
        found
    }

    #[cfg(test)]
    pub fn removals(&self) -> Vec<gtk::Button> {
        self.own
            .borrow()
            .iter()
            .filter_map(|(_, pill)| pill.last_child().and_downcast())
            .collect()
    }
}

pub fn ask_for_a_name(
    parent: &impl IsA<gtk::Widget>,
    styles: SavedStyles,
    follows_the_image: bool,
    keep: impl Fn(&str, bool) + 'static,
) -> adw::AlertDialog {
    let question = adw::AlertDialog::new(
        Some(&gettext("Save as a Style")),
        Some(&gettext(
            "The background, margin, corners, shadow, frame and format will be offered for your next images. A picture taken from the library is not part of a style.",
        )),
    );
    let entry = gtk::Entry::builder()
        .placeholder_text(gettext("Name of the Style"))
        .max_length(i32::try_from(LONGEST_STYLE_NAME).unwrap_or(0))
        .activates_default(true)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&gettext(
        "Name of the Style",
    ))]);
    let same_background = gtk::CheckButton::with_label(&gettext(
        "Keep this background, whatever the colors of the image",
    ));
    same_background.set_visible(follows_the_image);
    if let Some(label) = same_background.last_child().and_downcast::<gtk::Label>() {
        label.set_wrap(true);
    }
    let fields = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .build();
    fields.append(&entry);
    fields.append(&same_background);
    question.set_extra_child(Some(&fields));
    question.add_response(CANCEL, &gettext("_Cancel"));
    question.add_response(KEEP, &gettext("_Save"));
    question.set_response_appearance(KEEP, adw::ResponseAppearance::Suggested);
    question.set_response_enabled(KEEP, false);
    question.set_default_response(Some(KEEP));
    question.set_close_response(CANCEL);
    entry.connect_changed(glib::clone!(
        #[weak]
        question,
        move |entry| {
            let name = style_name(&entry.text());
            let replaces = name.as_deref().is_some_and(|name| styles.is_known(name));
            question.set_response_enabled(KEEP, name.is_some());
            question.set_response_label(
                KEEP,
                &if replaces {
                    gettext("_Replace")
                } else {
                    gettext("_Save")
                },
            );
        }
    ));
    question.connect_response(
        Some(KEEP),
        glib::clone!(
            #[weak]
            entry,
            #[weak]
            same_background,
            move |_, _| keep(&entry.text(), same_background.is_active())
        ),
    );
    question.present(Some(parent));
    entry.grab_focus();
    question
}

pub fn ask_before_forgetting(
    parent: &impl IsA<gtk::Widget>,
    name: &str,
    forget: impl Fn() + 'static,
) -> adw::AlertDialog {
    let question = adw::AlertDialog::new(
        Some(&gettext("Delete the Style “{name}”?").replace("{name}", name)),
        Some(&gettext("Your images do not change.")),
    );
    question.add_response(CANCEL, &gettext("_Cancel"));
    question.add_response(DELETE, &gettext("_Delete"));
    question.set_response_appearance(DELETE, adw::ResponseAppearance::Destructive);
    question.set_default_response(Some(CANCEL));
    question.set_close_response(CANCEL);
    question.connect_response(Some(DELETE), move |_, _| forget());
    question.present(Some(parent));
    question
}
