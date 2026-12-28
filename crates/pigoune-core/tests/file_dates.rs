use std::fs::{self, File};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use pigoune_core::{
    Asset, AssetCommand, AssetId, CURRENT_FORMAT_VERSION, DATABASE_FILE_NAME, ImportOutcome,
    Library, oldest_compatible_version, restore_backup,
};
use rusqlite::Connection;

const MODIFIED_SECONDS: u64 = 1_400_000_000;
const MODIFIED_MS: i64 = 1_400_000_000_000;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn dated_copy(workspace: &Path, name: &str, seconds: u64) -> PathBuf {
    let copy = workspace.join(name);
    fs::copy(fixture(name), &copy).expect("copied");
    let file = File::options().write(true).open(&copy).expect("file");
    file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .expect("date set");
    copy
}

fn import(library: &mut Library, path: &Path) -> AssetId {
    match library.import_file(path, None).expect("import succeeds") {
        ImportOutcome::Imported(id) => id,
        other => panic!("the file is new, got {other:?}"),
    }
}

fn asset(library: &Library, id: AssetId) -> Asset {
    library.asset(id).expect("lookup").expect("present")
}

#[test]
fn an_imported_asset_keeps_the_dates_of_its_original_file() {
    let workspace = tempfile::tempdir().expect("workspace");
    let mut library = Library::create(workspace.path(), "Essai").expect("library");
    let source = dated_copy(workspace.path(), "red-dot.png", MODIFIED_SECONDS);
    let id = import(&mut library, &source);
    let imported = asset(&library, id);
    assert_eq!(imported.file_modified_at_unix_ms, Some(MODIFIED_MS));
    if let Some(created) = imported.file_created_at_unix_ms {
        assert!(created > MODIFIED_MS, "the copy was created after 2014");
    }
    assert!(imported.added_at_unix_ms > MODIFIED_MS);
}

#[test]
fn the_dates_do_not_change_when_the_asset_is_renamed_trashed_or_restored() {
    let workspace = tempfile::tempdir().expect("workspace");
    let mut library = Library::create(workspace.path(), "Essai").expect("library");
    let source = dated_copy(workspace.path(), "red-dot.png", MODIFIED_SECONDS);
    let id = import(&mut library, &source);
    let before = asset(&library, id);
    library
        .apply_asset_command(&AssetCommand::Rename {
            asset: id,
            name: "Autre".to_owned(),
        })
        .expect("renamed");
    for trashed in [true, false] {
        library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed,
            })
            .expect("trashed");
    }
    let after = asset(&library, id);
    assert_eq!(
        after.file_created_at_unix_ms,
        before.file_created_at_unix_ms
    );
    assert_eq!(
        after.file_modified_at_unix_ms,
        before.file_modified_at_unix_ms
    );
}

#[test]
fn importing_the_same_content_again_keeps_the_first_dates() {
    let workspace = tempfile::tempdir().expect("workspace");
    let mut library = Library::create(workspace.path(), "Essai").expect("library");
    let first = dated_copy(workspace.path(), "red-dot.png", MODIFIED_SECONDS);
    let id = import(&mut library, &first);
    let other_folder = workspace.path().join("other");
    fs::create_dir(&other_folder).expect("folder");
    let second = dated_copy(&other_folder, "red-dot.png", MODIFIED_SECONDS + 86_400);
    let outcome = library.import_file(&second, None).expect("import");
    assert_eq!(outcome, ImportOutcome::AlreadyPresent(id));
    assert_eq!(
        asset(&library, id).file_modified_at_unix_ms,
        Some(MODIFIED_MS)
    );
}

#[test]
fn a_format_17_library_gains_empty_dates_and_keeps_everything_else() {
    let workspace = tempfile::tempdir().expect("workspace");
    let mut library = Library::create(workspace.path(), "Ancienne").expect("library");
    let source = dated_copy(workspace.path(), "red-dot.png", MODIFIED_SECONDS);
    let id = import(&mut library, &source);
    let name = asset(&library, id).display_name;
    let root = library.root().to_path_buf();
    drop(library);
    {
        let connection = Connection::open(root.join(DATABASE_FILE_NAME)).expect("database");
        connection
            .execute_batch(
                "ALTER TABLE assets DROP COLUMN file_created_at_unix_ms;
                 ALTER TABLE assets DROP COLUMN file_modified_at_unix_ms;",
            )
            .expect("dates forgotten");
        connection
            .pragma_update(None, "user_version", 17)
            .expect("version");
    }
    let mut library = Library::open(&root).expect("the old library opens");
    assert_eq!(
        library.format_version().expect("version"),
        CURRENT_FORMAT_VERSION
    );
    let migrated = asset(&library, id);
    assert_eq!(migrated.display_name, name);
    assert_eq!(migrated.file_created_at_unix_ms, None);
    assert_eq!(migrated.file_modified_at_unix_ms, None);
    let later = dated_copy(workspace.path(), "navy-tile.bmp", MODIFIED_SECONDS);
    let fresh = import(&mut library, &later);
    assert_eq!(
        asset(&library, fresh).file_modified_at_unix_ms,
        Some(MODIFIED_MS)
    );
}

#[test]
fn format_18_is_first_read_by_pigoune_4_0() {
    assert_eq!(CURRENT_FORMAT_VERSION, 18);
    assert_eq!(oldest_compatible_version(18), Some("4.0"));
    assert_eq!(oldest_compatible_version(17), Some("3.6"));
}

#[test]
fn a_backup_carries_the_dates_into_the_restored_library() {
    let workspace = tempfile::tempdir().expect("workspace");
    let mut library = Library::create(workspace.path(), "Essai").expect("library");
    let source = dated_copy(workspace.path(), "red-dot.png", MODIFIED_SECONDS);
    let id = import(&mut library, &source);
    let archive = workspace.path().join("saved.zip");
    library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, |_| ControlFlow::Continue(()))
        .expect("backup")
        .expect("not cancelled");
    let target = workspace.path().join("restored");
    fs::create_dir(&target).expect("folder");
    let restored = restore_backup(&archive, &target, |_| ControlFlow::Continue(()))
        .expect("restore")
        .expect("done")
        .library;
    drop(library);
    let reopened = Library::open(&restored).expect("opens");
    assert_eq!(
        asset(&reopened, id).file_modified_at_unix_ms,
        Some(MODIFIED_MS)
    );
}
