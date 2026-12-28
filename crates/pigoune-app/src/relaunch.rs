use std::cell::Cell;
use std::process::Command;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::glib;

use crate::file_deletions;
use crate::flatpak_updates;
use crate::launch_failure;
use crate::window::PigouneWindow;

const REPLACE_OPTION: &str = "--gapplication-replace";

thread_local! {
    static RESTARTING: Cell<bool> = const { Cell::new(false) };
}

pub fn relaunch(application: &adw::Application) {
    let application = application.clone();
    glib::spawn_future_local(async move {
        if RESTARTING.replace(true) {
            return;
        }
        let _hold = application.hold();
        if may_leave(&application).await {
            restart(&application).await;
        }
        RESTARTING.set(false);
    });
}

pub(crate) async fn may_leave(application: &adw::Application) -> bool {
    while let Some(window) = application.active_window().and_downcast::<PigouneWindow>() {
        if !window.confirm_leaving().await {
            return false;
        }
        if !pigoune_core::deletions_are_underway() {
            return true;
        }
        window.close_until_files_are_deleted(application).await;
    }
    file_deletions::finished().await;
    true
}

async fn restart(application: &adw::Application) {
    let started = if flatpak_updates::is_sandboxed() {
        flatpak_updates::relaunch_in_sandbox()
            .await
            .map_err(|error| error.to_string())
    } else {
        start_again()
    };
    match started {
        Ok(()) => application.quit(),
        Err(error) => {
            glib::g_warning!("pigoune", "Unable to restart Pigoune: {error}");
            if application.windows().is_empty() {
                application.activate();
            }
            if let Some(window) = application.active_window() {
                launch_failure::explain_over(
                    &window,
                    &gettext("Unable to Restart Pigoune"),
                    &error,
                );
            }
        }
    }
}

fn start_again() -> Result<(), String> {
    let program = crate::config::this_program().map_err(|error| error.to_string())?;
    Command::new(program)
        .arg(REPLACE_OPTION)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
