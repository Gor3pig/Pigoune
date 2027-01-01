use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, BLUR, Geometry, Options, Rect, Shape,
};
use pigoune_core::{
    AssetCommand, AssetId, CollectionCommand, CollectionId, CreditsTable, ExportProgress,
    FlatFiles, ImportOutcome, Library, TextField, annotated_file_name,
};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn import(library: &mut Library, name: &str, collection: Option<CollectionId>) -> AssetId {
    match library
        .import_file(&sample(name), collection)
        .expect("import succeeds")
    {
        ImportOutcome::Imported(id) => id,
        other => panic!("the resource is new, got {other:?}"),
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("folder is readable")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

struct Setup {
    _workspace: tempfile::TempDir,
    destination: tempfile::TempDir,
    library: Library,
}

impl Setup {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library");
        Self {
            _workspace: workspace,
            destination: tempfile::tempdir().expect("destination"),
            library,
        }
    }

    fn collection(&mut self, name: &str, parent: Option<CollectionId>) -> CollectionId {
        self.library
            .create_collection(name, parent)
            .expect("collection is created")
    }

    fn plan(&self) -> pigoune_core::LibraryExportPlan {
        self.library
            .library_export_plan("Non classés", "(annoté)")
            .expect("plan")
    }

    fn export(&self) -> pigoune_core::LibraryExportReport {
        self.plan()
            .run(self.destination.path(), &FlatFiles::new())
            .expect("export succeeds")
    }
}

#[test]
fn the_library_becomes_a_folder_with_its_collections_as_sub_folders() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    let clients = setup.collection("Clients", Some(logos));
    let former = setup.collection("Former", Some(clients));
    let icons = setup.collection("Icons", None);
    import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(clients));
    import(&mut setup.library, "dark-circle.svg", Some(former));
    import(&mut setup.library, "green-square.webp", Some(icons));

    let report = setup.export();

    assert_eq!(report.exported, 4);
    assert!(report.failures.is_empty());
    assert_eq!(report.folder, setup.destination.path().join("Essai"));
    assert_eq!(names_in(&report.folder), ["Icons", "Logos"]);
    assert_eq!(
        names_in(&report.folder.join("Logos")),
        ["Clients", "red-dot.png"]
    );
    assert_eq!(
        names_in(&report.folder.join("Logos/Clients")),
        ["Former", "blue-photo.jpg"]
    );
    assert_eq!(
        names_in(&report.folder.join("Logos/Clients/Former")),
        ["dark-circle.svg"]
    );
}

#[test]
fn unclassified_resources_go_into_a_folder_with_the_given_name() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", None);

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Logos", "Non classés"]);
    assert_eq!(
        names_in(&report.folder.join("Non classés")),
        ["blue-photo.jpg"]
    );
}

#[test]
fn there_is_no_unclassified_folder_when_everything_is_classified() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    import(&mut setup.library, "red-dot.png", Some(logos));

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Logos"]);
}

#[test]
fn a_collection_with_the_same_name_keeps_it_and_the_unclassified_folder_is_numbered() {
    let mut setup = Setup::new();
    let own = setup.collection("Non classés", None);
    import(&mut setup.library, "red-dot.png", Some(own));
    import(&mut setup.library, "blue-photo.jpg", None);

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Non classés", "Non classés (2)"]);
    assert_eq!(
        names_in(&report.folder.join("Non classés")),
        ["red-dot.png"]
    );
    assert_eq!(
        names_in(&report.folder.join("Non classés (2)")),
        ["blue-photo.jpg"]
    );
}

#[test]
fn a_resource_in_two_collections_is_copied_into_each() {
    let mut setup = Setup::new();
    let first = setup.collection("First", None);
    let second = setup.collection("Second", None);
    let dot = import(&mut setup.library, "red-dot.png", Some(first));
    setup
        .library
        .apply_collection_command(&CollectionCommand::AddAssets {
            collection: second,
            assets: vec![dot],
        })
        .expect("resource is added");

    let report = setup.export();

    assert_eq!(report.exported, 2);
    assert_eq!(names_in(&report.folder.join("First")), ["red-dot.png"]);
    assert_eq!(names_in(&report.folder.join("Second")), ["red-dot.png"]);
}

