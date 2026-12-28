use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::gettext;
use gtk::{gio, glib};
use pigoune_core::{
    BACKUP_EXTENSION, BackupProgress, RestoreReport, library_display_name, restore_backup,
};

use crate::backup_progress;
use crate::error_messages;
use crate::host_path;

type OpenCallback = Box<dyn Fn(&Path)>;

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

    use super::OpenCallback;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/restore-dialog.ui")]
    pub struct PigouneRestoreDialog {
        #[template_child]
        pub pages: TemplateChild<gtk::Stack>,
        #[template_child]
        pub cancel_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub start_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub archive_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub folder_row: TemplateChild<adw::ActionRow>,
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
        pub open_button: TemplateChild<gtk::Button>,
        pub archive: RefCell<Option<PathBuf>>,
        pub folder: RefCell<Option<PathBuf>>,
        pub restored: RefCell<Option<PathBuf>>,
        pub on_open: RefCell<Option<OpenCallback>>,
        pub cancel_requested: Arc<AtomicBool>,
        pub running: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneRestoreDialog {
        const NAME: &'static str = "PigouneRestoreDialog";
        type Type = super::PigouneRestoreDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneRestoreDialog {}
    impl WidgetImpl for PigouneRestoreDialog {}
    impl AdwDialogImpl for PigouneRestoreDialog {}
}

glib::wrapper! {
    pub struct PigouneRestoreDialog(ObjectSubclass<imp::PigouneRestoreDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl PigouneRestoreDialog {
    pub fn is_running(&self) -> bool {
        self.imp().running.get()
    }

    pub fn new(on_open: impl Fn(&Path) + 'static) -> Self {
        let dialog: Self = glib::Object::new();
        dialog.imp().on_open.replace(Some(Box::new(on_open)));
        dialog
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
    fn on_choose_archive_clicked(&self) {
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            dialog.choose_archive().await;
        });
    }

    #[template_callback]
    fn on_choose_folder_clicked(&self) {
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            dialog.choose_folder_with_chooser().await;
        });
    }

    #[template_callback]
    fn on_start_clicked(&self) {
        let dialog = self.clone();
        glib::spawn_future_local(async move {
            dialog.run_restore().await;
        });
    }

    #[template_callback]
    fn on_open_clicked(&self) {
        let imp = self.imp();
        let restored = imp.restored.borrow().clone();
        if let (Some(restored), Some(on_open)) = (restored, imp.on_open.borrow().as_ref()) {
            on_open(&restored);
        }
        self.close();
    }

    async fn choose_archive(&self) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&gettext("Backups")));
        filter.add_suffix(BACKUP_EXTENSION);
        filter.add_mime_type("application/zip");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let file_dialog = gtk::FileDialog::builder()
            .title(gettext("Choose a Backup"))
            .filters(&filters)
            .modal(true)
            .build();
        let parent_window = self.root().and_downcast::<gtk::Window>();
        let Ok(file) = file_dialog.open_future(parent_window.as_ref()).await else {
            return;
        };
        if let Some(path) = file.path() {
            self.choose_archive_file(path);
        }
    }

    async fn choose_folder_with_chooser(&self) {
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
        if let Some(path) = folder.path() {
            self.choose_folder(path);
        }
    }

    pub fn choose_archive_file(&self, archive: PathBuf) {
        let imp = self.imp();
        imp.archive_row.set_subtitle(
            &archive
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        imp.archive.replace(Some(archive));
        self.refresh_start_button();
    }

    pub fn choose_folder(&self, folder: PathBuf) {
        let imp = self.imp();
        imp.folder_row
            .set_subtitle(&host_path::shown_path(&folder).to_string_lossy());
        imp.folder.replace(Some(folder));
        self.refresh_start_button();
    }

    fn refresh_start_button(&self) {
        let imp = self.imp();
        imp.start_button
            .set_sensitive(imp.archive.borrow().is_some() && imp.folder.borrow().is_some());
    }

    async fn run_restore(&self) {
        let imp = self.imp();
        let (Some(archive), Some(folder)) =
            (imp.archive.borrow().clone(), imp.folder.borrow().clone())
        else {
            return;
        };
        self.show_running();
        let (sender, receiver) = async_channel::unbounded();
        let cancel_requested = Arc::clone(&imp.cancel_requested);
        let work = gio::spawn_blocking(move || {
            restore_backup(&archive, &folder, |progress| {
                let _ = sender.send_blocking(progress);
                if cancel_requested.load(Ordering::Relaxed) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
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
            Ok(Ok(Some(report))) => self.show_done(report),
            Ok(Ok(None)) => {
                self.force_close();
            }
            Ok(Err(error)) => self.show_failure(&error_messages::describe_restore(&error)),
            Err(_) => self.show_failure(&gettext("The restoration stopped unexpectedly.")),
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

    fn show_done(&self, report: RestoreReport) {
        let imp = self.imp();
        let restored = report.library;
        let mut description = gettext("“{name}” was created in the folder you chose.")
            .replace("{name}", &library_display_name(&restored));
        if report.missing > 0 {
            description.push('\n');
            description.push_str(&backup_progress::missing_text(report.missing));
        }
        imp.done_page
            .set_description(Some(&glib::markup_escape_text(&description)));
        imp.restored.replace(Some(restored));
        self.show_end(DONE_PAGE);
        imp.open_button.grab_focus();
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
