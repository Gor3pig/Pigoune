use std::fs::{self, File};
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pigoune_core::{
    AssetCommand, AssetId, AssetView, BackupError, BackupPhase, BackupProgress, ImportOutcome,
    Library, restore_backup,
};
use rusqlite::Connection;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn import(library: &mut Library, name: &str) -> AssetId {
    match library
        .import_file(&sample(name), None)
        .expect("import succeeds")
    {
        ImportOutcome::Imported(id) => id,
        other => panic!("the resource is new, got {other:?}"),
    }
}

fn keep_going(_: BackupProgress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

struct Setup {
    workspace: tempfile::TempDir,
    library: Library,
}

impl Setup {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library");
        Self { workspace, library }
    }

    fn archive_path(&self) -> PathBuf {
        self.workspace.path().join("Essai.zip")
    }

    fn back_up(&self, include_trash: bool, verify: bool) -> PathBuf {
        self.library
            .backup_plan(include_trash)
            .expect("plan")
            .run(&self.archive_path(), verify, keep_going)
            .expect("backup succeeds")
            .expect("not cancelled")
            .archive
    }

    fn restore_folder(&self) -> PathBuf {
        let folder = self.workspace.path().join("restored");
        fs::create_dir_all(&folder).expect("restore folder");
        folder
    }

    fn trash(&mut self, id: AssetId) {
        self.library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed: true,
            })
            .expect("trashed");
    }
}

fn restore(archive: &Path, folder: &Path) -> Library {
    let restored = restore_backup(archive, folder, keep_going)
        .expect("restore succeeds")
        .expect("not cancelled");
    Library::open(&restored.library).expect("the restored library opens")
}

fn names_of(library: &Library, view: AssetView) -> Vec<String> {
    let mut names: Vec<String> = library
        .visible_assets_in(view)
        .expect("assets")
        .into_iter()
        .map(|asset| asset.display_name)
        .collect();
    names.sort();
    names
}

fn entries_of(archive: &Path) -> Vec<String> {
    let mut reader = ZipArchive::new(File::open(archive).expect("archive")).expect("zip");
    (0..reader.len())
        .map(|index| {
            reader
                .by_index(index)
                .expect("entry")
                .name()
                .unwrap_or_default()
                .into_owned()
        })
        .collect()
}

fn leftovers(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .expect("folder")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn a_restored_backup_holds_the_same_assets_with_identical_files() {
    let mut setup = Setup::new();
    let green = import(&mut setup.library, "green-square.webp");
    import(&mut setup.library, "navy-tile.bmp");
    setup
        .library
        .apply_asset_command(&AssetCommand::SetFavorite {
            assets: vec![green],
            favorite: true,
        })
        .expect("favorite");
    let archive = setup.back_up(true, true);
    let restored = restore(&archive, &setup.restore_folder());
    assert_eq!(
        names_of(&restored, AssetView::All),
        names_of(&setup.library, AssetView::All)
    );
    assert_eq!(names_of(&restored, AssetView::Favorites).len(), 1);
    for asset in setup
        .library
        .visible_assets_in(AssetView::All)
        .expect("all")
    {
        let original = fs::read(setup.library.original_of(&asset).expect("file").path())
            .expect("original bytes");
        let copy_asset = restored.asset(asset.id).expect("asset").expect("present");
        let copy = fs::read(restored.original_of(&copy_asset).expect("file").path())
            .expect("restored bytes");
        assert_eq!(
            original, copy,
            "{} is byte for byte the same",
            asset.display_name
        );
    }
}

#[test]
fn the_archive_is_the_library_folder_in_a_plain_zip_without_the_cache() {
    let mut setup = Setup::new();
    let id = import(&mut setup.library, "green-square.webp");
    let archive = setup.back_up(true, false);
    let entries = entries_of(&archive);
    assert_eq!(entries[0], "Essai.pigoune/library.db");
    assert_eq!(entries.len(), 2);
    assert!(entries[1].starts_with("Essai.pigoune/files/"));
    assert!(entries[1].contains(&id.to_string()));
    assert!(entries.iter().all(|entry| !entry.contains("/cache/")));
}

#[test]
fn the_trash_goes_into_the_archive_only_when_asked() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let kept_out = import(&mut setup.library, "navy-tile.bmp");
    setup.trash(kept_out);
    let with = setup.back_up(true, true);
    let restored_with = restore(&with, &setup.restore_folder());
    assert_eq!(names_of(&restored_with, AssetView::Trash).len(), 1);
    assert_eq!(names_of(&restored_with, AssetView::All).len(), 1);
    let without = setup.back_up(false, true);
    assert!(
        entries_of(&without)
            .iter()
            .all(|entry| !entry.contains(&kept_out.to_string()))
    );
    let restored_without = restore(&without, &setup.restore_folder());
    assert!(names_of(&restored_without, AssetView::Trash).is_empty());
    assert_eq!(names_of(&restored_without, AssetView::All).len(), 1);
    assert!(restored_without.asset(kept_out).expect("lookup").is_none());
}