#[test]
fn the_exported_files_are_identical_to_the_stored_ones() {
    let mut setup = Setup::new();
    import(&mut setup.library, "blue-photo.jpg", None);

    let report = setup.export();

    assert_eq!(
        fs::read(report.folder.join("Non classés/blue-photo.jpg")).expect("read"),
        fs::read(sample("blue-photo.jpg")).expect("read")
    );
}

#[test]
fn empty_collections_still_get_their_folder() {
    let mut setup = Setup::new();
    let pack = setup.collection("Pack", None);
    setup.collection("Later", Some(pack));
    setup.collection("Empty", None);
    import(&mut setup.library, "red-dot.png", Some(pack));

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Empty", "Pack"]);
    assert!(names_in(&report.folder.join("Empty")).is_empty());
    assert!(names_in(&report.folder.join("Pack/Later")).is_empty());
}

#[test]
fn a_library_without_resources_has_a_total_of_zero() {
    let mut setup = Setup::new();
    setup.collection("Empty", None);

    assert_eq!(setup.plan().total(), 0);
}

#[test]
fn resources_in_the_trash_are_not_exported() {
    let mut setup = Setup::new();
    let pack = setup.collection("Pack", None);
    let dot = import(&mut setup.library, "red-dot.png", Some(pack));
    import(&mut setup.library, "blue-photo.jpg", Some(pack));
    import(&mut setup.library, "dark-circle.svg", None);
    let loose = setup
        .library
        .visible_assets_in(pigoune_core::AssetView::Unclassified)
        .expect("assets")[0]
        .id;
    setup
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![dot, loose],
            trashed: true,
        })
        .expect("resources are trashed");

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Pack"]);
    assert_eq!(names_in(&report.folder.join("Pack")), ["blue-photo.jpg"]);
}

#[test]
fn an_existing_folder_is_never_overwritten() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png", None);
    fs::create_dir(setup.destination.path().join("Essai")).expect("existing folder");
    fs::write(setup.destination.path().join("Essai/mine.txt"), b"mine").expect("file");

    let report = setup.export();

    assert_eq!(report.folder, setup.destination.path().join("Essai (2)"));
    assert_eq!(
        names_in(&setup.destination.path().join("Essai")),
        ["mine.txt"]
    );
}

#[test]
fn forbidden_characters_in_collection_names_are_replaced() {
    let mut setup = Setup::new();
    let pack = setup.collection("Logos / Icons", None);
    import(&mut setup.library, "red-dot.png", Some(pack));

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["Logos - Icons"]);
}

#[test]
fn names_that_clash_once_cleaned_are_numbered() {
    let mut setup = Setup::new();
    let first = setup.collection("A/B", None);
    let second = setup.collection("A-B", None);
    import(&mut setup.library, "red-dot.png", Some(first));
    import(&mut setup.library, "blue-photo.jpg", Some(second));

    let report = setup.export();

    assert_eq!(names_in(&report.folder), ["A-B", "A-B (2)"]);
}

#[test]
fn a_missing_stored_file_is_reported_and_the_others_are_exported() {
    let mut setup = Setup::new();
    let pack = setup.collection("Pack", None);
    let dot = import(&mut setup.library, "red-dot.png", Some(pack));
    import(&mut setup.library, "blue-photo.jpg", Some(pack));
    let asset = setup.library.asset(dot).expect("query").expect("asset");
    fs::remove_file(setup.library.root().join(&asset.stored_path)).expect("file removed");

    let report = setup.export();

    assert_eq!(report.exported, 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].name, asset.display_name);
    assert_eq!(names_in(&report.folder.join("Pack")), ["blue-photo.jpg"]);
}

