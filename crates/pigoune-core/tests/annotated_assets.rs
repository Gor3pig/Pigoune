use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, BLUR, Background, DocumentError, Dressing, Geometry,
    Options, Rect, Shape,
};
use pigoune_core::{
    AnnotatedError, AssetCommand, AssetId, AssetView, CollectionCommand, ImportOutcome, Library,
    TagCommand, TextField,
};
use rusqlite::Connection;
use tempfile::TempDir;

fn blur_shape(x: f32) -> Shape {
    Shape::new(
        "blur",
        Geometry::Box(Rect {
            x,
            y: 2.0,
            width: 30.0,
            height: 40.0,
        }),
        Options::defaults(BLUR.options),
    )
}

fn document_with_a_blur(x: f32) -> AnnotationDocument {
    AnnotationDocument::new(None, vec![AnnotationObject::new(1, blur_shape(x))])
}

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

struct Fixture {
    _workspace: TempDir,
    sources: TempDir,
    library: Library,
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library");
        Self {
            _workspace: workspace,
            sources: tempfile::tempdir().expect("sources"),
            library,
        }
    }

    fn png(&self, name: &str, number: usize) -> PathBuf {
        let mut bytes = fs::read(sample("red-dot.png")).expect("sample is read");
        bytes.extend_from_slice(number.to_string().as_bytes());
        let path = self.sources.path().join(name);
        fs::write(&path, bytes).expect("source written");
        path
    }

    fn import(&mut self, name: &str, number: usize) -> AssetId {
        let path = self.png(name, number);
        let ImportOutcome::Imported(id) = self.library.import_file(&path, None).expect("imported")
        else {
            panic!("a new image");
        };
        id
    }

    fn stored_file(&self, id: AssetId) -> PathBuf {
        let asset = self.library.asset(id).expect("q").expect("asset");
        self.library.root().join(asset.stored_path)
    }

    fn files_on_disk(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        collect(&self.library.root().join("files"), &mut found);
        found.sort();
        found
    }

    fn problems(&self) -> usize {
        self.library
            .health_plan()
            .expect("plan")
            .run(|_| ControlFlow::Continue(()))
            .expect("not cancelled")
            .problems()
    }

    fn database(&self) -> Connection {
        Connection::open(self.library.root().join("library.db")).expect("database opens")
    }
}

fn collect(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            collect(&entry.path(), found);
        } else {
            found.push(entry.path());
        }
    }
}

#[test]
fn annotating_an_existing_resource_attaches_a_document_and_never_touches_the_file() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    let before = fs::read(fixture.stored_file(id)).expect("file");
    let asset_before = fixture.library.asset(id).expect("q").expect("asset");
    assert!(fixture.library.annotations(id).expect("q").is_none());

    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");

    assert_eq!(fs::read(fixture.stored_file(id)).expect("file"), before);
    let asset_after = fixture.library.asset(id).expect("q").expect("asset");
    assert_eq!(asset_after.content_hash, asset_before.content_hash);
    assert_eq!(asset_after.stored_path, asset_before.stored_path);
    assert_eq!(asset_after.byte_size, asset_before.byte_size);
    assert_eq!(fixture.files_on_disk().len(), 1, "no copy, no extra file");
    assert_eq!(fixture.library.annotated_ids().expect("ids").len(), 1);
    assert_eq!(
        fixture
            .library
            .annotation_document(id)
            .expect("q")
            .expect("some"),
        document_with_a_blur(1.0)
    );
    assert_eq!(fixture.problems(), 0);
}

#[test]
fn successive_saves_replace_the_document_of_the_same_resource() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("first");
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(9.0))
        .expect("second");

    assert_eq!(fixture.asset_count(), 1);
    assert_eq!(
        fixture
            .library
            .annotation_document(id)
            .expect("q")
            .expect("some"),
        document_with_a_blur(9.0)
    );
    let rows: i64 = fixture
        .database()
        .query_row("SELECT count(*) FROM asset_annotations", [], |row| {
            row.get(0)
        })
        .expect("counted");
    assert_eq!(rows, 1);
}

impl Fixture {
    fn asset_count(&self) -> usize {
        self.library
            .visible_assets_in(AssetView::All)
            .expect("listed")
            .len()
    }
}

