use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use pigoune_core::{
    CollectionId, DATABASE_FILE_NAME, FILES_DIR_NAME, ImportControl, ImportEnding, ImportError,
    ImportProgress, ImportSummary, LARGE_FILE_BYTES, Library, LibraryError,
};
use rusqlite::Connection;
use tempfile::TempDir;

const COLLECTION_PATHS: &str = "WITH RECURSIVE paths(id, path) AS (
        SELECT id, name FROM collections WHERE parent_id IS NULL
        UNION ALL
        SELECT child.id, parent.path || '/' || child.name
        FROM collections child JOIN paths parent ON child.parent_id = parent.id
    )";

struct Fixture {
    _workspace: TempDir,
    library: Library,
    sources: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library is created");
        let sources = workspace.path().join("sources");
        fs::create_dir(&sources).expect("sources folder created");
        Self {
            _workspace: workspace,
            library,
            sources,
        }
    }

    fn write(&self, relative_path: &str, content: &[u8]) -> PathBuf {
        let path = self.sources.join(relative_path);
        fs::create_dir_all(path.parent().expect("has a parent")).expect("folders created");
        fs::write(&path, content).expect("file written");
        path
    }

    fn sample(&self, relative_path: &str, fixture_name: &str) -> PathBuf {
        self.write(relative_path, &fixture_bytes(fixture_name))
    }

    fn folder(&self, relative_path: &str) -> PathBuf {
        let path = self.sources.join(relative_path);
        fs::create_dir_all(&path).expect("folder created");
        path
    }

    fn import(&mut self, paths: &[PathBuf], target: Option<CollectionId>) -> ImportSummary {
        self.library
            .import_paths(paths, target, |_| true, |_| ImportControl::Continue)
            .expect("import runs")
    }

    fn collection_paths(&self) -> Vec<String> {
        self.strings(&format!(
            "{COLLECTION_PATHS} SELECT path FROM paths ORDER BY path"
        ))
    }

    fn placements(&self) -> Vec<String> {
        self.strings(&format!(
            "{COLLECTION_PATHS}
             SELECT coalesce(paths.path || '/', '') || assets.original_file_name
             FROM assets
             LEFT JOIN asset_collections ON asset_collections.asset_id = assets.id
             LEFT JOIN paths ON paths.id = asset_collections.collection_id
             ORDER BY 1"
        ))
    }

    fn strings(&self, query: &str) -> Vec<String> {
        let connection =
            Connection::open(self.library.root().join(DATABASE_FILE_NAME)).expect("database opens");
        let mut statement = connection.prepare(query).expect("query prepares");
        statement
            .query_map([], |row| row.get(0))
            .expect("query runs")
            .collect::<Result<_, _>>()
            .expect("rows read")
    }
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    fs::read(path).expect("fixture exists")
}

fn assert_completed(summary: &ImportSummary) {
    assert!(
        matches!(summary.ending, ImportEnding::Completed),
        "{summary:?}"
    );
}

#[test]
fn a_folder_tree_becomes_nested_collections() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/github.svg", "dark-circle.svg");
    fixture.sample("Marques/Tech/red.png", "red-dot.png");
    fixture.sample("Marques/Tech/Anciens/spinner.gif", "spinner.gif");
    fixture.write("Marques/Docs/notes.txt", b"not an image");
    fixture.folder("Marques/Vide");

    let summary = fixture.import(&[fixture.sources.join("Marques")], None);

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 3);
    assert_eq!(summary.unsupported, 1);
    assert_eq!(
        summary.unsupported_named,
        [fixture.sources.join("Marques/Docs/notes.txt")]
    );
    assert!(summary.unreadable.is_empty());
    assert_eq!(
        fixture.collection_paths(),
        ["Marques", "Marques/Tech", "Marques/Tech/Anciens"]
    );
    assert_eq!(
        fixture.placements(),
        [
            "Marques/Tech/Anciens/spinner.gif",
            "Marques/Tech/red.png",
            "Marques/github.svg"
        ]
    );
}

