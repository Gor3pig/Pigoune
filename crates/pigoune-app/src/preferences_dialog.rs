use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

use crate::image_text_reading;
use crate::languages;
use crate::list_look;
use crate::relaunch;
use crate::settings;
use crate::shortcuts_page;
use crate::toasts;

const PAGES: [&str; 3] = ["general_page", "display_page", "behaviour_page"];
const RESOURCE: &str = "/io/github/gor3pig/Pigoune/ui/preferences-dialog.ui";

const IMAGE_TEXT_LANGUAGES: [(&str, &str); 8] = [
    ("en", "eng"),
    ("fr", "fra"),
    ("de", "deu"),
    ("es", "spa"),
    ("it", "ita"),
    ("nl", "nld"),
    ("pl", "pol"),
    ("pt_BR", "por"),
];

const TILE_BACKGROUNDS: [&str; 5] = ["transparent", "white", "grey", "black", "checkerboard"];

pub fn present(parent: &impl IsA<gtk::Widget>, settings: &gio::Settings) {
    let builder = gtk::Builder::from_resource(RESOURCE);
    for (row, key) in [
        ("reopen_last_library_row", settings::REOPEN_LAST_LIBRARY),
        ("restore_last_view_row", settings::RESTORE_LAST_VIEW),
        ("show_whats_new_row", settings::SHOW_WHATS_NEW),
        ("show_names_row", settings::SHOW_NAMES),
        ("names_clickable_row", settings::NAMES_CLICKABLE),
        ("animate_on_hover_row", settings::ANIMATE_ON_HOVER),
        ("show_list_footer_row", settings::SHOW_LIST_FOOTER),
        ("show_counts_row", settings::SHOW_COUNTS),
        ("show_tags_row", settings::SHOW_TAGS),
        ("show_formats_row", settings::SHOW_FORMATS),
        ("double_click_opens_row", settings::DOUBLE_CLICK_OPENS),
        ("search_everywhere_row", settings::SEARCH_EVERYWHERE),
        ("read_image_text_row", settings::READ_IMAGE_TEXT),
        (
            "show_smart_collections_row",
            settings::SHOW_SMART_COLLECTIONS,
        ),
        ("confirm_empty_trash_row", settings::CONFIRM_EMPTY_TRASH),
        ("auto_empty_trash_row", settings::AUTO_EMPTY_TRASH),
    ] {
        if let Some(row) = builder.object::<adw::SwitchRow>(row) {
            settings.bind(key, &row, "active").build();
        }
    }
    if let Some(group) = builder.object::<adw::PreferencesGroup>("image_text_languages_group") {
        let _ = follow_image_text_languages(&group, settings);
    }
    if let Some(row) = builder.object::<adw::SpinRow>("recent_libraries_row") {
        follow_recent_libraries_limit(&row, settings);
    }
    if let Some(row) = builder.object::<adw::ComboRow>("tile_background_row") {
        follow_tile_background(&row, settings);
    }
    for (row, key, choices) in [
        (
            "list_thumbnail_size_row",
            settings::LIST_THUMBNAIL_SIZE,
            &list_look::SIZES,
        ),
        ("mosaic_size_row", settings::MOSAIC_SIZE, &list_look::SIZES),
        (
            "list_density_row",
            settings::LIST_DENSITY,
            &list_look::DENSITIES,
        ),
        (
            "mosaic_spacing_row",
            settings::MOSAIC_SPACING,
            &list_look::SPACINGS,
        ),
    ] {
        if let Some(row) = builder.object::<adw::ComboRow>(row) {
            follow_choice(&row, settings, key, choices);
        }
    }
    let Some(dialog) = builder.object::<adw::PreferencesDialog>("dialog") else {
        return;
    };
    let pages: Vec<adw::PreferencesPage> = PAGES
        .iter()
        .filter_map(|page| builder.object::<adw::PreferencesPage>(*page))
        .collect();
    if let Some(row) = builder.object::<adw::ComboRow>("language_row") {
        follow_language(&row, settings, &dialog, application_of(parent));
    }
    if let (Some(group), Some(restore)) = (
        builder.object::<adw::PreferencesGroup>("shortcuts_group"),
        builder.object::<adw::ButtonRow>("restore_shortcuts_row"),
    ) {
        shortcuts_page::populate(&dialog, &group, &restore, settings);
    }
    let conditional_row = builder.object::<adw::SwitchRow>("names_clickable_row");
    dialog.connect_map(move |dialog| fit_to_content(dialog, &pages, conditional_row.as_ref()));
    dialog.present(Some(parent));
}

pub(crate) fn follow_image_text_languages(
    group: &adw::PreferencesGroup,
    settings: &gio::Settings,
) -> Vec<adw::SwitchRow> {
    let chosen: Vec<String> = settings
        .strv(settings::IMAGE_TEXT_LANGUAGES)
        .iter()
        .map(ToString::to_string)
        .collect();
    let read = image_text_reading::languages_to_read(&chosen);
    let rows: Rc<Vec<(&'static str, adw::SwitchRow)>> = Rc::new(
        IMAGE_TEXT_LANGUAGES
            .iter()
            .map(|(code, engine_code)| {
                let row = adw::SwitchRow::new();
                row.set_title(&languages::native_name(code));
                row.set_active(read.contains(engine_code));
                group.add(&row);
                (*code, row)
            })
            .collect(),
    );
    let adjusting = Rc::new(Cell::new(false));
    for (_, row) in rows.iter() {
        row.connect_active_notify(glib::clone!(
            #[strong]
            settings,
            #[strong]
            rows,
            #[strong]
            adjusting,
            move |row| {
                if adjusting.get() {
                    return;
                }
                let codes: Vec<&str> = rows
                    .iter()
                    .filter(|(_, other)| other.is_active())
                    .map(|(code, _)| *code)
                    .collect();
                if codes.is_empty() {
                    adjusting.set(true);
                    row.set_active(true);
                    adjusting.set(false);
                    return;
                }
                let _ = settings.set_strv(settings::IMAGE_TEXT_LANGUAGES, codes);
            }
        ));
    }
    rows.iter().map(|(_, row)| row.clone()).collect()
}