#[test]
fn a_missing_destination_is_refused() {
    let mut setup = Setup::new();
    import(&mut setup.library, "red-dot.png", None);

    let result = setup
        .plan()
        .run(&setup.destination.path().join("nowhere"), &FlatFiles::new());

    assert!(result.is_err());
}

#[test]
fn the_outline_shows_the_folders_with_their_file_counts() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    let clients = setup.collection("Clients", Some(logos));
    let icons = setup.collection("Icons", None);
    import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(clients));
    import(&mut setup.library, "dark-circle.svg", Some(clients));
    import(&mut setup.library, "green-square.webp", Some(icons));
    import(&mut setup.library, "spinner.gif", None);

    let outline = setup
        .library
        .export_outline("Non classés")
        .expect("outline");

    let lines: Vec<(usize, &str, usize)> = outline
        .folders
        .iter()
        .map(|folder| (folder.depth, folder.name.as_str(), folder.files))
        .collect();
    assert_eq!(outline.root, "Essai");
    assert_eq!(
        lines,
        [
            (1, "Logos", 3),
            (2, "Clients", 2),
            (1, "Icons", 1),
            (1, "Non classés", 1),
        ]
    );
    assert_eq!(outline.more, 0);
}

#[test]
fn the_outline_keeps_a_line_for_the_unclassified_folder_and_counts_the_others() {
    let mut setup = Setup::new();
    for index in 0..8 {
        setup.collection(&format!("Pack {index}"), None);
    }
    import(&mut setup.library, "red-dot.png", None);

    let outline = setup
        .library
        .export_outline("Non classés")
        .expect("outline");

    assert_eq!(outline.folders.len(), 5);
    assert_eq!(outline.folders.last().expect("last").name, "Non classés");
    assert_eq!(outline.more, 4);
}

#[test]
fn the_outline_of_an_empty_library_has_only_its_name() {
    let setup = Setup::new();

    let outline = setup
        .library
        .export_outline("Non classés")
        .expect("outline");

    assert!(outline.folders.is_empty());
    assert_eq!(outline.more, 0);
}

fn annotate(library: &mut Library, id: AssetId) {
    let shape = Shape::new(
        "blur",
        Geometry::Box(Rect {
            x: 0.0,
            y: 0.0,
            width: 4.0,
            height: 4.0,
        }),
        Options::defaults(BLUR.options),
    );
    library
        .save_annotations(
            id,
            &AnnotationDocument::new(None, vec![AnnotationObject::new(1, shape)]),
        )
        .expect("annotated");
}

fn flat_file(setup: &Setup, name: &str, content: &[u8]) -> PathBuf {
    let path = setup.destination.path().join(format!("flat-{name}"));
    fs::write(&path, content).expect("flat written");
    path
}

#[test]
fn an_annotated_image_is_exported_as_its_original_and_a_flattened_copy() {
    let mut setup = Setup::new();
    let photo = import(&mut setup.library, "blue-photo.jpg", None);
    let plain = import(&mut setup.library, "red-dot.png", None);
    annotate(&mut setup.library, photo);
    let flat = flat_file(&setup, "photo", b"flattened png");
    let mut flats = FlatFiles::new();
    flats.insert(photo, flat);
    let before = fs::read(
        setup
            .library
            .root()
            .join(&(setup.library.asset(photo).expect("q").expect("asset")).stored_path),
    )
    .expect("original");

    let exported = setup
        .plan()
        .run(&setup.destination.path().join("out").tap_create(), &flats)
        .expect("exported");

    let names = names_in(&exported.folder.join("Non classés"));
    assert!(names.contains(&"blue-photo.jpg".to_owned()), "{names:?}");
    assert!(
        names.contains(&"blue-photo (annoté).png".to_owned()),
        "{names:?}"
    );
    assert!(names.contains(&"red-dot.png".to_owned()), "{names:?}");
    assert_eq!(
        names.len(),
        3,
        "an image without annotations is exported once"
    );
    assert_eq!(
        fs::read(exported.folder.join("Non classés/blue-photo (annoté).png")).expect("flat"),
        b"flattened png"
    );
    assert_eq!(
        fs::read(exported.folder.join("Non classés/blue-photo.jpg")).expect("original"),
        before
    );
    let _ = plain;
    assert_eq!(exported.exported, 3);
}

