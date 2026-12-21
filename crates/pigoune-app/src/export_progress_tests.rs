use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use pigoune_core::ExportProgress;

use crate::asset_grid::view_tests::settle;
use crate::import_progress_dialog::PigouneImportProgressDialog;

pub fn the_export_dialog_shows_the_count_the_bar_and_a_cancel_request() {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.present();
    let dialog = PigouneImportProgressDialog::new();
    let requests = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = std::rc::Rc::clone(&requests);
    dialog.connect_cancel_requested(move || counter.set(counter.get() + 1));
    dialog.present(Some(&window));
    settle(200);

    dialog.show_export_progress(ExportProgress { done: 3, total: 12 });

    assert_eq!(
        dialog.imp().status_label.label(),
        "3 files exported out of 12"
    );
    assert!((dialog.imp().progress_bar.fraction() - 0.25).abs() < 1e-9);
    dialog.imp().cancel_button.emit_clicked();
    assert_eq!(requests.get(), 1);
    assert!(!dialog.imp().cancel_button.is_sensitive());
    dialog.force_close();
    window.close();
}
