use adw::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};

const CLOSE_RESPONSE: &str = "close";

pub fn explained_over(
    parent: &impl IsA<gtk::Widget>,
    heading: String,
) -> impl FnOnce(Result<(), glib::Error>) + 'static {
    let parent = parent.as_ref().downgrade();
    move |launched| {
        if let (Err(error), Some(parent)) = (launched, parent.upgrade())
            && !is_dismissed(&error)
        {
            explain_over(&parent, &heading, error.message());
        }
    }
}

pub fn explain_over(parent: &impl IsA<gtk::Widget>, heading: &str, reason: &str) {
    let alert = adw::AlertDialog::new(Some(heading), Some(reason));
    alert.add_response(CLOSE_RESPONSE, &gettext("_Close"));
    alert.present(Some(parent));
}

pub fn is_dismissed(error: &glib::Error) -> bool {
    matches!(
        error.kind::<gtk::DialogError>(),
        Some(gtk::DialogError::Dismissed | gtk::DialogError::Cancelled)
    ) || error.matches(gio::IOErrorEnum::Cancelled)
}
