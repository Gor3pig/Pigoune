use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::ObjectSubclassIsExt;
use pigoune_core::{AssetCommand, ImportOutcome, Library, LibraryError};

use crate::asset_grid::view_tests::settle;
use crate::backup_dialog::PigouneBackupDialog;

struct Folder(PathBuf);

impl Folder {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "pigoune-backup-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        std::fs::create_dir_all(&path).expect("temporary folder is created");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../pigoune-core/tests/fixtures")
        .join(name)
}

fn text(value: Option<gtk::glib::GString>) -> String {
    value.map(|text| text.to_string()).unwrap_or_default()
}

fn wait_until(condition: impl Fn() -> bool) {
    for _ in 0..200 {
        if condition() {
            return;
        }
        settle(50);
    }
}

fn library_in(folder: &Folder, files: &[&str]) -> Rc<RefCell<Library>> {
    let mut library = Library::create(&folder.0, "Essai").expect("library");
    for file in files {
        let ImportOutcome::Imported(_) = library
            .import_file(&fixture(file), None)
            .expect("import succeeds")
        else {
            panic!("the file is new");
        };
    }
    Rc::new(RefCell::new(library))
}

fn open(library: &Rc<RefCell<Library>>, trashed: usize) -> (gtk::Window, PigouneBackupDialog) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(800, 700);
    window.present();
    let shared = Rc::clone(library);
    let dialog = PigouneBackupDialog::new("Essai", trashed, move |include_trash| {
        shared.borrow().backup_plan(include_trash)
    });
    dialog.present(Some(&window));
    settle(300);
    (window, dialog)
}

fn page_of(dialog: &PigouneBackupDialog) -> String {
    dialog
        .imp()
        .pages
        .visible_child_name()
        .map(|name| name.to_string())
        .unwrap_or_default()
}

fn archives_in(folder: &Folder) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(&folder.0)
        .expect("folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
        .collect();
    found.sort();
    found
}

pub fn the_button_waits_for_a_folder_and_the_trash_switch_follows_the_trash() {
    let folder = Folder::new("backup-setup");
    let library = library_in(&folder, &["red-dot.png"]);
    let (window, dialog) = open(&library, 0);
    let imp = dialog.imp();
    assert_eq!(page_of(&dialog), "setup");
    assert!(!imp.start_button.is_sensitive());
    assert!(!imp.trash_row.is_sensitive());
    assert_eq!(text(imp.trash_row.subtitle()), "The trash is empty");
    assert!(imp.verify_row.is_active());
    let target = Folder::new("backup-target");
    dialog.choose_folder(target.0.clone());
    assert!(imp.start_button.is_sensitive());
    assert!(
        std::path::Path::new(&text(imp.file_row.subtitle()))
            .extension()
            .is_some_and(|extension| extension == "zip")
    );
    assert!(text(imp.file_row.subtitle()).starts_with("Essai "));
    dialog.close();
    window.close();

    let (window, dialog) = open(&library, 3);
    assert!(dialog.imp().trash_row.is_sensitive());
    assert_eq!(
        text(dialog.imp().trash_row.subtitle()),
        "Also saves the 3 assets in the trash"
    );
    assert!(!dialog.imp().trash_row.is_active());
    dialog.close();
    window.close();
}

pub fn a_backup_writes_a_verified_archive_and_says_so() {
    let folder = Folder::new("backup-run");
    let library = library_in(&folder, &["red-dot.png", "navy-tile.bmp"]);
    let target = Folder::new("backup-run-target");
    let (window, dialog) = open(&library, 0);
    dialog.choose_folder(target.0.clone());
    dialog.imp().start_button.emit_clicked();
    wait_until(|| page_of(&dialog) != "setup" && page_of(&dialog) != "progress");
    assert_eq!(page_of(&dialog), "done");
    let archives = archives_in(&target);
    assert_eq!(archives.len(), 1);
    let description = dialog
        .imp()
        .done_page
        .description()
        .map(|text| text.to_string())
        .unwrap_or_default();
    assert!(description.contains("3 files"), "{description}");
    assert!(description.contains("The archive was verified."));
    assert!(
        description.contains(
            &archives[0]
                .file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned()
        )
    );
    assert_eq!(
        dialog.imp().cancel_button.label().as_deref(),
        Some("_Close")
    );
    assert!(!dialog.imp().start_button.is_visible());
    let stray: Vec<_> = std::fs::read_dir(&target.0)
        .expect("folder")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".partial"))
        .collect();
    assert!(stray.is_empty());
    dialog.close();
    window.close();
}