#[test]
fn a_folder_imported_into_a_collection_goes_inside_it() {
    let mut fixture = Fixture::new();
    let clients = fixture
        .library
        .create_collection("Clients", None)
        .expect("collection is created");
    fixture.sample("Marques/red.png", "red-dot.png");

    let summary = fixture.import(&[fixture.sources.join("Marques")], Some(clients));

    assert_completed(&summary);
    assert_eq!(fixture.collection_paths(), ["Clients", "Clients/Marques"]);
    assert_eq!(fixture.placements(), ["Clients/Marques/red.png"]);
}

#[test]
fn reimporting_a_folder_reuses_its_collections() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/Tech/red.png", "red-dot.png");
    let folder = fixture.sources.join("Marques");
    fixture.import(std::slice::from_ref(&folder), None);
    fixture.sample("Marques/Tech/spinner.gif", "spinner.gif");

    let summary = fixture.import(&[folder], None);

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 1);
    assert_eq!(summary.already_present, 1);
    assert_eq!(summary.already_known.len(), 1);
    assert_eq!(fixture.collection_paths(), ["Marques", "Marques/Tech"]);
    assert_eq!(
        fixture.placements(),
        ["Marques/Tech/red.png", "Marques/Tech/spinner.gif"]
    );
}

#[test]
fn an_existing_collection_is_reused_whatever_the_letter_case() {
    let mut fixture = Fixture::new();
    fixture
        .library
        .create_collection("MARQUES", None)
        .expect("collection is created");
    fixture.sample("marques/red.png", "red-dot.png");

    fixture.import(&[fixture.sources.join("marques")], None);

    assert_eq!(fixture.collection_paths(), ["MARQUES"]);
    assert_eq!(fixture.placements(), ["MARQUES/red.png"]);
}

#[test]
fn a_duplicate_found_in_a_folder_is_added_to_its_collection() {
    let mut fixture = Fixture::new();
    let loose = fixture.sample("loose.png", "red-dot.png");
    fixture.import(&[loose], None);
    fixture.sample("Marques/red.png", "red-dot.png");

    let summary = fixture.import(&[fixture.sources.join("Marques")], None);

    assert_eq!(summary.added_to_collection, 1);
    assert!(summary.imported.is_empty());
    assert_eq!(fixture.placements(), ["Marques/loose.png"]);
}

#[test]
fn hidden_entries_are_skipped_without_being_counted() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/red.png", "red-dot.png");
    fixture.sample("Marques/.thumbnail.png", "still.gif");
    fixture.sample("Marques/.git/logo.svg", "dark-circle.svg");

    let summary = fixture.import(&[fixture.sources.join("Marques")], None);

    assert_eq!(summary.imported.len(), 1);
    assert_eq!(summary.unsupported, 0);
    assert_eq!(summary.ignored_links, 0);
    assert_eq!(fixture.collection_paths(), ["Marques"]);
    assert_eq!(fixture.placements(), ["Marques/red.png"]);
}

#[test]
fn symbolic_links_inside_a_folder_are_not_followed() {
    let mut fixture = Fixture::new();
    let outside_file = fixture.sample("Ailleurs/logo.svg", "dark-circle.svg");
    let outside_folder = fixture.folder("Ailleurs");
    fixture.sample("Marques/red.png", "red-dot.png");
    symlink(&outside_file, fixture.sources.join("Marques/link.svg")).expect("file link");
    symlink(&outside_folder, fixture.sources.join("Marques/Lien")).expect("folder link");
    symlink(
        fixture.sources.join("Marques"),
        fixture.sources.join("Marques/Boucle"),
    )
    .expect("loop link");

    let summary = fixture.import(&[fixture.sources.join("Marques")], None);

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 1);
    assert_eq!(summary.ignored_links, 3);
    assert_eq!(fixture.placements(), ["Marques/red.png"]);
}

#[test]
fn unreadable_files_are_listed_and_the_rest_is_imported() {
    let mut fixture = Fixture::new();
    let truncated = fixture.write("Marques/truncated.png", &fixture_bytes("red-dot.png")[..8]);
    fixture.sample("Marques/spinner.gif", "spinner.gif");
    let missing = fixture.sources.join("missing");

    let summary = fixture.import(&[fixture.sources.join("Marques"), missing.clone()], None);

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 1);
    let mut unreadable = summary.unreadable.clone();
    unreadable.sort();
    let mut expected = vec![truncated, missing];
    expected.sort();
    assert_eq!(unreadable, expected);
}