#[test]
fn a_backup_leaves_the_library_usable_and_its_folder_clean() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    setup.back_up(false, true);
    let cache = setup.library.root().join("cache");
    assert!(
        leftovers(&cache)
            .iter()
            .all(|name| !name.starts_with("backup-")),
        "the temporary snapshot is removed"
    );
    import(&mut setup.library, "navy-tile.bmp");
    assert_eq!(names_of(&setup.library, AssetView::All).len(), 2);
}

#[test]
fn restoring_twice_never_overwrites_an_existing_library() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let archive = setup.back_up(true, false);
    let folder = setup.restore_folder();
    let first = restore_backup(&archive, &folder, keep_going)
        .expect("first")
        .expect("done")
        .library;
    let second = restore_backup(&archive, &folder, keep_going)
        .expect("second")
        .expect("done")
        .library;
    assert_eq!(first.file_name().expect("name"), "Essai.pigoune");
    assert_eq!(second.file_name().expect("name"), "Essai (2).pigoune");
    assert!(Library::open(&first).is_ok());
    assert!(Library::open(&second).is_ok());
}

#[test]
fn an_empty_library_can_be_saved_and_restored() {
    let setup = Setup::new();
    let archive = setup.back_up(true, true);
    let restored = restore(&archive, &setup.restore_folder());
    assert!(names_of(&restored, AssetView::All).is_empty());
}

#[test]
fn a_missing_file_is_counted_and_does_not_stop_the_backup() {
    let mut setup = Setup::new();
    let lost = import(&mut setup.library, "green-square.webp");
    import(&mut setup.library, "navy-tile.bmp");
    let asset = setup.library.asset(lost).expect("lookup").expect("asset");
    fs::remove_file(setup.library.original_of(&asset).expect("file").path()).expect("removed");
    let report = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&setup.archive_path(), true, keep_going)
        .expect("backup")
        .expect("not cancelled");
    assert_eq!(report.unavailable, 1);
    assert_eq!(report.files, 2);
    assert!(report.verified);
}

#[test]
fn progress_grows_to_the_total_and_goes_through_writing_then_verifying() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    import(&mut setup.library, "navy-tile.bmp");
    let mut seen: Vec<BackupProgress> = Vec::new();
    setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&setup.archive_path(), true, |progress| {
            seen.push(progress);
            ControlFlow::Continue(())
        })
        .expect("backup")
        .expect("not cancelled");
    let phases: Vec<BackupPhase> = seen.iter().map(|progress| progress.phase).collect();
    let first_verifying = phases
        .iter()
        .position(|phase| *phase == BackupPhase::Verifying)
        .expect("verification reported");
    assert!(
        phases[..first_verifying]
            .iter()
            .all(|phase| *phase == BackupPhase::Writing)
    );
    for phase in [BackupPhase::Writing, BackupPhase::Verifying] {
        let steps: Vec<&BackupProgress> = seen
            .iter()
            .filter(|progress| progress.phase == phase)
            .collect();
        assert!(steps.windows(2).all(|pair| pair[0].done <= pair[1].done));
        let last = steps.last().expect("reported");
        assert_eq!(last.done, last.total);
        assert!(last.total > 0);
    }
}

#[test]
fn cancelling_a_backup_leaves_nothing_behind() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let outcome = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&setup.archive_path(), true, |_| ControlFlow::Break(()))
        .expect("no error");
    assert!(outcome.is_none());
    assert!(!setup.archive_path().exists());
    assert!(
        leftovers(setup.workspace.path())
            .iter()
            .all(|name| !name.ends_with(".partial"))
    );
}