trait TapCreate {
    fn tap_create(self) -> Self;
}

impl TapCreate for PathBuf {
    fn tap_create(self) -> Self {
        fs::create_dir_all(&self).expect("folder");
        self
    }
}

#[test]
fn a_missing_flattened_copy_is_reported_and_the_original_is_still_exported() {
    let mut setup = Setup::new();
    let photo = import(&mut setup.library, "blue-photo.jpg", None);
    annotate(&mut setup.library, photo);

    let report = setup
        .plan()
        .run(setup.destination.path(), &FlatFiles::new())
        .expect("exported");

    assert_eq!(report.failures.len(), 1);
    assert!(
        report.failures[0].annotated_copy,
        "the missing piece is the flattened copy"
    );
    assert_eq!(report.failures[0].name, "blue-photo");
    assert_eq!(report.exported, 1);
    assert_eq!(
        names_in(&report.folder.join("Non classés")),
        ["blue-photo.jpg"]
    );
}

#[test]
fn a_failure_of_an_original_is_not_mistaken_for_a_missing_flattened_copy() {
    let mut setup = Setup::new();
    let photo = import(&mut setup.library, "blue-photo.jpg", None);
    let asset = setup.library.asset(photo).expect("q").expect("asset");
    fs::remove_file(setup.library.root().join(&asset.stored_path)).expect("original removed");

    let report = setup
        .plan()
        .run(setup.destination.path(), &FlatFiles::new())
        .expect("report");

    assert_eq!(report.failures.len(), 1);
    assert!(!report.failures[0].annotated_copy);
    assert_eq!(report.exported, 0);
}

#[test]
fn a_flattened_name_never_overwrites_an_existing_file() {
    let mut setup = Setup::new();
    let photo = import(&mut setup.library, "blue-photo.jpg", None);
    annotate(&mut setup.library, photo);
    let again = import(&mut setup.library, "red-dot.png", None);
    setup
        .library
        .apply_asset_command(&AssetCommand::Rename {
            asset: again,
            name: "blue-photo (annoté)".to_owned(),
        })
        .expect("renamed");
    let mut flats = FlatFiles::new();
    flats.insert(photo, flat_file(&setup, "photo", b"flattened png"));

    let report = setup
        .plan()
        .run(setup.destination.path(), &flats)
        .expect("exported");

    let names = names_in(&report.folder.join("Non classés"));
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&"blue-photo.jpg".to_owned()));
    assert!(names.contains(&"blue-photo (annoté).png".to_owned()));
}

fn setup_with_three_files() -> Setup {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(logos));
    import(&mut setup.library, "dark-circle.svg", None);
    setup
}

#[test]
fn the_progress_counts_every_file_up_to_the_total() {
    let setup = setup_with_three_files();
    let mut seen = Vec::new();

    let report = setup
        .plan()
        .run_with_progress(setup.destination.path(), &FlatFiles::new(), |progress| {
            seen.push(progress);
            ControlFlow::Continue(())
        })
        .expect("export succeeds");

    assert_eq!(
        seen,
        [
            ExportProgress { done: 1, total: 3 },
            ExportProgress { done: 2, total: 3 },
            ExportProgress { done: 3, total: 3 },
        ]
    );
    assert_eq!(report.exported, 3);
    assert!(!report.canceled);
}