#[test]
fn only_a_hundred_files_in_other_formats_are_named() {
    let mut fixture = Fixture::new();
    for number in 0..120 {
        fixture.write(&format!("Films/{number:03}.mp4"), b"a film");
    }

    let summary = fixture.import(&[fixture.sources.join("Films")], None);

    assert_eq!(summary.unsupported, 120);
    assert_eq!(summary.unsupported_named.len(), 100);
    assert!(summary.unsupported_named[0].ends_with("000.mp4"));
}

#[test]
fn a_folder_without_any_image_creates_no_collection() {
    let mut fixture = Fixture::new();
    fixture.write("Documents/notes.txt", b"text");
    fixture.write("Documents/Broken/bad.png", b"\x89PNG\r\n\x1a\n");
    fixture.folder("Documents/Empty");

    let summary = fixture.import(&[fixture.sources.join("Documents")], None);

    assert_completed(&summary);
    assert_eq!(summary.unsupported, 1);
    assert_eq!(summary.unreadable.len(), 1);
    assert!(fixture.collection_paths().is_empty());
}

#[test]
fn files_and_folders_can_be_imported_together() {
    let mut fixture = Fixture::new();
    let loose = fixture.sample("loose.svg", "dark-circle.svg");
    fixture.sample("Marques/red.png", "red-dot.png");

    let summary = fixture.import(&[loose, fixture.sources.join("Marques")], None);

    assert_eq!(summary.imported.len(), 2);
    assert_eq!(fixture.placements(), ["Marques/red.png", "loose.svg"]);
}

#[test]
fn progress_is_reported_before_each_file() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/a.png", "red-dot.png");
    fixture.sample("Marques/b.gif", "spinner.gif");
    fixture.sample("Marques/c.svg", "dark-circle.svg");
    let mut reports = Vec::new();

    fixture
        .library
        .import_paths(
            &[fixture.sources.join("Marques")],
            None,
            |_| true,
            |progress| {
                reports.push(progress);
                ImportControl::Continue
            },
        )
        .expect("import runs");

    assert_eq!(
        reports,
        [0, 1, 2].map(|done| ImportProgress { done, total: 3 })
    );
}

#[test]
fn a_cancelled_import_keeps_what_was_already_imported() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/a.png", "red-dot.png");
    fixture.sample("Marques/b.gif", "spinner.gif");
    fixture.sample("Marques/c.svg", "dark-circle.svg");

    let summary = fixture
        .library
        .import_paths(
            &[fixture.sources.join("Marques")],
            None,
            |_| true,
            |progress| {
                if progress.done == 1 {
                    ImportControl::Cancel
                } else {
                    ImportControl::Continue
                }
            },
        )
        .expect("import runs");

    assert!(
        matches!(summary.ending, ImportEnding::Cancelled),
        "{summary:?}"
    );
    assert_eq!(summary.imported.len(), 1);
    assert_eq!(fixture.placements(), ["Marques/a.png"]);
}

#[test]
fn a_serious_problem_stops_the_import_and_leaves_nothing_behind() {
    let mut fixture = Fixture::new();
    fixture.sample("Marques/a.png", "red-dot.png");
    fixture.sample("Marques/b.gif", "spinner.gif");
    let files_dir = fixture.library.root().join(FILES_DIR_NAME);
    fs::set_permissions(&files_dir, fs::Permissions::from_mode(0o555)).expect("locked");
    let mut reports = 0;

    let result = fixture.library.import_paths(
        &[fixture.sources.join("Marques")],
        None,
        |_| true,
        |_| {
            reports += 1;
            ImportControl::Continue
        },
    );

    fs::set_permissions(&files_dir, fs::Permissions::from_mode(0o755)).expect("unlocked");
    let summary = result.expect("import runs");
    assert!(
        matches!(
            summary.ending,
            ImportEnding::Interrupted(ImportError::Library(LibraryError::PermissionDenied))
        ),
        "{summary:?}"
    );
    assert_eq!(reports, 1);
    assert!(summary.imported.is_empty());
    assert!(fixture.collection_paths().is_empty());
    assert!(fixture.placements().is_empty());
}

