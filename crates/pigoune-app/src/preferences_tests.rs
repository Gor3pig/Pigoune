use std::time::{Duration, Instant};

use adw::prelude::*;

use crate::asset_grid::view_tests::settle;
use crate::preferences_dialog;
use crate::screenshot_preferences::Rows;
use crate::settings;

const LONGEST_WAIT: Duration = Duration::from_secs(10);

fn combo_titled(root: &gtk::Widget, title: &str) -> Option<adw::ComboRow> {
    if let Some(row) = root.downcast_ref::<adw::ComboRow>()
        && row.title() == title
    {
        return Some(row.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = combo_titled(&widget, title) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

pub fn the_preferences_window() {
    the_thumbnail_size_rows_show_and_change_the_stored_sizes();
    the_longest_page_names_are_shown_whole();
    screenshots_are_left_to_the_desktop_until_the_user_decides();
    a_sandboxed_pigoune_needs_the_folder_of_the_screenshots();
    the_folder_of_the_screenshots_is_asked_once_however_often_the_window_opens();
}

thread_local! {
    static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn the_folder_of_the_screenshots_is_asked_once_however_often_the_window_opens() {
    let _ = adw::init();
    let settings = settings::load_in_memory();
    let opened = || {
        let button = gtk::Button::new();
        let rows = Rows {
            switch: adw::SwitchRow::new(),
            folder_row: adw::ActionRow::new(),
            settings: settings.clone(),
            needs_a_folder: true,
        };
        rows.folder_row.add_suffix(&button);
        rows.connect(&button, |_| ASKED.with(|asked| asked.set(asked.get() + 1)));
        (rows, button)
    };
    let closed = opened().0.switch.downgrade();
    assert!(closed.upgrade().is_none(), "a closed window is forgotten");

    let (rows, button) = opened();
    rows.switch.set_active(true);
    assert_eq!(ASKED.with(std::cell::Cell::get), 1);
    button.emit_clicked();
    assert_eq!(ASKED.with(std::cell::Cell::get), 2);
}

fn screenshots_are_left_to_the_desktop_until_the_user_decides() {
    let _ = adw::init();
    let settings = settings::load_in_memory();
    assert!(!settings.boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE));
    assert_eq!(settings::screenshots_folder(&settings), None);
    let rows = screenshot_rows(&settings, false);

    rows.switch.set_active(true);

    assert!(settings.boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE));
    assert!(!rows.folder_row.is_visible(), "no folder is needed");
}

fn screenshot_rows(settings: &gtk::gio::Settings, needs_a_folder: bool) -> Rows {
    let rows = Rows {
        switch: adw::SwitchRow::new(),
        folder_row: adw::ActionRow::new(),
        settings: settings.clone(),
        needs_a_folder,
    };
    rows.connect(&gtk::Button::new(), |_| ());
    rows
}

fn a_sandboxed_pigoune_needs_the_folder_of_the_screenshots() {
    let _ = adw::init();
    let settings = settings::load_in_memory();
    let rows = screenshot_rows(&settings, true);
    assert!(!rows.folder_row.is_visible());

    rows.switch.set_active(true);
    assert!(rows.folder_row.is_visible());
    rows.folder_answered(None);
    assert!(
        !rows.switch.is_active(),
        "nothing can be deleted without it"
    );
    assert!(!settings.boolean(settings::ONLY_KEEP_SCREENSHOTS_HERE));

    let folder = std::path::PathBuf::from("/srv/Images & co/Captures d’écran");
    rows.switch.set_active(true);
    rows.folder_answered(Some(&folder));
    assert!(rows.switch.is_active());
    assert_eq!(settings::screenshots_folder(&settings), Some(folder));
    assert_eq!(
        rows.folder_row.subtitle().as_deref(),
        Some("/srv/Images & co/Captures d’écran")
    );
    rows.folder_answered(None);
    assert!(rows.switch.is_active(), "the earlier folder still serves");
}

fn the_thumbnail_size_rows_show_and_change_the_stored_sizes() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let settings = settings::load_in_memory();
    settings::store_string(&settings, settings::LIST_THUMBNAIL_SIZE, "large");
    settings::store_string(&settings, settings::MOSAIC_SIZE, "small");
    let window = adw::Window::new();
    window.set_default_size(800, 700);
    window.present();
    preferences_dialog::present(&window, &settings);
    settle(400);
    let dialog = window.visible_dialog().expect("the preferences are open");
    let root = dialog.upcast_ref::<gtk::Widget>();
    let list = combo_titled(root, "In the List").expect("the list row");
    let mosaic = combo_titled(root, "In the Mosaic").expect("the mosaic row");
    assert_eq!(list.selected(), 2, "the stored list size is shown");
    assert_eq!(mosaic.selected(), 0, "the stored mosaic size is shown");
    let spacing = combo_titled(root, "Spacing").expect("the spacing row");
    assert_eq!(spacing.selected(), 1, "normal is the default spacing");
    spacing.set_selected(2);
    assert_eq!(settings.string(settings::MOSAIC_SPACING), "spacious");
    let density = combo_titled(root, "Row Density").expect("the density row");
    assert_eq!(density.selected(), 1, "standard is the default density");
    density.set_selected(0);
    assert_eq!(settings.string(settings::LIST_DENSITY), "compact");
    list.set_selected(0);
    mosaic.set_selected(1);
    assert_eq!(settings.string(settings::LIST_THUMBNAIL_SIZE), "small");
    assert_eq!(settings.string(settings::MOSAIC_SIZE), "medium");
    dialog.close();
    window.close();
}

fn collect<T: IsA<gtk::Widget>>(root: &gtk::Widget, found: &mut Vec<T>) {
    if let Some(widget) = root.downcast_ref::<T>() {
        found.push(widget.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        collect(&widget, found);
        child = widget.next_sibling();
    }
}

fn the_longest_page_names_are_shown_whole() {
    const LONGEST_NAMES: [&str; 4] = [
        "Allgemein",
        "Visualizzazione",
        "Comportamiento",
        "Tastenkürzel",
    ];
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let settings = settings::load_in_memory();
    let window = adw::Window::new();
    window.set_default_size(1000, 700);
    window.present();
    preferences_dialog::present(&window, &settings);
    settle(300);
    let dialog = window.visible_dialog().expect("the preferences are open");
    let root = dialog.upcast_ref::<gtk::Widget>();
    let mut pages: Vec<adw::PreferencesPage> = Vec::new();
    collect(root, &mut pages);
    pages.retain(|page| !page.title().is_empty());
    assert_eq!(pages.len(), LONGEST_NAMES.len());
    for (page, name) in pages.iter().zip(LONGEST_NAMES) {
        page.set_title(name);
    }
    let whole_names = || {
        let mut labels: Vec<gtk::Label> = Vec::new();
        collect(root, &mut labels);
        labels
            .iter()
            .filter(|label| label.width() > 0 && !label.layout().is_ellipsized())
            .filter(|label| LONGEST_NAMES.contains(&label.text().as_str()))
            .count()
    };
    let started = Instant::now();
    while whole_names() < LONGEST_NAMES.len() && started.elapsed() < LONGEST_WAIT {
        settle(50);
    }
    assert_eq!(whole_names(), LONGEST_NAMES.len(), "a page name is cut");
    dialog.close();
    window.close();
}