pub fn the_trash_is_saved_only_when_the_switch_is_on() {
    let folder = Folder::new("backup-trash");
    let library = library_in(&folder, &["red-dot.png", "navy-tile.bmp"]);
    let trashed = library
        .borrow()
        .visible_assets_in(pigoune_core::AssetView::All)
        .expect("assets")
        .first()
        .map(|asset| asset.id)
        .expect("an asset");
    library
        .borrow_mut()
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![trashed],
            trashed: true,
        })
        .expect("trashed");
    let mut sizes = Vec::new();
    for with_trash in [false, true] {
        let target = Folder::new("backup-trash-target");
        let (window, dialog) = open(&library, 1);
        dialog.choose_folder(target.0.clone());
        dialog.imp().trash_row.set_active(with_trash);
        dialog.imp().start_button.emit_clicked();
        wait_until(|| page_of(&dialog) == "done");
        let description = dialog
            .imp()
            .done_page
            .description()
            .map(|text| text.to_string())
            .unwrap_or_default();
        sizes.push(description.contains("3 files"));
        dialog.close();
        window.close();
    }
    assert_eq!(sizes, vec![false, true]);
}

pub fn a_failing_plan_shows_the_reason_and_leaves_nothing_behind() {
    let folder = Folder::new("backup-fail");
    let target = Folder::new("backup-fail-target");
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.present();
    let dialog = PigouneBackupDialog::new("Essai", 0, |_| Err(LibraryError::StorageFull));
    dialog.present(Some(&window));
    settle(300);
    dialog.choose_folder(target.0.clone());
    dialog.imp().start_button.emit_clicked();
    wait_until(|| page_of(&dialog) == "failed");
    assert_eq!(page_of(&dialog), "failed");
    let message = dialog
        .imp()
        .failed_page
        .description()
        .map(|text| text.to_string())
        .unwrap_or_default();
    assert!(message.contains("not enough free space"), "{message}");
    assert!(archives_in(&target).is_empty());
    drop(folder);
    dialog.close();
    window.close();
}

pub fn cancelling_before_the_start_closes_the_window_without_writing() {
    let folder = Folder::new("backup-cancel");
    let library = library_in(&folder, &["red-dot.png"]);
    let target = Folder::new("backup-cancel-target");
    let (window, dialog) = open(&library, 0);
    dialog.choose_folder(target.0.clone());
    dialog.imp().cancel_button.emit_clicked();
    settle(300);
    assert!(archives_in(&target).is_empty());
    assert!(dialog.parent().is_none());
    window.close();
}

pub fn a_backup_cancelled_while_running_closes_the_window_and_leaves_nothing() {
    let folder = Folder::new("backup-stop");
    let library = library_in(&folder, &["red-dot.png", "navy-tile.bmp"]);
    let target = Folder::new("backup-stop-target");
    let (window, dialog) = open(&library, 0);
    dialog.choose_folder(target.0.clone());
    dialog
        .imp()
        .cancel_requested
        .store(true, std::sync::atomic::Ordering::Relaxed);
    dialog.imp().start_button.emit_clicked();
    wait_until(|| dialog.parent().is_none());
    assert!(dialog.parent().is_none(), "the window closed itself");
    assert!(
        std::fs::read_dir(&target.0)
            .expect("folder")
            .find_map(Result::ok)
            .is_none(),
        "neither an archive nor a partial file is left"
    );
    window.close();
}

fn archive_of(library: &Rc<RefCell<Library>>, folder: &Folder) -> PathBuf {
    let archive = folder.0.join("saved.zip");
    library
        .borrow()
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, |_| std::ops::ControlFlow::Continue(()))
        .expect("backup succeeds")
        .expect("not cancelled");
    archive
}

fn open_restore(
    opened: &Rc<RefCell<Vec<PathBuf>>>,
) -> (gtk::Window, crate::restore_dialog::PigouneRestoreDialog) {
    let _ = adw::init();
    let _ = gtk::gio::resources_register_include!("pigoune.gresource");
    let window = gtk::Window::new();
    window.set_default_size(800, 700);
    window.present();
    let sink = Rc::clone(opened);
    let dialog = crate::restore_dialog::PigouneRestoreDialog::new(move |path| {
        sink.borrow_mut().push(path.to_path_buf());
    });
    dialog.present(Some(&window));
    settle(300);
    (window, dialog)
}

fn restore_page(dialog: &crate::restore_dialog::PigouneRestoreDialog) -> String {
    dialog
        .imp()
        .pages
        .visible_child_name()
        .map(|name| name.to_string())
        .unwrap_or_default()
}

pub fn the_restore_button_needs_both_a_backup_and_a_folder() {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_restore(&opened);
    let imp = dialog.imp();
    assert!(!imp.start_button.is_sensitive());
    dialog.choose_archive_file(PathBuf::from("/tmp/anything.zip"));
    assert!(!imp.start_button.is_sensitive());
    assert_eq!(
        text(imp.archive_row.subtitle()),
        "anything.zip",
        "only the file name is shown"
    );
    let target = Folder::new("restore-needs");
    dialog.choose_folder(target.0.clone());
    assert!(imp.start_button.is_sensitive());
    dialog.close();
    window.close();
}