#[test]
fn importing_into_a_missing_collection_is_refused_before_starting() {
    let mut fixture = Fixture::new();
    let clients = fixture
        .library
        .create_collection("Clients", None)
        .expect("collection is created");
    Connection::open(fixture.library.root().join(DATABASE_FILE_NAME))
        .expect("database opens")
        .execute("DELETE FROM collections", [])
        .expect("collection removed");
    fixture.sample("Marques/a.png", "red-dot.png");

    let result = fixture.library.import_paths(
        &[fixture.sources.join("Marques")],
        Some(clients),
        |_| true,
        |_| ImportControl::Continue,
    );

    assert!(
        matches!(result, Err(ImportError::CollectionNotFound(id)) if id == clients),
        "{result:?}"
    );
    assert!(fixture.placements().is_empty());
}

#[test]
fn only_newly_copied_files_over_50_mb_are_reported_as_large() {
    let mut fixture = Fixture::new();
    let padded_png = |name: &str, length: u64| {
        let path = fixture.sample(name, "red-dot.png");
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("sample opens");
        file.set_len(length).expect("sample padded");
        path
    };
    let at_limit = padded_png("Lourds/at-limit.png", LARGE_FILE_BYTES);
    let over_limit = padded_png("Lourds/over-limit.png", LARGE_FILE_BYTES + 1);
    fixture.sample("Lourds/small.gif", "spinner.gif");

    let first = fixture.import(&[fixture.sources.join("Lourds")], None);
    let again = fixture.import(&[at_limit, over_limit], None);

    assert_completed(&first);
    assert_eq!(first.imported.len(), 3);
    assert_eq!(first.large_imported, 1);
    assert_eq!(again.already_present, 2);
    assert_eq!(again.large_imported, 0);
}

#[test]
fn a_new_image_judged_damaged_is_listed_as_unreadable() {
    let mut fixture = Fixture::new();
    let damaged = fixture.sample("Marques/damaged.png", "red-dot.png");
    fixture.sample("Marques/fine.gif", "spinner.gif");

    let summary = fixture
        .library
        .import_paths(
            &[fixture.sources.join("Marques")],
            None,
            |path| !path.ends_with("damaged.png"),
            |_| ImportControl::Continue,
        )
        .expect("import runs");

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 1);
    assert_eq!(summary.unreadable, [damaged]);
    assert_eq!(fixture.placements(), ["Marques/fine.gif"]);
}

#[test]
fn only_new_supported_images_are_checked() {
    let mut fixture = Fixture::new();
    let known = fixture.sample("known.png", "red-dot.png");
    fixture.import(&[known], None);
    fixture.sample("Marques/again.png", "red-dot.png");
    fixture.sample("Marques/new.gif", "spinner.gif");
    fixture.write("Marques/notes.txt", b"text");
    let mut checked = Vec::new();

    fixture
        .library
        .import_paths(
            &[fixture.sources.join("Marques")],
            None,
            |path| {
                checked.push(path.file_name().expect("file name").to_owned());
                true
            },
            |_| ImportControl::Continue,
        )
        .expect("import runs");

    assert_eq!(checked, ["new.gif"]);
}

fn groups_checked(fixture: &mut Fixture, folder: &str) -> (Vec<Vec<String>>, ImportSummary) {
    let mut groups = Vec::new();
    let summary = fixture
        .library
        .import_paths_checking(
            &[fixture.sources.join(folder)],
            None,
            |files| {
                let names = files.iter().map(|file| {
                    let name = file.file_name().expect("file name");
                    name.to_string_lossy().into_owned()
                });
                groups.push(names.collect::<Vec<_>>());
                files
                    .iter()
                    .map(|file| !file.to_string_lossy().contains("damaged"))
                    .collect()
            },
            |_| ImportControl::Continue,
        )
        .expect("import runs");
    (groups, summary)
}