#[test]
fn canceling_stops_after_the_current_file_and_keeps_what_was_copied() {
    let setup = setup_with_three_files();

    let report = setup
        .plan()
        .run_with_progress(setup.destination.path(), &FlatFiles::new(), |progress| {
            if progress.done == 2 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .expect("a canceled export still reports");

    assert!(report.canceled);
    assert_eq!(report.exported, 2);
    let copied: usize = walk_files(&report.folder);
    assert_eq!(copied, 2, "nothing more is copied after the cancellation");
}

fn walk_files(folder: &Path) -> usize {
    fs::read_dir(folder)
        .expect("folder is readable")
        .map(|entry| {
            let path = entry.expect("entry").path();
            if path.is_dir() { walk_files(&path) } else { 1 }
        })
        .sum()
}

fn three_ids(setup: &Setup) -> Vec<AssetId> {
    setup
        .library
        .visible_assets()
        .expect("assets")
        .into_iter()
        .map(|asset| asset.id)
        .collect()
}

#[test]
fn a_selection_is_copied_with_a_progress_for_each_file() {
    let setup = setup_with_three_files();
    let ids = three_ids(&setup);
    let mut seen = Vec::new();

    let report = setup
        .library
        .selection_export_plan(&ids, setup.destination.path(), &FlatFiles::new())
        .expect("plan")
        .run(|progress| {
            seen.push(progress);
            ControlFlow::Continue(())
        })
        .expect("copies");

    assert_eq!(report.copies.len(), 3);
    assert!(!report.canceled);
    assert_eq!(seen.last(), Some(&ExportProgress { done: 3, total: 3 }));
    assert_eq!(seen.len(), 3);
}

#[test]
fn canceling_a_selection_copy_keeps_the_files_already_copied() {
    let setup = setup_with_three_files();
    let ids = three_ids(&setup);

    let report = setup
        .library
        .selection_export_plan(&ids, setup.destination.path(), &FlatFiles::new())
        .expect("plan")
        .run(|progress| {
            if progress.done == 1 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .expect("a canceled copy still reports");

    assert!(report.canceled);
    assert_eq!(report.copies.len(), 1);
    assert_eq!(names_in(setup.destination.path()).len(), 1);
}

#[test]
fn a_refused_folder_is_reported_and_the_rest_goes_on() {
    use std::os::unix::fs::PermissionsExt;

    let mut setup = Setup::new();
    let pack = setup.collection("Pack", None);
    let closed = setup.collection("Closed", Some(pack));
    let deep = setup.collection("Deep", Some(closed));
    let other = setup.collection("Zebra", None);
    import(&mut setup.library, "red-dot.png", Some(pack));
    import(&mut setup.library, "blue-photo.jpg", Some(closed));
    import(&mut setup.library, "dark-circle.svg", Some(deep));
    import(&mut setup.library, "still.gif", Some(other));
    let destination = setup.destination.path().to_path_buf();
    let pack_folder = destination.join("Essai/Pack");
    let mut steps = Vec::new();

    let report = setup
        .plan()
        .run_with_progress(&destination, &FlatFiles::new(), |progress| {
            if progress.done == 1 {
                fs::set_permissions(&pack_folder, fs::Permissions::from_mode(0o555))
                    .expect("permissions change");
            }
            steps.push(progress.done);
            std::ops::ControlFlow::Continue(())
        });

    let enforced = fs::write(pack_folder.join("probe"), b"x").is_err();
    fs::set_permissions(&pack_folder, fs::Permissions::from_mode(0o755))
        .expect("permissions change");
    let report = report.expect("the export goes on");
    if enforced {
        assert_eq!(report.exported, 2);
        assert_eq!(report.failures.len(), 2);
        assert_eq!(names_in(&report.folder.join("Zebra")), ["still.gif"]);
        assert_eq!(steps, [1, 2, 3, 4]);
    }
}

#[test]
fn an_annotated_image_is_offered_under_its_own_name() {
    let mut setup = Setup::new();
    let id = import(&mut setup.library, "blue-photo.jpg", None);
    let offered = |library: &Library| {
        let asset = library.asset(id).expect("read").expect("an asset");
        annotated_file_name(&asset, "(annotated)")
    };
    assert_eq!(offered(&setup.library), "blue-photo (annotated).png");

    let renamed = AssetCommand::Rename {
        asset: id,
        name: "Team / May.jpg".to_owned(),
    };
    setup
        .library
        .apply_asset_command(&renamed)
        .expect("renamed");
    assert_eq!(offered(&setup.library), "Team - May (annotated).png");
}

fn credits_table() -> CreditsTable {
    CreditsTable {
        file_name: "Credits".to_owned(),
        headings: ["File", "Name", "Author", "License", "Source"].map(str::to_owned),
    }
}

#[test]
fn one_collection_is_exported_with_its_sub_collections_and_nothing_else() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    let clients = setup.collection("Clients", Some(logos));
    let icons = setup.collection("Icons", None);
    import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(clients));
    import(&mut setup.library, "green-square.webp", Some(icons));
    import(&mut setup.library, "dark-circle.svg", None);
    fs::create_dir(setup.destination.path().join("Logos")).expect("already there");

    let plan = setup
        .library
        .collection_export_plan(logos, "(annoté)")
        .expect("read")
        .expect("the collection is known");
    assert_eq!(plan.total(), 2);
    let report = plan
        .run(setup.destination.path(), &FlatFiles::new())
        .expect("exported");

    assert_eq!(report.exported, 2);
    assert_eq!(
        report.folder,
        setup.destination.path().join("Logos (2)"),
        "nothing is overwritten"
    );
    assert_eq!(names_in(&report.folder), ["Clients", "red-dot.png"]);
    assert_eq!(names_in(&report.folder.join("Clients")), ["blue-photo.jpg"]);
}

#[test]
fn a_collection_that_is_gone_has_no_plan() {
    let mut setup = Setup::new();
    let gone = setup.collection("Gone", None);
    setup
        .library
        .apply_collection_command(&CollectionCommand::Delete { id: gone })
        .expect("deleted");
    let plan = setup.library.collection_export_plan(gone, "(annoté)");
    assert_eq!(plan.expect("read"), None);
}

#[test]
fn the_credits_table_lists_each_file_and_never_the_notes() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    let clients = setup.collection("Clients", Some(logos));
    let dot = import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(clients));
    assert!(!setup.plan().has_credits());
    for (field, value) in [
        (TextField::Author, "Ada, Bob"),
        (TextField::License, "CC0"),
        (TextField::Note, "private words"),
    ] {
        setup
            .library
            .apply_asset_command(&AssetCommand::SetText {
                asset: dot,
                field,
                value: value.to_owned(),
            })
            .expect("written");
    }
    let plan = setup.plan();
    assert!(plan.has_credits());
    let report = plan
        .with_credits(credits_table())
        .run(setup.destination.path(), &FlatFiles::new())
        .expect("exported");

    assert_eq!(report.exported, 2, "the table is not counted as an image");
    assert_eq!(names_in(&report.folder), ["Credits.csv", "Logos"]);
    let table = fs::read_to_string(report.folder.join("Credits.csv")).expect("read");
    assert_eq!(
        table,
        "\u{feff}File,Name,Author,License,Source\r\n\
         Logos/red-dot.png,red-dot,\"Ada, Bob\",CC0,\r\n\
         Logos/Clients/blue-photo.jpg,blue-photo,,,\r\n"
    );
}

#[test]
fn a_missing_file_is_not_listed_in_the_credits_table() {
    let mut setup = Setup::new();
    let logos = setup.collection("Logos", None);
    let dot = import(&mut setup.library, "red-dot.png", Some(logos));
    import(&mut setup.library, "blue-photo.jpg", Some(logos));
    let asset = setup.library.asset(dot).expect("read").expect("known");
    fs::remove_file(setup.library.root().join(&asset.stored_path)).expect("removed");

    let report = setup
        .plan()
        .with_credits(credits_table())
        .run(setup.destination.path(), &FlatFiles::new())
        .expect("exported");

    assert_eq!((report.exported, report.failures.len()), (1, 1));
    let table = fs::read_to_string(report.folder.join("Credits.csv")).expect("read");
    assert!(table.contains("blue-photo.jpg") && !table.contains("red-dot"));
}
