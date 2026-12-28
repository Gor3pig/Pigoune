use std::time::Duration;

use gtk::gio;

const LONGEST_SILENCE: Duration = Duration::from_secs(10);

pub async fn finished() {
    if pigoune_core::deletions_are_underway() {
        let _ = gio::spawn_blocking(wait).await;
    }
}

pub fn wait() {
    pigoune_core::wait_for_deletions(LONGEST_SILENCE);
}