#[test]
fn several_images_are_checked_together_and_stored_in_their_order() {
    let mut fixture = Fixture::new();
    for index in 0..7 {
        let state = if index == 2 { "damaged" } else { "fine" };
        fixture.write(&format!("Lot/{index}-{state}.svg"), &numbered_svg(index));
    }
    fixture.write("Lot/1-notes.txt", b"text");
    fixture.write("Lot/3-same.svg", &numbered_svg(3));

    let (groups, summary) = groups_checked(&mut fixture, "Lot");

    assert_completed(&summary);
    assert!(groups.iter().all(|group| group.len() <= 4), "{groups:?}");
    assert!(groups.iter().any(|group| group.len() > 1), "{groups:?}");
    assert_eq!(
        summary.unreadable,
        [fixture.sources.join("Lot/2-damaged.svg")]
    );
    assert_eq!(summary.unsupported, 1);
    assert_eq!(summary.already_present, 1);
    let assets = fixture.library.visible_assets().expect("assets listed");
    let names: Vec<String> = summary
        .imported
        .iter()
        .filter_map(|id| assets.iter().find(|asset| asset.id == *id))
        .map(|asset| asset.display_name.clone())
        .collect();
    assert_eq!(
        names,
        ["0-fine", "1-fine", "3-fine", "4-fine", "5-fine", "6-fine"]
    );
}

#[test]
fn very_large_images_are_checked_one_at_a_time() {
    let mut fixture = Fixture::new();
    for index in 0..3 {
        let drawing = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10000\" height=\"8000\"><rect width=\"{index}\" height=\"8\"/></svg>"
        );
        fixture.write(&format!("Lot/{index}.svg"), drawing.as_bytes());
    }
    fixture.write("Lot/8.svg", &numbered_svg(8));
    fixture.write("Lot/9.svg", &numbered_svg(9));

    let (groups, summary) = groups_checked(&mut fixture, "Lot");

    assert_eq!(summary.imported.len(), 5);
    assert_eq!(
        groups,
        [
            vec!["0.svg"],
            vec!["1.svg"],
            vec!["2.svg", "8.svg", "9.svg"]
        ]
    );
}

#[test]
fn a_cancelled_import_keeps_only_what_came_before() {
    let mut fixture = Fixture::new();
    for index in 0..8 {
        fixture.write(&format!("Lot/{index}.svg"), &numbered_svg(index));
    }

    let summary = fixture
        .library
        .import_paths_checking(
            &[fixture.sources.join("Lot")],
            None,
            |files| vec![true; files.len()],
            |progress| {
                if progress.done == 2 {
                    ImportControl::Cancel
                } else {
                    ImportControl::Continue
                }
            },
        )
        .expect("import runs");

    assert!(matches!(summary.ending, ImportEnding::Cancelled));
    assert_eq!(summary.imported.len(), 2);
    assert_eq!(fixture.library.visible_assets().expect("listed").len(), 2);
}

#[test]
fn every_file_of_a_large_folder_is_kept_after_reopening() {
    let mut fixture = Fixture::new();
    for index in 0..60 {
        fixture.write(&format!("Lot/{index}.svg"), &numbered_svg(index));
    }

    let summary = fixture.import(&[fixture.sources.join("Lot")], None);

    assert_completed(&summary);
    assert_eq!(summary.imported.len(), 60);
    let root = fixture.library.root().to_path_buf();
    drop(fixture.library);
    let reopened = Library::open(&root).expect("library reopens");
    assert_eq!(reopened.visible_assets().expect("assets listed").len(), 60);
    assert_eq!(stored_folders(&root).len(), 60);
}

#[test]
fn an_import_stopped_abruptly_leaves_no_file_without_its_record() {
    let workspace = tempfile::tempdir().expect("temporary directory");
    let mut library = Library::create(workspace.path(), "Essai").expect("library is created");
    let root = library.root().to_path_buf();
    let folder = workspace.path().join("Lot");
    fs::create_dir(&folder).expect("folder created");
    for index in 0..3 {
        fs::write(folder.join(format!("{index}.svg")), numbered_svg(index)).expect("written");
    }

    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        library.import_paths(
            std::slice::from_ref(&folder),
            None,
            |_| true,
            |progress| {
                assert!(progress.done < 2, "the import stops abruptly");
                ImportControl::Continue
            },
        )
    }));
    drop(library);

    assert!(stopped.is_err());
    let reopened = Library::open(&root).expect("library reopens");
    let recorded = reopened.visible_assets().expect("assets listed");
    let mut recorded_folders: Vec<String> =
        recorded.iter().map(|asset| asset.id.to_string()).collect();
    recorded_folders.sort();
    assert_eq!(stored_folders(&root), recorded_folders);
}