#[test]
fn saving_an_empty_document_removes_the_annotations() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");
    fixture
        .library
        .save_annotations(id, &AnnotationDocument::default())
        .expect("emptied");
    assert!(fixture.library.annotations(id).expect("q").is_none());
    assert!(fixture.library.annotated_ids().expect("ids").is_empty());
}

fn dressed_document() -> AnnotationDocument {
    let mut document = AnnotationDocument::default();
    document.dressing = Some(Dressing::new(Background::Transparent, 8, 16, 55));
    document
}

#[test]
fn an_image_that_is_only_dressed_keeps_its_dressing_and_its_file() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png", 1);
    let before = fs::read(fixture.stored_file(id)).expect("read");
    fixture
        .library
        .save_annotations(id, &dressed_document())
        .expect("saved");
    assert_eq!(
        fixture.library.annotation_document(id).expect("q"),
        Some(dressed_document())
    );
    assert!(
        fixture
            .library
            .annotated_ids()
            .expect("listed")
            .contains(&id)
    );
    assert_eq!(fs::read(fixture.stored_file(id)).expect("read"), before);
    let dressed_key = fixture
        .library
        .annotation_render(id)
        .expect("q")
        .expect("render")
        .key;
    let mut wider = dressed_document();
    wider.dressing = Some(Dressing::new(Background::Transparent, 9, 16, 55));
    fixture.library.save_annotations(id, &wider).expect("saved");
    assert_ne!(
        fixture
            .library
            .annotation_render(id)
            .expect("q")
            .expect("render")
            .key,
        dressed_key,
        "another margin is another picture"
    );
    fixture
        .library
        .save_annotations(id, &AnnotationDocument::default())
        .expect("saved");
    assert_eq!(fixture.library.annotations(id).expect("q"), None);
}

#[test]
fn a_new_capture_that_is_only_dressed_is_imported_with_its_dressing() {
    let mut fixture = Fixture::new();
    let path = fixture.png("capture.png", 7);
    let id = fixture
        .library
        .import_with_annotations(&path, &dressed_document())
        .expect("imported");
    assert_eq!(
        fixture.library.annotation_document(id).expect("q"),
        Some(dressed_document())
    );
}

#[test]
fn favorites_notes_tags_and_names_are_untouched_by_annotating() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .apply_asset_command(&AssetCommand::Batch(vec![
            AssetCommand::SetFavorite {
                assets: vec![id],
                favorite: true,
            },
            AssetCommand::SetText {
                asset: id,
                field: TextField::Note,
                value: "holiday".to_owned(),
            },
            AssetCommand::Rename {
                asset: id,
                name: "Holiday".to_owned(),
            },
        ]))
        .expect("metadata");
    fixture
        .library
        .apply_tag_command(&TagCommand::Add {
            assets: vec![id],
            name: "trip".to_owned(),
        })
        .expect("tag");
    let before = fixture.library.asset(id).expect("q").expect("asset");

    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");

    let after = fixture.library.asset(id).expect("q").expect("asset");
    assert_eq!(before, after);
    assert!(after.is_favorite);
    assert_eq!(after.note, "holiday");
    assert_eq!(after.display_name, "Holiday");
    assert_eq!(fixture.library.tags_of(id).expect("tags").len(), 1);
}

#[test]
fn annotating_an_unknown_resource_is_refused() {
    let mut fixture = Fixture::new();
    let elsewhere = tempfile::tempdir().expect("temporary directory");
    let mut other = Library::create(elsewhere.path(), "Autre").expect("library");
    let ImportOutcome::Imported(unknown) = other
        .import_file(&sample("red-dot.png"), None)
        .expect("imported")
    else {
        panic!("new");
    };
    assert!(matches!(
        fixture
            .library
            .save_annotations(unknown, &document_with_a_blur(1.0)),
        Err(AnnotatedError::AssetNotFound(id)) if id == unknown
    ));
}

