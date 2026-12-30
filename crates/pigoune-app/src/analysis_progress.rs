use std::time::Duration;

use adw::subclass::prelude::ObjectSubclassIsExt;
use gettextrs::gettext;
use gtk::glib;

use crate::chart_slices::ratio;
use crate::window::PigouneWindow;

pub(crate) const MEASURED_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalysisProgress {
    pub waiting: u64,
    pub total: u64,
}

impl AnalysisProgress {
    pub fn done(self) -> u64 {
        self.total.saturating_sub(self.waiting)
    }

    pub fn fraction(self) -> f64 {
        ratio(self.done(), self.total)
    }

    pub fn percent_text(self) -> String {
        let percent = self
            .done()
            .saturating_mul(100)
            .checked_div(self.total)
            .unwrap_or(0);
        gettext("{percent}%").replace("{percent}", &percent.to_string())
    }
}

impl PigouneWindow {
    pub(crate) fn analysis_progress(&self) -> AnalysisProgress {
        let (waiting, total) = self.analysis_backlog();
        AnalysisProgress { waiting, total }
    }

    pub(crate) fn follow_analysis(&self) {
        if self.imp().analysis_is_followed.replace(true) {
            return;
        }
        glib::timeout_add_local(
            MEASURED_EVERY,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if window.is_in_the_middle_of_a_gesture() {
                        return glib::ControlFlow::Continue;
                    }
                    window.show_new_results();
                    let sidebar_waits = window.show_analysis_in_sidebar();
                    let library_info_waits = window.show_analysis_in_library_info();
                    if sidebar_waits || library_info_waits {
                        return glib::ControlFlow::Continue;
                    }
                    window.imp().analysis_is_followed.set(false);
                    glib::ControlFlow::Break
                }
            ),
        );
    }

    fn is_in_the_middle_of_a_gesture(&self) -> bool {
        let activity = &self.imp().activity;
        !activity.is_calm() && !activity.is_in_a_lull()
    }

    fn analysis_is_running(&self) -> bool {
        self.imp().analysing_colors.get() || self.imp().reading_image_text.get()
    }

    fn show_analysis_in_sidebar(&self) -> bool {
        let is_running = self.analysis_is_running();
        if is_running {
            self.check_reader();
        }
        let is_counted = is_running && self.knows_what_to_read();
        let progress = is_counted
            .then(|| self.analysis_progress())
            .filter(|progress| progress.waiting > 0);
        self.imp().sidebar.show_analysis(progress);
        is_running
    }

    pub(crate) fn show_analysis_in_library_info(&self) -> bool {
        self.imp()
            .library_info
            .upgrade()
            .is_some_and(|dialog| dialog.show_analysis(self.analysis_progress()))
    }

    pub(crate) fn hide_a_finished_analysis(&self) {
        if !self.analysis_is_running() {
            self.imp().sidebar.show_analysis(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AnalysisProgress;

    #[test]
    fn a_hundred_percent_is_only_announced_at_the_very_end() {
        let shown = |waiting, total| AnalysisProgress { waiting, total }.percent_text();

        assert_eq!(shown(7078, 11_796), "39%");
        assert_eq!(shown(1, 50_000), "99%");
        assert_eq!(shown(0, 50_000), "100%");
        assert_eq!(shown(2, 2), "0%");
        assert_eq!(shown(0, 0), "0%");
        assert_eq!(shown(5, 3), "0%");
    }
}
