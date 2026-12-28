use std::time::Duration;

use gtk::glib;

const BETWEEN_LOOKS: Duration = Duration::from_millis(50);

pub async fn finished() {
    while pigoune_core::deletions_are_underway() {
        glib::timeout_future(BETWEEN_LOOKS).await;
    }
}
