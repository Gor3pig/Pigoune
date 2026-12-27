use std::path::Path;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::flatpak_updates;
use crate::host_path;
use crate::settings;

pub fn follow(builder: &gtk::Builder, settings: &gio::Settings) {
    let rows = (
        builder.object::<adw::SwitchRow>("only_keep_screenshots_here_row"),
        builder.object::<adw::ActionRow>("screenshots_folder_row"),
        builder.object::<gtk::Button>("screenshots_folder_button"),
    );
    if let (Some(switch), Some(folder_row), Some(button)) = rows {
        let rows = Rows {
            switch,
            folder_row,
            settings: settings.clone(),
            needs_a_folder: flatpak_updates::is_sandboxed(),
        };
        rows.connect(&button, Rows::choose_folder);
    }
}

#[derive(Clone)]
pub struct Rows {
    pub switch: adw::SwitchRow,
    pub folder_row: adw::ActionRow,
    pub settings: gio::Settings,
    pub needs_a_folder: bool,
}

impl Rows {
    pub fn connect(&self, button: &gtk::Button, choose: fn(&Self)) {
        self.settings
            .bind(settings::ONLY_KEEP_SCREENSHOTS_HERE, &self.switch, "active")
            .build();
        self.show_folder();
        let settings = &self.settings;
        let needs_a_folder = self.needs_a_folder;
        self.switch.connect_active_notify(glib::clone!(
            #[strong]
            settings,
            #[weak(rename_to = folder_row)]
            self.folder_row,
            move |switch| {
                let rows = Self {
                    switch: switch.clone(),
                    folder_row,
                    settings: settings.clone(),
                    needs_a_folder,
                };
                rows.show_folder();
                if rows.lacks_a_folder() {
                    choose(&rows);
                }
            }
        ));
        button.connect_clicked(glib::clone!(
            #[strong]
            settings,
            #[weak(rename_to = switch)]
            self.switch,
            #[weak(rename_to = folder_row)]
            self.folder_row,
            move |_| choose(&Self {
                switch,
                folder_row,
                settings: settings.clone(),
                needs_a_folder,
            })
        ));
    }

    fn lacks_a_folder(&self) -> bool {
        self.needs_a_folder
            && self.switch.is_active()
            && settings::screenshots_folder(&self.settings).is_none()
    }

    fn show_folder(&self) {
        self.folder_row
            .set_visible(self.needs_a_folder && self.switch.is_active());
        let shown = settings::screenshots_folder(&self.settings).map_or_else(
            || gettext("Not chosen"),
            |folder| host_path::shown_path(&folder).display().to_string(),
        );
        self.folder_row.set_subtitle(&shown);
    }

    fn choose_folder(&self) {
        let rows = self.clone();
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::builder()
                .title(gettext("Choose Your Desktop’s Screenshots Folder"))
                .modal(true)
                .build();
            if let Some(pictures) = glib::user_special_dir(glib::UserDirectory::Pictures) {
                dialog.set_initial_folder(Some(&gio::File::for_path(pictures)));
            }
            let parent = rows.switch.root().and_downcast::<gtk::Window>();
            let chosen = dialog.select_folder_future(parent.as_ref()).await;
            let folder = chosen.ok().and_then(|folder| folder.path());
            rows.folder_answered(folder.as_deref());
        });
    }

    pub fn folder_answered(&self, chosen: Option<&Path>) {
        if let Some(folder) = chosen.and_then(Path::to_str) {
            settings::store_string(&self.settings, settings::SCREENSHOTS_FOLDER, folder);
        }
        if self.lacks_a_folder() {
            self.switch.set_active(false);
        }
        self.show_folder();
    }
}