#[test]
fn cancelling_a_restore_leaves_nothing_behind() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let archive = setup.back_up(true, false);
    let folder = setup.restore_folder();
    let outcome = restore_backup(&archive, &folder, |_| ControlFlow::Break(())).expect("no error");
    assert!(outcome.is_none());
    assert!(leftovers(&folder).is_empty());
}

#[test]
fn a_restored_file_the_drive_did_not_keep_is_never_announced_as_done() {
    let mut setup = Setup::new();
    import(&mut setup.library, "blue-photo.jpg");
    let archive = setup.back_up(true, false);
    let folder = setup.restore_folder();

    let outcome = restore_backup(&archive, &folder, |progress| {
        if progress.done == progress.total {
            let image = only_image_under(&folder).expect("the image is being written");
            File::options()
                .write(true)
                .open(image)
                .expect("opened")
                .set_len(0)
                .expect("cut");
        }
        ControlFlow::Continue(())
    });

    assert!(
        matches!(outcome, Err(BackupError::Library(_))),
        "{outcome:?}"
    );
    assert!(leftovers(&folder).is_empty());
}

fn only_image_under(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find_map(|path| {
            if path.is_dir() {
                only_image_under(&path)
            } else {
                path.extension()
                    .is_some_and(|extension| extension == "jpg")
                    .then_some(path)
            }
        })
}

#[test]
fn a_flipped_byte_in_a_stored_file_is_reported_and_no_library_is_left() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let archive = setup.back_up(true, false);
    let mut bytes = fs::read(&archive).expect("archive bytes");
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xFF;
    fs::write(&archive, bytes).expect("corrupted");
    let folder = setup.restore_folder();
    let error = restore_backup(&archive, &folder, keep_going).expect_err("damage is found");
    assert!(
        matches!(error, BackupError::Damaged(_) | BackupError::Library(_)),
        "got {error:?}"
    );
    assert!(leftovers(&folder).is_empty());
}

#[test]
fn a_damaged_name_in_the_table_of_the_archive_never_loses_an_image_in_silence() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png");
    import(&mut setup.library, "blue-photo.jpg");
    let archive = setup.back_up(true, false);
    let whole = fs::read(&archive).expect("archive bytes");
    let table = whole
        .windows(4)
        .position(|bytes| bytes == b"PK\x01\x02")
        .expect("the table of the archive");
    let names: Vec<usize> = (table..whole.len())
        .filter(|at| whole[*at..].starts_with(b"/files/"))
        .collect();
    assert_eq!(names.len(), 2);
    let folder = setup.restore_folder();

    for start in names {
        for at in (start + 1..start + 60).step_by(7) {
            let mut bytes = whole.clone();
            bytes[at] ^= 0x01;
            fs::write(&archive, bytes).expect("corrupted");
            let outcome = restore_backup(&archive, &folder, keep_going);
            assert!(outcome.is_err(), "byte {at}: got {outcome:?}");
        }
    }

    assert!(leftovers(&folder).is_empty());
}

#[test]
fn a_backup_made_without_a_missing_image_is_still_restored() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png");
    let missing = import(&mut setup.library, "blue-photo.jpg");
    let asset = setup.library.asset(missing).expect("read").expect("asset");
    fs::remove_file(setup.library.root().join(&asset.stored_path)).expect("removed");
    let archive = setup.back_up(true, false);
    let folder = setup.restore_folder();

    let restored = restore(&archive, &folder);

    assert_eq!(names_of(&restored, AssetView::All).len(), 2);
}

#[test]
fn a_restoration_counts_the_images_missing_from_the_backup() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png");
    let whole = setup.back_up(true, false);
    let missing = import(&mut setup.library, "blue-photo.jpg");
    let asset = setup.library.asset(missing).expect("read").expect("asset");
    fs::remove_file(setup.library.root().join(&asset.stored_path)).expect("removed");
    let partial = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(
            &setup.workspace.path().join("Partial.zip"),
            true,
            keep_going,
        )
        .expect("backup succeeds")
        .expect("not cancelled")
        .archive;
    let folder = setup.restore_folder();
    let missing_from = |archive: &Path| {
        restore_backup(archive, &folder, keep_going)
            .expect("restore succeeds")
            .expect("not cancelled")
            .missing
    };

    assert_eq!(missing_from(&whole), 0);
    assert_eq!(missing_from(&partial), 1);
}