#[test]
fn a_new_capture_is_imported_with_its_document_in_one_call() {
    let mut fixture = Fixture::new();
    let capture = fixture.png("capture.png", 7);

    let id = fixture
        .library
        .import_with_annotations(&capture, &document_with_a_blur(1.0))
        .expect("imported");

    assert_eq!(
        fs::read(fixture.stored_file(id)).expect("stored"),
        fs::read(&capture).expect("source")
    );
    assert_eq!(
        fixture
            .library
            .annotation_document(id)
            .expect("q")
            .expect("some"),
        document_with_a_blur(1.0)
    );
    assert_eq!(fixture.files_on_disk().len(), 1);
    assert_eq!(fixture.problems(), 0);
}

#[test]
fn a_new_capture_goes_into_the_open_collection_and_a_known_one_stays_where_it_is() {
    let mut fixture = Fixture::new();
    let open = fixture
        .library
        .create_collection("Notes", None)
        .expect("created");
    let known = fixture.import("a.png", 1);
    let capture = fixture.png("capture.png", 7);
    let again = fixture.png("b.png", 1);
    let document = document_with_a_blur(1.0);

    let id = fixture
        .library
        .import_with_annotations_and(&capture, &document, &[], Some(open))
        .expect("imported");
    let refused = fixture
        .library
        .import_with_annotations_and(&again, &document, &[], Some(open));

    assert!(matches!(refused, Err(AnnotatedError::AlreadyPresent(found)) if found == known));
    let held = fixture
        .library
        .collections_held_by(&[id, known])
        .expect("read");
    assert_eq!(held.get(&id), Some(&vec![open]));
    assert!(held.get(&known).is_none_or(Vec::is_empty));
}

#[test]
fn a_capture_is_kept_even_when_its_collection_is_gone() {
    let mut fixture = Fixture::new();
    let gone = fixture
        .library
        .create_collection("Notes", None)
        .expect("created");
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Trash { id: gone })
        .expect("trashed");
    let capture = fixture.png("capture.png", 7);

    fixture
        .library
        .import_with_annotations_and(&capture, &document_with_a_blur(1.0), &[], Some(gone))
        .expect("imported");

    assert_eq!(fixture.asset_count(), 1);
}

#[test]
fn an_image_already_in_the_library_is_refused_and_names_the_existing_resource() {
    let mut fixture = Fixture::new();
    let existing = fixture.import("a.png", 1);
    let again = fixture.png("b.png", 1);

    assert!(matches!(
        fixture
            .library
            .import_with_annotations(&again, &document_with_a_blur(1.0)),
        Err(AnnotatedError::AlreadyPresent(id)) if id == existing
    ));
    assert!(fixture.library.annotations(existing).expect("q").is_none());
    assert_eq!(fixture.asset_count(), 1);
}

