use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::gio;
use pigoune_core::{AssetFilter, AssetView};

use crate::library_info_dialog::{ImageTextProgress, paused_text, read_images_text};
use crate::settings;
use crate::window::PigouneWindow;

const CARD_WIDTH: i32 = 480;
const BAR_WIDTH: i32 = 300;
const TEXT_ICON: &str = "insert-text-symbolic";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Nothing,
    Invitation,
    Reminder,
    Reading { done: u64, total: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitationState {
    NeverShown,
    ShownForThisSearch,
    ShownBefore,
}

pub struct SearchSituation {
    pub is_reading_on: bool,
    pub reader_works: bool,
    pub invitation: InvitationState,
    pub progress: Option<(u64, u64)>,
}

#[must_use]
pub fn notice_for(situation: &SearchSituation) -> Notice {
    match (situation.is_reading_on, situation.progress) {
        _ if !situation.reader_works => Notice::Nothing,
        (true, Some((done, total))) if done < total => Notice::Reading { done, total },
        (true, _) => Notice::Nothing,
        (false, _) if situation.invitation == InvitationState::ShownBefore => Notice::Reminder,
        (false, _) => Notice::Invitation,
    }
}

#[derive(Debug)]
pub struct NoticeWidgets {
    root: gtk::Box,
    invitation: gtk::ListBox,
    reminder: gtk::Label,
    bar: gtk::ProgressBar,
}

impl NoticeWidgets {
    pub fn new(settings: &gio::Settings) -> Self {
        let root = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .visible(false)
            .build();
        let reminder = dim_label(&gettext(
            "The search for the text in images is turned on in Preferences.",
        ));
        reminder.set_justify(gtk::Justification::Center);
        let bar = gtk::ProgressBar::builder()
            .width_request(BAR_WIDTH)
            .halign(gtk::Align::Center)
            .build();
        let invitation = invitation_card(settings);
        let clamp = adw::Clamp::builder()
            .maximum_size(CARD_WIDTH)
            .child(&invitation)
            .build();
        invitation
            .bind_property("visible", &clamp, "visible")
            .sync_create()
            .build();
        root.append(&bar);
        root.append(&clamp);
        root.append(&reminder);
        Self {
            root,
            invitation,
            reminder,
            bar,
        }
    }

    fn show(&self, notice: Notice) {
        self.root.set_visible(notice != Notice::Nothing);
        self.invitation.set_visible(notice == Notice::Invitation);
        self.reminder.set_visible(notice == Notice::Reminder);
        let fraction = match notice {
            Notice::Reading { done, total } => Some(share_of(done, total)),
            _ => None,
        };
        self.bar.set_visible(fraction.is_some());
        self.bar.set_fraction(fraction.unwrap_or_default());
    }
}

fn share_of(done: u64, total: u64) -> f64 {
    let thousandths = done.saturating_mul(1000) / total.max(1);
    f64::from(u16::try_from(thousandths).unwrap_or(1000)) / 1000.0
}

fn dim_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(["dimmed", "caption"])
        .wrap(true)
        .build()
}

fn invitation_card(settings: &gio::Settings) -> gtk::ListBox {
    let switch = adw::SwitchRow::builder()
        .title(gettext("Search the Text in Images"))
        .subtitle(gettext(
            "This word may be written in an image. Pigoune reads your images on this computer only.",
        ))
        .build();
    let icon = gtk::Image::builder()
        .icon_name(TEXT_ICON)
        .css_classes(["accent"])
        .build();
    switch.add_prefix(&icon);
    settings
        .bind(settings::READ_IMAGE_TEXT, &switch, "active")
        .build();
    let later = dim_label(&gettext(
        "You can also turn it on later in Preferences › Behavior.",
    ));
    later.set_xalign(0.0);
    later.set_margin_top(12);
    later.set_margin_bottom(12);
    later.set_margin_start(12);
    later.set_margin_end(12);
    let later_row = gtk::ListBoxRow::builder()
        .child(&later)
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .build();
    let card = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    card.append(&switch);
    card.append(&later_row);
    card
}

