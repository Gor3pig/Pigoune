use adw::prelude::*;

use crate::asset_grid::view_tests::settle;
use crate::preferences_dialog;
use crate::settings;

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

pub fn the_thumbnail_size_rows_show_and_change_the_stored_sizes() {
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