#[test]
fn a_capture_whose_annotations_cannot_be_saved_is_not_left_in_the_library() {
    let mut fixture = Fixture::new();
    let capture = fixture.png("capture.png", 3);
    let connection = Connection::open(fixture.library.root().join("library.db")).expect("opens");
    connection
        .execute_batch(
            "CREATE TRIGGER refuse_annotations BEFORE INSERT ON asset_annotations
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .expect("trigger");

    let refused = fixture
        .library
        .import_with_annotations(&capture, &document_with_a_blur(1.0));

    assert!(refused.is_err());
    assert_eq!(fixture.asset_count(), 0);
    assert!(fixture.files_on_disk().is_empty());
    connection
        .execute_batch("DROP TRIGGER refuse_annotations")
        .expect("trigger dropped");
    drop(connection);
    fixture
        .library
        .import_with_annotations(&capture, &document_with_a_blur(1.0))
        .expect("a second try is accepted");
    assert_eq!(fixture.asset_count(), 1);
}

#[test]
fn a_capture_never_enters_the_library_before_its_masks() {
    let mut fixture = Fixture::new();
    let capture = fixture.png("capture.png", 3);
    let connection = Connection::open(fixture.library.root().join("library.db")).expect("opens");
    connection
        .execute_batch(
            "CREATE TRIGGER stop_before_the_masks BEFORE INSERT ON asset_annotations
             BEGIN SELECT RAISE(ABORT, 'stopped'); END;
             CREATE TRIGGER nothing_after_the_stop BEFORE DELETE ON assets
             BEGIN SELECT RAISE(ABORT, 'stopped'); END;",
        )
        .expect("triggers");
    drop(connection);

    let stopped = fixture
        .library
        .import_with_annotations(&capture, &document_with_a_blur(1.0));

    assert!(stopped.is_err());
    assert_eq!(fixture.asset_count(), 0, "the image is there without them");
    assert!(fixture.files_on_disk().is_empty());
}

#[test]
fn a_document_that_cannot_be_written_is_refused_without_a_trace() {
    let mut fixture = Fixture::new();
    let capture = fixture.png("capture.png", 1);
    let broken =
        AnnotationDocument::new(None, vec![AnnotationObject::new(1, blur_shape(f32::NAN))]);

    assert!(matches!(
        fixture.library.import_with_annotations(&capture, &broken),
        Err(AnnotatedError::Document(_))
    ));
    assert_eq!(fixture.asset_count(), 0);
    assert!(fixture.files_on_disk().is_empty());

    let id = fixture.import("photo.png", 2);
    assert!(matches!(
        fixture.library.save_annotations(id, &broken),
        Err(AnnotatedError::Document(_))
    ));
    assert!(fixture.library.annotations(id).expect("q").is_none());
}

#[test]
fn trashing_and_restoring_keeps_the_annotations_and_deleting_for_good_removes_them() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");
    for trashed in [true, false] {
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed,
            })
            .expect("moved");
        assert!(fixture.library.annotations(id).expect("q").is_some());
    }
    fixture
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![id],
            trashed: true,
        })
        .expect("trashed");
    assert_eq!(fixture.library.empty_trash().expect("emptied").removed, 1);

    assert!(fixture.files_on_disk().is_empty());
    let rows: i64 = fixture
        .database()
        .query_row("SELECT count(*) FROM asset_annotations", [], |row| {
            row.get(0)
        })
        .expect("counted");
    assert_eq!(rows, 0);
}

#[test]
fn a_library_reopened_still_has_its_annotations() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(4.0))
        .expect("saved");
    let root = fixture.library.root().to_path_buf();
    let spare = tempfile::tempdir().expect("spare folder");
    let parked = Library::create(spare.path(), "Parking").expect("parking library");
    drop(std::mem::replace(&mut fixture.library, parked));

    let reopened = Library::open(&root).expect("reopened");

    assert_eq!(
        reopened.annotation_document(id).expect("q").expect("some"),
        document_with_a_blur(4.0)
    );
}

#[test]
fn an_unknown_tool_survives_a_trip_through_the_library() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    let document = AnnotationDocument::from_json(
        r#"{"version":1,"objects":[{"id":1,"kind":"lasso","points":[[1,2]]}],"frame":{"margin":3}}"#,
    )
    .expect("read");

    fixture
        .library
        .save_annotations(id, &document)
        .expect("saved");

    assert_eq!(
        fixture
            .library
            .annotation_document(id)
            .expect("q")
            .expect("some"),
        document
    );
}

#[test]
fn a_document_written_by_a_newer_version_is_reported_but_the_image_stays_usable() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");
    fixture
        .database()
        .execute(
            "UPDATE asset_annotations SET document = '{\"version\":9,\"objects\":[]}'",
            [],
        )
        .expect("document replaced");

    assert!(matches!(
        fixture.library.annotation_document(id),
        Err(AnnotatedError::Document(DocumentError::TooNew {
            found: 9,
            ..
        }))
    ));
    assert!(fixture.library.annotations(id).expect("q").is_some());
    assert!(fixture.stored_file(id).is_file());
}