#[test]
fn files_that_are_not_pigoune_backups_are_refused() {
    let setup = Setup::new();
    let folder = setup.restore_folder();
    let text = setup.workspace.path().join("notes.zip");
    fs::write(&text, "not an archive at all").expect("text file");
    for candidate in [text, sample("info-zip-archive.zip")] {
        let error = restore_backup(&candidate, &folder, keep_going).expect_err("refused");
        assert!(matches!(error, BackupError::NotABackup), "got {error:?}");
    }
    assert!(leftovers(&folder).is_empty());
}

fn forged_archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = ZipWriter::new(File::create(path).expect("archive"));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, content) in entries {
        writer.start_file(*name, options).expect("entry");
        writer.write_all(content).expect("content");
    }
    writer.finish().expect("finished");
}

#[test]
fn an_entry_that_climbs_out_of_the_library_folder_is_refused() {
    let setup = Setup::new();
    let archive = setup.workspace.path().join("evil.zip");
    forged_archive(
        &archive,
        &[
            ("Essai.pigoune/library.db", b"x"),
            ("Essai.pigoune/../../evil", b"x"),
        ],
    );
    let folder = setup.restore_folder();
    let error = restore_backup(&archive, &folder, keep_going).expect_err("refused");
    assert!(matches!(error, BackupError::NotABackup), "got {error:?}");
    assert!(!setup.workspace.path().join("evil").exists());
    assert!(leftovers(&folder).is_empty());
}

#[test]
fn a_backup_from_a_newer_format_is_refused_with_both_versions() {
    let setup = Setup::new();
    let database = setup.workspace.path().join("future.db");
    {
        let connection = Connection::open(&database).expect("database");
        connection
            .pragma_update(None, "application_id", 0x5049_4755_i32)
            .expect("application id");
        connection
            .pragma_update(
                None,
                "user_version",
                pigoune_core::CURRENT_FORMAT_VERSION + 1,
            )
            .expect("version");
        connection
            .execute_batch("CREATE TABLE t (a)")
            .expect("table");
    }
    let mut content = Vec::new();
    File::open(&database)
        .expect("database")
        .read_to_end(&mut content)
        .expect("bytes");
    let archive = setup.workspace.path().join("future.zip");
    forged_archive(&archive, &[("Essai.pigoune/library.db", &content)]);
    let folder = setup.restore_folder();
    let error = restore_backup(&archive, &folder, keep_going).expect_err("refused");
    match error {
        BackupError::NewerFormat { found, supported } => {
            assert_eq!(found, pigoune_core::CURRENT_FORMAT_VERSION + 1);
            assert_eq!(supported, pigoune_core::CURRENT_FORMAT_VERSION);
        }
        other => panic!("expected a newer format, got {other:?}"),
    }
    assert!(leftovers(&folder).is_empty());
}

#[test]
fn a_backup_name_is_never_taken_twice() {
    let folder = tempfile::tempdir().expect("folder");
    let first = pigoune_core::free_backup_path(folder.path(), "Essai 2026-12-20");
    assert_eq!(first.file_name().expect("name"), "Essai 2026-12-20.zip");
    fs::write(&first, "x").expect("taken");
    let second = pigoune_core::free_backup_path(folder.path(), "Essai 2026-12-20");
    assert_eq!(
        second.file_name().expect("name"),
        "Essai 2026-12-20 (2).zip"
    );
    fs::write(&second, "x").expect("taken");
    let third = pigoune_core::free_backup_path(folder.path(), "Essai 2026-12-20");
    assert_eq!(third.file_name().expect("name"), "Essai 2026-12-20 (3).zip");
}

#[cfg(unix)]
#[test]
fn an_asset_folder_that_is_a_link_to_elsewhere_is_not_followed() {
    let mut setup = Setup::new();
    let id = import(&mut setup.library, "green-square.webp");
    let asset = setup.library.asset(id).expect("lookup").expect("asset");
    let folder = setup
        .library
        .original_of(&asset)
        .expect("file")
        .path()
        .parent()
        .expect("asset folder")
        .to_path_buf();
    let elsewhere = setup.workspace.path().join("elsewhere");
    fs::create_dir(&elsewhere).expect("outside folder");
    fs::write(elsewhere.join("secret.txt"), b"private").expect("outside file");
    fs::remove_dir_all(&folder).expect("folder removed");
    std::os::unix::fs::symlink(&elsewhere, &folder).expect("link");
    let report = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&setup.archive_path(), true, keep_going)
        .expect("backup")
        .expect("not cancelled");
    assert_eq!(report.files, 1);
    assert_eq!(report.unavailable, 1);
    let names = entries_of(&setup.archive_path());
    assert!(names.iter().all(|name| !name.contains("secret")));
}