fn application_of(widget: &impl IsA<gtk::Widget>) -> Option<adw::Application> {
    widget
        .as_ref()
        .root()
        .and_downcast::<gtk::Window>()
        .and_then(|window| window.application())
        .and_downcast::<adw::Application>()
}

fn follow_language(
    row: &adw::ComboRow,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    application: Option<adw::Application>,
) {
    let mut codes = vec![String::new()];
    codes.extend(languages::available());
    let names: Vec<String> = codes
        .iter()
        .map(|code| {
            if code.is_empty() {
                gettext("System Language")
            } else {
                languages::native_name(code)
            }
        })
        .collect();
    let model = gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    row.set_model(Some(&model));
    let current = settings.string(settings::LANGUAGE);
    let position = codes
        .iter()
        .position(|code| *code == current.as_str())
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(0);
    row.set_selected(position);
    let message = gettext("Restart Pigoune to use the new language");
    let restart = gettext("_Restart");
    row.connect_selected_notify(glib::clone!(
        #[strong]
        settings,
        #[weak]
        dialog,
        move |row| {
            let chosen = usize::try_from(row.selected())
                .ok()
                .and_then(|index| codes.get(index))
                .cloned()
                .unwrap_or_default();
            if chosen == settings.string(settings::LANGUAGE).as_str() {
                return;
            }
            settings::store_string(&settings, settings::LANGUAGE, &chosen);
            let toast = adw::Toast::new(&message);
            if let Some(application) = application.clone() {
                toast.set_button_label(Some(&restart));
                toast.connect_button_clicked(move |_| relaunch::relaunch(&application));
            }
            toasts::announce_in_preferences(&dialog, &toast);
        }
    ));
}

fn follow_recent_libraries_limit(row: &adw::SpinRow, settings: &gio::Settings) {
    row.set_value(f64::from(settings.int(settings::RECENT_LIBRARIES_LIMIT)));
    row.connect_value_notify(glib::clone!(
        #[strong]
        settings,
        move |row| {
            settings::store_int(
                &settings,
                settings::RECENT_LIBRARIES_LIMIT,
                whole_number(row.value()),
            );
        }
    ));
}

fn follow_tile_background(row: &adw::ComboRow, settings: &gio::Settings) {
    let current = settings.string(settings::TILE_BACKGROUND);
    let position = TILE_BACKGROUNDS
        .iter()
        .position(|background| *background == current.as_str())
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(0);
    row.set_selected(position);
    row.connect_selected_notify(glib::clone!(
        #[strong]
        settings,
        move |row| {
            let chosen = usize::try_from(row.selected())
                .ok()
                .and_then(|index| TILE_BACKGROUNDS.get(index))
                .copied()
                .unwrap_or(TILE_BACKGROUNDS[0]);
            settings::store_string(&settings, settings::TILE_BACKGROUND, chosen);
        }
    ));
}

fn follow_choice(
    row: &adw::ComboRow,
    settings: &gio::Settings,
    key: &'static str,
    choices: &'static [&'static str; 3],
) {
    let position = |value: &str| {
        choices
            .iter()
            .position(|size| *size == value)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(1)
    };
    row.set_selected(position(settings.string(key).as_str()));
    row.connect_selected_notify(glib::clone!(
        #[strong]
        settings,
        move |row| {
            let chosen = usize::try_from(row.selected())
                .ok()
                .and_then(|index| choices.get(index))
                .copied()
                .unwrap_or(choices[1]);
            settings::store_string(&settings, key, chosen);
        }
    ));
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the spin row holds small whole numbers"
)]
fn whole_number(value: f64) -> i32 {
    value.round() as i32
}

fn fit_to_content(
    dialog: &adw::PreferencesDialog,
    pages: &[adw::PreferencesPage],
    conditional_row: Option<&adw::SwitchRow>,
) {
    let was_visible = conditional_row.is_some_and(WidgetExt::get_visible);
    if let Some(row) = conditional_row {
        row.set_visible(true);
    }
    let width = dialog.content_width();
    let content = pages
        .iter()
        .filter_map(|page| descendant::<gtk::Viewport>(page.upcast_ref()))
        .map(|viewport| viewport.measure(gtk::Orientation::Vertical, width).1)
        .max()
        .unwrap_or(0);
    let header = descendant::<adw::HeaderBar>(dialog.upcast_ref()).map_or(0, |header| {
        header.measure(gtk::Orientation::Vertical, width).1
    });
    if let Some(row) = conditional_row {
        row.set_visible(was_visible);
    }
    if content > 0 {
        dialog.set_content_height(content + header);
    }
}

fn descendant<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Option<T> {
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Ok(found) = current.clone().downcast::<T>() {
            return Some(found);
        }
        if let Some(found) = descendant::<T>(&current) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