pub fn a_restored_backup_becomes_a_new_library_that_the_button_opens() {
    let folder = Folder::new("restore-run");
    let library = library_in(&folder, &["red-dot.png", "navy-tile.bmp"]);
    let archive = archive_of(&library, &folder);
    let target = Folder::new("restore-run-target");
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_restore(&opened);
    dialog.choose_archive_file(archive);
    dialog.choose_folder(target.0.clone());
    dialog.imp().start_button.emit_clicked();
    wait_until(|| restore_page(&dialog) == "done");
    assert_eq!(restore_page(&dialog), "done");
    let restored = target.0.join("Essai.pigoune");
    assert!(restored.is_dir());
    let description = text(dialog.imp().done_page.description());
    assert!(description.contains("“Essai”"), "{description}");
    assert!(!description.contains("readable file"), "{description}");
    assert!(!description.contains(&target.0.to_string_lossy().into_owned()));
    assert!(opened.borrow().is_empty(), "nothing opens by itself");
    drop(library);
    dialog.imp().open_button.emit_clicked();
    settle(300);
    assert_eq!(*opened.borrow(), vec![restored.clone()]);
    assert!(dialog.parent().is_none(), "the window closes");
    let reopened = Library::open(&restored).expect("the restored library opens");
    assert_eq!(
        reopened
            .visible_assets_in(pigoune_core::AssetView::All)
            .expect("assets")
            .len(),
        2
    );
    window.close();
}

pub fn a_restoration_tells_how_many_images_the_backup_lacks() {
    let folder = Folder::new("restore-lacking");
    let library = library_in(&folder, &["red-dot.png", "navy-tile.bmp"]);
    let lost = {
        let library = library.borrow();
        let asset = library.visible_assets().expect("assets")[0].clone();
        library.root().join(asset.stored_path)
    };
    std::fs::remove_file(lost).expect("removed");
    let archive = archive_of(&library, &folder);
    let target = Folder::new("restore-lacking-target");
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_restore(&opened);
    dialog.choose_archive_file(archive);
    dialog.choose_folder(target.0.clone());

    dialog.imp().start_button.emit_clicked();
    wait_until(|| restore_page(&dialog) == "done");

    let description = text(dialog.imp().done_page.description());
    assert!(
        description.contains("1 asset has no readable file"),
        "{description}"
    );
    dialog.close();
    window.close();
}

pub fn a_file_that_is_not_a_backup_is_refused_and_creates_nothing() {
    let folder = Folder::new("restore-bad");
    let bad = folder.0.join("notes.zip");
    std::fs::write(&bad, "not an archive").expect("file");
    let target = Folder::new("restore-bad-target");
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_restore(&opened);
    dialog.choose_archive_file(bad);
    dialog.choose_folder(target.0.clone());
    dialog.imp().start_button.emit_clicked();
    wait_until(|| restore_page(&dialog) == "failed");
    assert_eq!(restore_page(&dialog), "failed");
    assert!(
        text(dialog.imp().failed_page.description()).contains("not a Pigoune backup"),
        "{}",
        text(dialog.imp().failed_page.description())
    );
    assert!(
        std::fs::read_dir(&target.0)
            .expect("folder")
            .find_map(Result::ok)
            .is_none()
    );
    assert!(opened.borrow().is_empty());
    dialog.close();
    window.close();
}

pub fn a_restoration_cancelled_while_running_closes_the_window_and_leaves_nothing() {
    let folder = Folder::new("restore-stop");
    let library = library_in(&folder, &["red-dot.png"]);
    let archive = archive_of(&library, &folder);
    let target = Folder::new("restore-stop-target");
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (window, dialog) = open_restore(&opened);
    dialog.choose_archive_file(archive);
    dialog.choose_folder(target.0.clone());
    dialog
        .imp()
        .cancel_requested
        .store(true, std::sync::atomic::Ordering::Relaxed);
    dialog.imp().start_button.emit_clicked();
    wait_until(|| dialog.parent().is_none());
    assert!(dialog.parent().is_none());
    assert!(
        std::fs::read_dir(&target.0)
            .expect("folder")
            .find_map(Result::ok)
            .is_none()
    );
    window.close();
}

pub fn the_window_stays_narrow_whatever_the_length_of_the_folder_path() {
    let folder = Folder::new("backup-narrow");
    let library = library_in(&folder, &["red-dot.png"]);
    let (window, dialog) = open(&library, 0);
    let long = std::path::PathBuf::from(format!("/tmp/{}", "a-very-long-folder-name/".repeat(8)));
    dialog.choose_folder(long);
    settle(300);
    let width = dialog.imp().pages.width();
    assert!(width > 0 && width <= 470, "the pages are {width} px wide");
    dialog.close();
    window.close();
}