#[test]
fn the_render_key_follows_the_image_and_the_document_and_nothing_else() {
    let mut fixture = Fixture::new();
    let first = fixture.import("a.png", 1);
    let second = fixture.import("b.png", 2);
    assert_eq!(
        fixture
            .library
            .annotation_render(first)
            .expect("q")
            .map(|render| render.key),
        None
    );
    for id in [first, second] {
        fixture
            .library
            .save_annotations(id, &document_with_a_blur(1.0))
            .expect("saved");
    }
    let key = fixture
        .library
        .annotation_render(first)
        .expect("q")
        .expect("render")
        .key;
    assert_ne!(
        fixture
            .library
            .annotation_render(second)
            .expect("q")
            .expect("render")
            .key,
        key,
        "two images with the same document do not share a rendering"
    );
    fixture
        .library
        .save_annotations(first, &document_with_a_blur(1.0))
        .expect("saved again");
    assert_eq!(
        fixture
            .library
            .annotation_render(first)
            .expect("q")
            .map(|render| render.key),
        Some(key.clone()),
        "saving the same document again changes nothing"
    );
    fixture
        .library
        .save_annotations(first, &document_with_a_blur(2.0))
        .expect("changed");
    let changed = fixture
        .library
        .annotation_render(first)
        .expect("q")
        .expect("render")
        .key;
    assert_ne!(changed, key);
    let mut hidden = document_with_a_blur(2.0);
    hidden.objects[0].state.hidden = true;
    fixture
        .library
        .save_annotations(first, &hidden)
        .expect("hidden");
    assert_ne!(
        fixture
            .library
            .annotation_render(first)
            .expect("q")
            .expect("render")
            .key,
        changed,
        "hiding a layer changes the picture"
    );
}

#[test]
fn thousands_of_annotated_resources_are_listed_with_their_renderings_quickly() {
    let mut fixture = Fixture::new();
    let template = fixture.import("template.png", 1);
    let document = document_with_a_blur(1.0)
        .to_json()
        .expect("serializable")
        .replace('}', &format!(",\"padding\":\"{}\"}}", "x".repeat(2_000)));
    let connection = fixture.database();
    let columns: Vec<String> = connection
        .prepare("SELECT name FROM pragma_table_info('assets')")
        .expect("prepared")
        .query_map([], |row| row.get(0))
        .expect("queried")
        .collect::<Result<_, _>>()
        .expect("columns");
    let copies = 4_000;
    let transaction = connection.unchecked_transaction().expect("transaction");
    for number in 0..copies {
        let id = format!("00000000-0000-7000-8000-{number:012}");
        let select: Vec<String> = columns
            .iter()
            .map(|column| match column.as_str() {
                "id" | "content_hash" => "?1".to_owned(),
                "stored_path" => "?2".to_owned(),
                other => other.to_owned(),
            })
            .collect();
        transaction
            .execute(
                &format!(
                    "INSERT INTO assets ({}) SELECT {} FROM assets WHERE id = ?3",
                    columns.join(", "),
                    select.join(", ")
                ),
                rusqlite::params![id, format!("files/00/{id}/copy.png"), template],
            )
            .expect("copied row");
        transaction
            .execute(
                "INSERT INTO asset_annotations (asset_id, document, updated_at_unix_ms)
                 VALUES (?1, ?2, 1)",
                rusqlite::params![id, document],
            )
            .expect("annotations");
    }
    transaction.commit().expect("committed");
    drop(connection);

    let started = std::time::Instant::now();
    let renders = fixture.library.annotation_renders().expect("listed");
    let elapsed = started.elapsed();
    eprintln!("RENDERS_TIMING {elapsed:?}");

    assert_eq!(renders.len(), copies);
    assert!(
        elapsed < std::time::Duration::from_secs(3),
        "{copies} documents took {elapsed:?}"
    );
    let keys: std::collections::HashSet<_> =
        renders.values().map(|render| render.key.clone()).collect();
    assert_eq!(keys.len(), copies, "every image has its own rendering");
}

#[test]
fn a_rendering_of_another_version_of_the_drawing_is_forgotten_when_the_library_is_opened() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png", 1);
    fixture
        .library
        .save_annotations(id, &document_with_a_blur(1.0))
        .expect("saved");
    let render = fixture
        .library
        .annotation_render(id)
        .expect("q")
        .expect("render");
    let folder = render.file.parent().expect("folder").to_owned();
    fs::create_dir_all(&folder).expect("folder");
    let current = render.file.clone();
    let stale = folder.join(format!("{}-{}.png", id, "0".repeat(render.key.len())));
    fs::write(&current, b"current").expect("written");
    fs::write(&stale, b"stale").expect("written");
    let root = fixture.library.root().to_owned();
    drop(fixture.library);
    let reopened = Library::open(&root).expect("reopened");
    assert!(
        current.is_file(),
        "the rendering of the current drawing stays"
    );
    assert!(!stale.exists(), "the rendering of an older drawing goes");
    drop(reopened);
}
