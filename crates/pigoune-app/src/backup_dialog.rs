use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::{gio, glib};
use pigoune_core::{
    BackupError, BackupPlan, BackupProgress, BackupReport, LibraryError, free_backup_path,
};

use crate::asset_facts;
use crate::backup_progress;
use crate::error_messages;
use crate::host_path;
use crate::launch_failure;

type PlanBuilder = Box<dyn Fn(bool) -> Result<BackupPlan, LibraryError>>;

const SETUP_PAGE: &str = "setup";
const PROGRESS_PAGE: &str = "progress";
const DONE_PAGE: &str = "done";
const FAILED_PAGE: &str = "failed";

mod imp {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use adw::subclass::prelude::*;
    use gtk::glib;

    use super::PlanBuilder;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/backup-dialog.ui")]
    pub struct PigouneBackupDialog {
        #[template_child]
        pub pages: TemplateChild<gtk::Stack>,
        #[template_child]
        pub cancel_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub start_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub location_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub file_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub last_backup_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub trash_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub verify_row: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub phase_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub progress_bar: TemplateChild<gtk::ProgressBar>,
        #[template_child]
        pub status_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub done_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub failed_page: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub show_button: TemplateChild<gtk::Button>,
        pub folder: RefCell<Option<PathBuf>>,
        pub library_name: RefCell<String>,
        pub archive: RefCell<Option<PathBuf>>,
        pub build_plan: RefCell<Option<PlanBuilder>>,
        pub on_backed_up: RefCell<Option<Box<dyn Fn()>>>,
        pub cancel_requested: Arc<AtomicBool>,
        pub running: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneBackupDialog {
        const NAME: &'static str = "PigouneBackupDialog";
        type Type = super::PigouneBackupDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneBackupDialog {}
    impl WidgetImpl for PigouneBackupDialog {}
    impl AdwDialogImpl for PigouneBackupDialog {}
}

glib::wrapper! {
    pub struct PigouneBackupDialog(ObjectSubclass<imp::PigouneBackupDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl PigouneBackupDialog {
    pub fn is_running(&self) -> bool {
        self.imp().running.get()
    }

    pub fn new(
        library_name: &str,
        trashed_assets: usize,
        build_plan: impl Fn(bool) -> Result<BackupPlan, LibraryError> + 'static,
    ) -> Self {
        let dialog: Self = glib::Object::new();
        let imp = dialog.imp();
        imp.library_name.replace(library_name.to_owned());
        imp.build_plan.replace(Some(Box::new(build_plan)));
        dialog.describe_trash(trashed_assets);
        dialog
    }

    pub fn show_last_backup(&self, moment_unix_ms: Option<i64>) {
        if moment_unix_ms.is_some() {
            self.imp()
                .last_backup_row
                .set_subtitle(&asset_facts::file_date_text(moment_unix_ms));
        }
    }

    pub fn connect_backed_up(&self, callback: impl Fn() + 'static) {
        self.imp().on_backed_up.replace(Some(Box::new(callback)));
    }

    fn describe_trash(&self, trashed_assets: usize) {
        let row = &self.imp().trash_row;
        if trashed_assets == 0 {
            row.set_subtitle(&gettext("The trash is empty"));
            row.set_sensitive(false);
            return;
        }
        row.set_subtitle(
            &ngettext(
                "Also saves the {count} asset in the trash",
                "Also saves the {count} assets in the trash",
                u32::try_from(trashed_assets).unwrap_or(u32::MAX),
            )
            .replace("{count}", &trashed_assets.to_string()),
        );
    }

    #[template_callback]
    fn on_cancel_clicked(&self) {
        let imp = self.imp();
        if imp.running.get() {
            imp.cancel_requested.store(true, Ordering::Relaxed);
            imp.cancel_button.set_sensitive(false);
            imp.cancel_button.set_label(&gettext("Canceling…"));
        } else {
            self.close();
        }
    }

    #[template_callback]
    fn on_choose_location_clicked(&self) {
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            dialog.choose_location().await;
        });
    }

    #[template_callback]
    fn on_start_clicked(&self) {
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            dialog.run_backup().await;
        });
    }

    #[template_callback]
    fn on_show_clicked(&self) {
        let Some(archive) = self.imp().archive.borrow().clone() else {
            return;
        };
        let window = self.root().and_downcast::<gtk::Window>();
        gtk::FileLauncher::new(Some(&gio::File::for_path(archive))).open_containing_folder(
            window.as_ref(),
            gio::Cancellable::NONE,
            launch_failure::explained_over(self, gettext("Unable to Open the Folder")),
        );
    }