#[test]
fn a_file_that_appears_during_a_backup_is_never_replaced() {
    let mut setup = Setup::new();
    import(&mut setup.library, "navy-tile.bmp");
    let wanted = setup.archive_path();
    let report = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&wanted, true, |_| {
            fs::write(&wanted, "another backup").expect("file");
            ControlFlow::Continue(())
        })
        .expect("backup")
        .expect("not cancelled");
    assert_eq!(fs::read(&wanted).expect("file"), b"another backup");
    assert_eq!(report.archive, setup.workspace.path().join("Essai (2).zip"));
    assert!(!entries_of(&report.archive).is_empty());
    assert!(
        leftovers(setup.workspace.path())
            .iter()
            .all(|name| !name.ends_with(".partial"))
    );
}

#[test]
fn a_very_long_archive_name_can_still_be_written() {
    let mut setup = Setup::new();
    import(&mut setup.library, "navy-tile.bmp");
    let archive = setup
        .workspace
        .path()
        .join(format!("{}.zip", "n".repeat(240)));
    setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, keep_going)
        .expect("a long name does not break the temporary file")
        .expect("not cancelled");
    assert!(archive.is_file());
    assert!(
        leftovers(setup.workspace.path())
            .iter()
            .all(|name| !name.ends_with(".partial"))
    );
}

#[test]
fn the_working_copy_of_an_interrupted_backup_is_removed_at_the_next_opening() {
    let setup = Setup::new();
    let root = setup.library.root().to_path_buf();
    let Setup { workspace, library } = setup;
    let plan = library.backup_plan(true).expect("plan");
    std::mem::forget(plan);
    let copies = || {
        fs::read_dir(root.join("cache"))
            .expect("cache is read")
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("backup-"))
            .count()
    };
    fs::write(root.join("cache/backup-notes.db"), b"mine").expect("written");
    assert_eq!(copies(), 2);
    drop(library);

    let _library = Library::open(&root).expect("the library opens");

    assert_eq!(copies(), 1, "only the working copy is removed");
    drop(workspace);
}

#[test]
fn a_backup_goes_on_when_its_library_is_opened_again() {
    let mut setup = Setup::new();
    import(&mut setup.library, "green-square.webp");
    let root = setup.library.root().to_path_buf();
    let archive = setup.archive_path();
    let plan = setup.library.backup_plan(true).expect("plan");
    let mut library = Some(setup.library);

    let report = plan
        .run(&archive, true, |_| {
            drop(library.take());
            library = Some(Library::open(&root).expect("opened again"));
            ControlFlow::Continue(())
        })
        .expect("backup succeeds")
        .expect("not cancelled");
    drop(plan);

    let folder = setup.workspace.path().join("restored");
    fs::create_dir(&folder).expect("restore folder");
    let restored = restore(&report.archive, &folder);
    assert_eq!(names_of(&restored, AssetView::All), ["green-square"]);
    assert!(
        leftovers(&root.join("cache"))
            .iter()
            .all(|name| !name.starts_with("backup-"))
    );
}

#[test]
fn names_that_look_like_windows_paths_survive_a_backup() {
    let workspace = tempfile::tempdir().expect("temporary directory");
    let mut library = Library::create(workspace.path(), "R\\D").expect("library");
    let names = [
        "A: cover.png",
        "C:\\Users\\logo.jpg",
        "folder\\photo.webp",
        "ending\\",
    ];
    let fixtures = [
        "red-dot.png",
        "blue-photo.jpg",
        "green-square.webp",
        "navy-tile.bmp",
    ];
    for (name, fixture) in names.iter().zip(fixtures) {
        let source = workspace.path().join(name);
        fs::copy(sample(fixture), &source).expect("copied");
        library.import_file(&source, None).expect("imported");
    }
    let archive = workspace.path().join("names.zip");
    library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, keep_going)
        .expect("backup succeeds")
        .expect("not cancelled");
    let folder = workspace.path().join("restored");
    fs::create_dir_all(&folder).expect("restore folder");

    let restored = restore(&archive, &folder);

    let report = restored
        .health_plan()
        .expect("plan")
        .run(|_| ControlFlow::Continue(()))
        .expect("not cancelled");
    assert_eq!((report.checked, report.problems()), (names.len(), 0));
}

