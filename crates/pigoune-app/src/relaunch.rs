use std::process::Command;

use adw::prelude::*;
use gettextrs::gettext;
use gtk::glib;

use crate::file_deletions;
use crate::flatpak_updates;
use crate::launch_failure;
use crate::window::PigouneWindow;

const REPLACE_OPTION: &str = "--gapplication-replace";

pub fn relaunch(application: &adw::Application) {
    let application = application.clone();
    glib::spawn_future_local(async move {
        file_deletions::finished().await;
        if let Some(window) = application.active_window().and_downcast::<PigouneWindow>()
            && !window.confirm_leaving().await
        {
            return;
        }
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
                if let Some(window) = application.active_window() {
                    launch_failure::explain_over(
                        &window,
                        &gettext("Unable to Restart Pigoune"),
                        &error,
                    );
                }
            }
        }
    });
}

fn start_again() -> Result<(), String> {
    let program = crate::config::this_program().map_err(|error| error.to_string())?;
    Command::new(program)
        .arg(REPLACE_OPTION)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}