    async fn choose_location(&self) {
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("Choose a Folder"))
            .modal(true)
            .build();
        let parent_window = self.root().and_downcast::<gtk::Window>();
        let Ok(folder) = file_dialog
            .select_folder_future(parent_window.as_ref())
            .await
        else {
            return;
        };
        let Some(location) = folder.path() else {
            return;
        };
        self.choose_folder(location);
    }

    pub fn choose_folder(&self, folder: PathBuf) {
        let imp = self.imp();
        imp.location_row
            .set_subtitle(&host_path::shown_path(&folder).to_string_lossy());
        let archive = self.next_archive_in(&folder);
        imp.file_row.set_subtitle(&file_name_of(&archive));
        imp.folder.replace(Some(folder));
        imp.start_button.set_sensitive(true);
    }

    fn next_archive_in(&self, folder: &Path) -> PathBuf {
        let date = glib::DateTime::now_local()
            .ok()
            .and_then(|now| now.format("%Y-%m-%d").ok())
            .map(|text| text.to_string())
            .unwrap_or_default();
        let stem = format!("{} {date}", self.imp().library_name.borrow());
        free_backup_path(folder, stem.trim())
    }

    async fn run_backup(&self) {
        let imp = self.imp();
        let Some(folder) = imp.folder.borrow().clone() else {
            return;
        };
        let include_trash = imp.trash_row.is_active() && imp.trash_row.is_sensitive();
        let verify = imp.verify_row.is_active();
        let plan = imp
            .build_plan
            .borrow()
            .as_ref()
            .map(|build_plan| build_plan(include_trash));
        let plan = match plan {
            Some(Ok(plan)) => plan,
            Some(Err(error)) => {
                self.show_failure(&error_messages::describe_backup(&error.into()));
                return;
            }
            None => return,
        };
        let archive = self.next_archive_in(&folder);
        imp.archive.replace(Some(archive.clone()));
        self.show_running();
        let (sender, receiver) = async_channel::unbounded();
        let cancel_requested = Arc::clone(&imp.cancel_requested);
        let target = archive.clone();
        let work = gio::spawn_blocking(move || {
            plan.run(&target, verify, |progress| {
                let _ = sender.send_blocking(progress);
                if cancel_requested.load(Ordering::Relaxed) {
                    std::ops::ControlFlow::Break(())
                } else {
                    std::ops::ControlFlow::Continue(())
                }
            })
        });
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = dialog)]
            self,
            async move {
                while let Ok(progress) = receiver.recv().await {
                    dialog.show_progress(progress);
                }
            }
        ));
        let outcome = work.await;
        imp.running.set(false);
        self.set_can_close(true);
        match outcome {
            Ok(Ok(Some(report))) => {
                if let Some(on_backed_up) = imp.on_backed_up.borrow().as_ref() {
                    on_backed_up();
                }
                self.show_done(&report);
            }
            Ok(Ok(None)) => {
                self.force_close();
            }
            Ok(Err(error)) => self.show_failure(&error_messages::describe_backup(&error)),
            Err(_) => self.show_failure(&error_messages::describe_backup(&BackupError::Library(
                LibraryError::Io(std::io::Error::other("the backup stopped unexpectedly")),
            ))),
        }
    }

    fn show_running(&self) {
        let imp = self.imp();
        imp.running.set(true);
        self.set_can_close(false);
        imp.start_button.set_visible(false);
        imp.phase_label.set_label(&gettext("Preparing…"));
        imp.progress_bar.set_fraction(0.0);
        imp.pages.set_visible_child_name(PROGRESS_PAGE);
    }

    pub fn show_progress(&self, progress: BackupProgress) {
        let imp = self.imp();
        imp.phase_label
            .set_label(&backup_progress::phase_text(progress.phase));
        imp.progress_bar
            .set_fraction(backup_progress::fraction(&progress));
        imp.status_label
            .set_label(&backup_progress::status_text(&progress));
    }

    pub(crate) fn show_done(&self, report: &BackupReport) {
        let imp = self.imp();
        imp.archive.replace(Some(report.archive.clone()));
        let mut lines = vec![
            file_name_of(&report.archive),
            ngettext(
                "{count} file, {size}",
                "{count} files, {size}",
                u32::try_from(report.files).unwrap_or(u32::MAX),
            )
            .replace("{count}", &report.files.to_string())
            .replace("{size}", &backup_progress::size_text(report.bytes)),
        ];
        if report.verified {
            lines.push(gettext("The archive was verified."));
        }
        if report.unavailable > 0 {
            lines.push(backup_progress::missing_text(report.unavailable));
        }
        imp.done_page
            .set_description(Some(&glib::markup_escape_text(&lines.join("\n"))));
        self.show_end(DONE_PAGE);
        imp.show_button.grab_focus();
    }

    fn show_failure(&self, message: &str) {
        self.imp()
            .failed_page
            .set_description(Some(&glib::markup_escape_text(message)));
        self.show_end(FAILED_PAGE);
    }

    fn show_end(&self, page: &str) {
        let imp = self.imp();
        imp.start_button.set_visible(false);
        imp.cancel_button.set_sensitive(true);
        imp.cancel_button.set_label(&gettext("_Close"));
        imp.pages.set_visible_child_name(page);
    }

    pub fn shows_setup(&self) -> bool {
        self.imp().pages.visible_child_name().as_deref() == Some(SETUP_PAGE)
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
impl PigouneBackupDialog {
    pub(crate) fn end_description(&self) -> String {
        let description = self.imp().done_page.description();
        description.map_or_else(String::new, String::from)
    }
}