#[test]
fn a_backup_without_its_database_is_never_announced_as_done() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png");
    let plan = setup.library.backup_plan(true).expect("plan");
    let cache = setup.library.root().join("cache");
    let working_copy = fs::read_dir(&cache)
        .expect("cache")
        .map(|entry| entry.expect("entry").path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("backup-"))
        })
        .expect("working copy");
    fs::set_permissions(&working_copy, fs::Permissions::from_mode(0o000)).expect("locked");

    let outcome = plan.run(&setup.archive_path(), false, keep_going);

    assert!(outcome.is_err(), "got {outcome:?}");
    assert!(!setup.archive_path().exists());
}

#[test]
fn a_file_that_stops_answering_is_counted_and_does_not_stop_the_backup() {
    let mut setup = Setup::new();
    let failing = import(&mut setup.library, "red-dot.png");
    import(&mut setup.library, "blue-photo.jpg");
    let asset = setup.library.asset(failing).expect("read").expect("asset");
    let stored = setup.library.root().join(&asset.stored_path);
    let mut replaced = false;

    let report = setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&setup.archive_path(), true, |_| {
            if !replaced {
                fs::remove_file(&stored).expect("removed");
                fs::create_dir(&stored).expect("a folder fails to be read");
                replaced = true;
            }
            ControlFlow::Continue(())
        })
        .expect("backup succeeds")
        .expect("not cancelled");

    assert_eq!((report.files, report.unavailable), (2, 1));
    let restored = restore(&setup.archive_path(), &setup.restore_folder());
    assert_eq!(names_of(&restored, AssetView::All).len(), 2);
}

fn repacked(archive: &Path, folder: &Path, rename: impl Fn(&str) -> String) -> PathBuf {
    let target = folder.join("repacked.zip");
    let mut reader = ZipArchive::new(File::open(archive).expect("opened")).expect("read");
    let mut writer = ZipWriter::new(File::create(&target).expect("created"));
    for index in 0..reader.len() {
        let mut entry = reader.by_index(index).expect("entry");
        let name = rename(&entry.name().expect("a name"));
        let mut content = Vec::new();
        entry.read_to_end(&mut content).expect("content");
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("started");
        writer.write_all(&content).expect("written");
    }
    writer.finish().expect("finished");
    target
}

#[test]
fn a_backup_extracted_and_packed_again_by_another_tool_is_restored() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png");
    let archive = setup.archive_path();
    setup
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, keep_going)
        .expect("backup succeeds")
        .expect("not cancelled");
    let workspace = tempfile::tempdir().expect("temporary directory");
    let with_dots = |name: &str| format!("./{name}");
    let with_backslashes = |name: &str| name.replace('/', "\\");
    let ways: [&dyn Fn(&str) -> String; 2] = [&with_dots, &with_backslashes];

    for way in ways {
        let again = repacked(&archive, workspace.path(), way);
        let restored = restore(&again, workspace.path());
        let report = restored
            .health_plan()
            .expect("plan")
            .run(|_| ControlFlow::Continue(()))
            .expect("not cancelled");
        assert_eq!((report.checked, report.problems()), (1, 0));
    }
}

#[test]
fn a_verified_backup_of_any_library_that_opens_can_be_restored() {
    let workspace = tempfile::tempdir().expect("temporary directory");
    for name in [".Images.pigoune", &format!("{}.pigoune", "a".repeat(230))] {
        let created = Library::create(workspace.path(), "Essai").expect("library");
        let root = created.root().to_path_buf();
        drop(created);
        let renamed = workspace.path().join(name);
        fs::rename(&root, &renamed).expect("renamed");
        let mut library = Library::open(&renamed).expect("the library opens");
        import(&mut library, "red-dot.png");
        let archive = workspace.path().join("any.zip");
        library
            .backup_plan(true)
            .expect("plan")
            .run(&archive, true, keep_going)
            .expect("backup succeeds")
            .expect("not cancelled");
        let folder = workspace.path().join("restored");
        fs::create_dir_all(&folder).expect("restore folder");

        let restored = restore(&archive, &folder);

        assert_eq!(names_of(&restored, AssetView::All).len(), 1);
        fs::remove_file(&archive).expect("removed");
    }
}