fn numbered_svg(index: usize) -> Vec<u8> {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"><rect width=\"{index}\" height=\"8\"/></svg>"
    )
    .into_bytes()
}

fn stored_folders(root: &Path) -> Vec<String> {
    asset_folders(&root.join(FILES_DIR_NAME))
}

fn asset_folders(files_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(files_dir)
        .expect("files folder listed")
        .flat_map(|entry| {
            let entry = entry.expect("entry read");
            if is_bucket(&entry) {
                folder_names(&entry.path())
            } else {
                vec![entry.file_name().to_string_lossy().into_owned()]
            }
        })
        .collect();
    names.sort();
    names
}

fn is_bucket(entry: &fs::DirEntry) -> bool {
    entry.file_name().len() == 2 && entry.path().is_dir()
}

fn folder_names(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .expect("bucket listed")
        .map(|entry| {
            entry
                .expect("entry read")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn a_library_inside_an_imported_folder_is_left_alone() {
    let mut fixture = Fixture::new();
    let photos = fixture.folder("Photos");
    fixture.sample("Photos/red.png", "red-dot.png");
    let mut other = Library::create(&photos, "Old").expect("other library is created");
    let elsewhere = fixture.sample("Elsewhere/blue.png", "dark-circle.svg");
    other.import_file(&elsewhere, None).expect("asset is added");
    drop(other);

    let summary = fixture.import(&[photos], None);

    assert_eq!(fixture.placements(), ["Photos/red.png"]);
    assert_eq!(fixture.collection_paths(), ["Photos"]);
    assert!(summary.unreadable.is_empty());
}

#[test]
fn a_library_given_as_a_source_imports_nothing() {
    let mut fixture = Fixture::new();
    let photos = fixture.folder("Photos");
    let mut other = Library::create(&photos, "Old").expect("other library is created");
    let elsewhere = fixture.sample("Elsewhere/blue.png", "dark-circle.svg");
    other.import_file(&elsewhere, None).expect("asset is added");
    let root = other.root().to_path_buf();
    drop(other);

    fixture.import(&[root], None);

    assert!(fixture.placements().is_empty());
    assert!(fixture.collection_paths().is_empty());
}

#[test]
fn a_file_named_like_our_database_does_not_hide_its_folder() {
    let mut fixture = Fixture::new();
    fixture.sample("Photos/red.png", "red-dot.png");
    fixture.write("Photos/library.db", b"another program");

    let summary = fixture.import(&[fixture.sources.join("Photos")], None);

    assert_eq!(fixture.placements(), ["Photos/red.png"]);
    assert_eq!(summary.unsupported, 1);
}

#[test]
fn an_eagle_library_is_left_out_and_told() {
    let mut fixture = Fixture::new();
    fixture.sample("Brands.library/images/A.info/red.png", "red-dot.png");
    fixture.write("Brands.library/metadata.json", b"{}");
    fixture.sample("Notes.library/images/blue.png", "blue-photo.jpg");

    let chosen = fixture.import(&[fixture.sources.join("Brands.library")], None);
    let around = fixture.import(&[fixture.sources.clone()], None);

    assert!(chosen.imported.is_empty());
    assert_eq!(chosen.ignored_eagle_libraries, 1);
    assert_eq!(around.ignored_eagle_libraries, 1);
    assert_eq!(around.imported.len(), 1, "an ordinary folder still enters");
}

#[test]
fn what_comes_from_another_library_is_counted() {
    let mut other = Fixture::new();
    other.sample("red.png", "red-dot.png");
    other.import(&[other.sources.join("red.png")], None);
    let kept = other.library.visible_assets().expect("listed");
    let stored = other.library.root().join(&kept[0].stored_path);
    let mut fixture = Fixture::new();
    fixture.sample("blue.jpg", "blue-photo.jpg");

    let summary = fixture.import(&[stored, fixture.sources.join("blue.jpg")], None);

    assert_eq!(summary.imported.len(), 2);
    assert_eq!(summary.from_other_libraries, 1);
}