impl PigouneWindow {
    fn search_situation(&self) -> SearchSituation {
        let imp = self.imp();
        let progress = match self.image_text_progress() {
            Some(ImageTextProgress::Read { done, total, .. }) => Some((
                done.saturating_add(imp.image_texts_out_of_reach.get()),
                total,
            )),
            _ => None,
        };
        SearchSituation {
            is_reading_on: self.image_text_is_wanted(),
            reader_works: imp.image_text_setup.borrow().is_some(),
            invitation: if imp.is_invited_to_read_images.get() {
                InvitationState::ShownForThisSearch
            } else if self.settings().boolean(settings::IMAGE_TEXT_SUGGESTED) {
                InvitationState::ShownBefore
            } else {
                InvitationState::NeverShown
            },
            progress,
        }
    }

    pub(crate) fn forget_the_invitation(&self) {
        self.imp().is_invited_to_read_images.set(false);
    }

    pub(crate) fn hide_search_notice(&self) {
        if let Some(widgets) = self.imp().search_notice.get() {
            widgets.show(Notice::Nothing);
        }
    }

    pub(crate) fn show_search_notice(&self, view: AssetView, filter: &AssetFilter) {
        let concerned = view != AssetView::Trash
            && filter.chosen_filters() == 0
            && !filter.text.trim().is_empty();
        if !concerned {
            self.hide_search_notice();
            return;
        }
        self.check_reader_for_search();
        let notice = notice_for(&self.search_situation());
        let imp = self.imp();
        if notice == Notice::Invitation && !imp.is_invited_to_read_images.replace(true) {
            settings::store_bool(self.settings(), settings::IMAGE_TEXT_SUGGESTED, true);
        }
        let page = imp.asset_grid.nothing_page();
        let widgets = imp.search_notice.get_or_init(|| {
            let widgets = NoticeWidgets::new(self.settings());
            page.set_child(Some(&widgets.root));
            widgets
        });
        widgets.show(notice);
        if let Notice::Reading { done, total } = notice {
            let (title, outlook) = if imp.is_saving_power.get() {
                (gettext("Reading Paused"), paused_text())
            } else {
                (
                    gettext("Reading Your Images…"),
                    gettext("The images that contain “{query}” will appear here.").replace(
                        "{query}",
                        &gtk::glib::markup_escape_text(filter.text.trim()),
                    ),
                )
            };
            page.set_title(&title);
            page.set_description(Some(&format!(
                "{}\n{outlook}",
                read_images_text(done, total)
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{InvitationState, Notice, SearchSituation, notice_for};

    fn off() -> SearchSituation {
        SearchSituation {
            is_reading_on: false,
            reader_works: true,
            invitation: InvitationState::NeverShown,
            progress: None,
        }
    }

    #[test]
    fn the_invitation_shows_once_then_a_reminder_replaces_it() {
        let first = off();
        let same_search = SearchSituation {
            invitation: InvitationState::ShownForThisSearch,
            ..off()
        };
        let next_search = SearchSituation {
            invitation: InvitationState::ShownBefore,
            ..off()
        };

        assert_eq!(notice_for(&first), Notice::Invitation);
        assert_eq!(notice_for(&same_search), Notice::Invitation);
        assert_eq!(notice_for(&next_search), Notice::Reminder);
    }

    #[test]
    fn nothing_is_offered_without_a_reader() {
        let situation = SearchSituation {
            reader_works: false,
            ..off()
        };

        assert_eq!(notice_for(&situation), Notice::Nothing);
    }

    #[test]
    fn the_progress_shows_until_every_image_is_read() {
        let reading = |done| SearchSituation {
            is_reading_on: true,
            progress: Some((done, 10)),
            ..off()
        };

        assert_eq!(
            notice_for(&reading(4)),
            Notice::Reading { done: 4, total: 10 }
        );
        assert_eq!(notice_for(&reading(10)), Notice::Nothing);
    }
}
