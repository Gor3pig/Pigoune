use std::path::{Path, PathBuf};

use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Geometry, Options, Point, Shape, TEXT, Value,
};
use pigoune_core::{
    AssetCommand, AssetFilter, AssetId, AssetView, ImportOutcome, Library, RgbaImage, visual_detail,
};
use tempfile::TempDir;

const RECIPE: &str = "tesseract|fra+eng|1";

struct Fixture {
    _workspace: TempDir,
    library: Library,
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library is created");
        Self {
            _workspace: workspace,
            library,
        }
    }

    fn import(&mut self, name: &str) -> AssetId {
        match self
            .library
            .import_file(&fixture(name), None)
            .expect("import succeeds")
        {
            ImportOutcome::Imported(id) => id,
            outcome => panic!("unexpected outcome {outcome:?}"),
        }
    }

    fn record(&mut self, asset: AssetId, text: &str) {
        self.library
            .record_image_texts(RECIPE, &[(asset, text.to_owned())])
            .expect("text is recorded");
    }

    fn found(&mut self, query: &str, image_text: bool) -> Vec<AssetId> {
        self.library.set_image_text_search(image_text);
        self.library
            .find_assets_in(AssetView::All, &AssetFilter::text(query))
            .expect("search succeeds")
            .into_iter()
            .map(|asset| asset.id)
            .collect()
    }

    fn waiting(&self) -> Vec<AssetId> {
        self.library
            .assets_awaiting_image_text(RECIPE, 100)
            .expect("waiting list")
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn text_found_in_an_image_finds_that_image_only_when_asked() {
    let mut fixture = Fixture::new();
    let sign = fixture.import("blue-photo.jpg");
    fixture.import("dark-circle.svg");
    fixture.record(sign, "Sortie de secours\nÉtage 2");

    assert_eq!(fixture.found("secours", true), vec![sign]);
    assert_eq!(fixture.found("etage", true), vec![sign]);
    assert!(fixture.found("secours", false).is_empty());
}

#[test]
fn every_word_of_a_group_may_come_from_the_name_or_from_the_image() {
    let mut fixture = Fixture::new();
    let photo = fixture.import("blue-photo.jpg");
    fixture.record(photo, "panneau secours");

    assert_eq!(fixture.found("blue-photo secours", true), vec![photo]);
    assert!(fixture.found("blue-photo absent", true).is_empty());
}

#[test]
fn a_new_image_waits_until_its_text_is_recorded() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    assert_eq!(fixture.waiting(), vec![asset]);
    assert_eq!(
        fixture
            .library
            .count_awaiting_image_text(RECIPE)
            .expect("count"),
        (1, 1)
    );

    fixture.record(asset, "");
    assert!(fixture.waiting().is_empty());
    assert_eq!(
        fixture
            .library
            .count_awaiting_image_text(RECIPE)
            .expect("count"),
        (0, 1)
    );
}

#[test]
fn a_changed_recipe_makes_every_image_wait_again() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture.record(asset, "secours");

    let other = "tesseract|fra+eng+deu|1";
    assert_eq!(
        fixture
            .library
            .assets_awaiting_image_text(other, 100)
            .expect("waiting"),
        vec![asset]
    );
    assert_eq!(fixture.found("secours", true), vec![asset]);
}

#[test]
fn new_images_are_read_before_those_with_text_and_those_without() {
    let mut fixture = Fixture::new();
    let with_text = fixture.import("blue-photo.jpg");
    let never_read = fixture.import("dark-circle.svg");
    let without_text = fixture.import("red-dot.png");
    fixture.record(with_text, "secours");
    fixture.record(without_text, "");

    let waiting = fixture
        .library
        .assets_awaiting_image_text("tesseract|fra+eng|2", 100)
        .expect("waiting");

    assert_eq!(waiting, vec![never_read, with_text, without_text]);
}

#[test]
fn texts_to_read_again_stay_searchable_until_they_are_replaced() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture.record(asset, "secours");
    assert_eq!(fixture.found("secours", true), vec![asset]);

    fixture
        .library
        .read_image_texts_again()
        .expect("the texts are marked");

    assert_eq!(fixture.waiting(), vec![asset]);
    assert_eq!(fixture.found("secours", true), vec![asset]);
    assert_eq!(
        fixture.library.image_text(asset).expect("the text"),
        Some("secours".to_owned())
    );

    fixture.record(asset, "sortie");

    assert!(fixture.waiting().is_empty());
    assert!(fixture.found("secours", true).is_empty());
    assert_eq!(fixture.found("sortie", true), vec![asset]);
}

fn details_file(library: &Library) -> Vec<u8> {
    std::fs::read(library.root().join("cache/visual-details.db")).expect("the file of the details")
}

fn holds(file: &[u8], text: &str) -> bool {
    file.windows(text.len()).any(|part| part == text.as_bytes())
}

#[test]
fn erased_texts_leave_no_trace_and_the_images_wait_again() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    let detail = RgbaImage::new(16, 16, vec![120; 16 * 16 * 4])
        .and_then(|image| visual_detail(&image))
        .expect("a detail");
    fixture
        .library
        .record_visual_details_batch(&[(asset, Some(detail))])
        .expect("the detail is recorded");
    let long_text = format!("confidentiel {}", "secours ".repeat(2_000));
    fixture.record(asset, &long_text);
    assert_eq!(fixture.found("confidentiel", true), vec![asset]);
    assert!(fixture.library.has_image_texts().expect("the texts"));
    let before = details_file(&fixture.library);
    assert!(holds(&before, "confidentiel"));

    fixture
        .library
        .erase_image_texts()
        .expect("the texts are erased");

    let after = details_file(&fixture.library);
    assert!(!holds(&after, "confidentiel") && !holds(&after, "secours"));
    assert!(after.len() < before.len());
    assert!(!fixture.library.has_image_texts().expect("the texts"));
    assert!(fixture.found("confidentiel", true).is_empty());
    assert_eq!(fixture.waiting(), vec![asset]);
    assert_eq!(fixture.library.image_text(asset).expect("no text"), None);
    assert!(holds(&after, &asset.to_string()), "the detail was lost");

    fixture.record(asset, "sortie");
    assert_eq!(fixture.found("sortie", true), vec![asset]);
}

#[test]
fn trashed_images_are_not_waiting_and_deleted_ones_lose_their_text() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture.record(asset, "secours");
    fixture
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![asset],
            trashed: true,
        })
        .expect("trashed");
    assert!(fixture.waiting().is_empty());
    fixture.library.empty_trash().expect("emptied");

    assert!(fixture.found("secours", true).is_empty());
    assert_eq!(
        fixture
            .library
            .count_awaiting_image_text(RECIPE)
            .expect("count"),
        (0, 0)
    );
}

#[test]
fn the_text_is_shown_as_it_was_read_and_only_when_there_is_some() {
    let mut fixture = Fixture::new();
    let sign = fixture.import("blue-photo.jpg");
    let plain = fixture.import("dark-circle.svg");
    assert_eq!(fixture.library.image_text(sign).expect("read"), None);
    fixture.record(sign, "Sortie de secours\nÉtage 2");
    fixture.record(plain, "  ");

    assert_eq!(
        fixture.library.image_text(sign).expect("read").as_deref(),
        Some("Sortie de secours\nÉtage 2")
    );
    assert_eq!(fixture.library.image_text(plain).expect("read"), None);
}

#[test]
fn a_library_with_the_first_version_of_the_table_still_opens() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    let root = fixture.library.root().to_path_buf();
    drop(fixture.library);
    let details = rusqlite::Connection::open(root.join("cache/visual-details.db")).expect("opens");
    details
        .execute_batch(
            "DROP TABLE image_texts;
             CREATE TABLE asset_texts (asset_id TEXT PRIMARY KEY NOT NULL, recipe TEXT NOT NULL,
                 content_hash TEXT NOT NULL, text TEXT NOT NULL);
             INSERT INTO asset_texts VALUES ('x', 'y', 'z', 'old');",
        )
        .expect("the old table is made");
    drop(details);

    fixture.library = Library::open(&root).expect("reopens");
    fixture.record(asset, "secours");

    assert_eq!(fixture.found("secours", true), vec![asset]);
}

#[test]
fn the_analysis_backlog_counts_images_waiting_for_their_text() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture
        .library
        .record_colors(asset, &[])
        .expect("colors are recorded");
    fixture
        .library
        .record_visual_analysis_batch(&[(asset, None)])
        .expect("hash is recorded");
    assert_eq!(fixture.library.analysis_backlog().expect("backlog"), (0, 1));
    assert_eq!(
        fixture
            .library
            .analysis_backlog_with_text(RECIPE)
            .expect("backlog with text"),
        (1, 1)
    );

    fixture.record(asset, "secours");

    assert_eq!(
        fixture
            .library
            .analysis_backlog_with_text(RECIPE)
            .expect("backlog with text"),
        (0, 1)
    );
}

fn note(text: &str) -> AnnotationDocument {
    let shape = Shape::new(
        "text",
        Geometry::Anchor(Point { x: 1.0, y: 1.0 }),
        Options::defaults(TEXT.options),
    )
    .with_option("content", Value::from(text));
    AnnotationDocument::new(None, vec![AnnotationObject::new(1, shape)])
}

#[test]
fn an_image_waits_again_each_time_its_annotations_change() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture.record(asset, "secours");

    for document in [
        note("lundi"),
        note("mardi"),
        AnnotationDocument::new(None, Vec::new()),
    ] {
        fixture
            .library
            .save_annotations(asset, &document)
            .expect("the annotations are saved");
        assert_eq!(fixture.waiting(), vec![asset]);
        assert!(fixture.found("secours", true).is_empty());
        fixture.record(asset, "secours");
        assert!(fixture.waiting().is_empty());
        assert_eq!(
            fixture
                .library
                .analysis_backlog_with_text(RECIPE)
                .expect("the backlog"),
            (1, 1)
        );
        assert_eq!(
            fixture
                .library
                .count_awaiting_image_text(RECIPE)
                .expect("the count"),
            (0, 1)
        );
    }
}

#[test]
fn only_the_annotated_images_read_by_an_earlier_version_are_read_again() {
    let mut fixture = Fixture::new();
    let annotated = fixture.import("blue-photo.jpg");
    let plain = fixture.import("red-dot.png");
    fixture
        .library
        .save_annotations(annotated, &note("lundi"))
        .expect("the annotations are saved");
    fixture.record(annotated, "secours");
    fixture.record(plain, "secours");
    let details = fixture.library.root().join("cache/visual-details.db");
    rusqlite::Connection::open(details)
        .and_then(|details| details.execute("UPDATE image_texts SET recipe = ?1", [RECIPE]))
        .expect("the recipes of the earlier version are back");

    assert_eq!(fixture.waiting(), vec![annotated]);
}

#[test]
fn a_text_read_from_other_annotations_is_never_found() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg");
    fixture
        .library
        .save_annotations(asset, &note("lundi"))
        .expect("the annotations are saved");
    fixture.record(asset, "secret");
    assert_eq!(fixture.found("secret", true), vec![asset]);
    fixture
        .library
        .read_image_texts_again()
        .expect("the texts wait again");
    assert_eq!(fixture.found("secret", true), vec![asset]);

    let root = fixture.library.root().to_path_buf();
    let Fixture {
        _workspace: workspace,
        library,
    } = fixture;
    drop(library);
    rusqlite::Connection::open(root.join("library.db"))
        .and_then(|library| {
            library.execute(
                "UPDATE asset_annotations SET updated_at_unix_ms = updated_at_unix_ms + 5",
                [],
            )
        })
        .expect("another version saves the annotations");
    let library = Library::open(&root).expect("the library opens");
    let mut fixture = Fixture {
        _workspace: workspace,
        library,
    };

    assert!(fixture.found("secret", true).is_empty());
    assert_eq!(fixture.library.image_text(asset).expect("the text"), None);
    assert_eq!(fixture.waiting(), vec![asset]);
}

#[test]
fn a_text_read_under_the_rules_of_an_earlier_version_is_never_found() {
    let mut fixture = Fixture::new();
    let annotated = fixture.import("blue-photo.jpg");
    let plain = fixture.import("red-dot.png");
    fixture
        .library
        .save_annotations(annotated, &note("lundi"))
        .expect("the annotations are saved");
    fixture.record(annotated, "secret");
    fixture.record(plain, "secret");
    let root = fixture.library.root().to_path_buf();
    let saved_at: i64 = rusqlite::Connection::open(root.join("library.db"))
        .and_then(|library| {
            library.query_row(
                "SELECT updated_at_unix_ms FROM asset_annotations",
                [],
                |row| row.get(0),
            )
        })
        .expect("the date of the annotations");
    let details = root.join("cache/visual-details.db");
    let changed = rusqlite::Connection::open(details)
        .and_then(|details| {
            details.execute(
                "UPDATE image_texts SET recipe = ?1 WHERE instr(recipe, 'typed-text') > 0",
                [format!("{RECIPE}|typed-text@{saved_at}")],
            )
        })
        .expect("the reading of version 4.3.3 is back");
    assert_eq!(changed, 1);
    let Fixture {
        _workspace: workspace,
        library,
    } = fixture;
    drop(library);
    let mut fixture = Fixture {
        _workspace: workspace,
        library: Library::open(&root).expect("the library opens"),
    };

    assert_eq!(fixture.found("secret", true), vec![plain]);
    assert_eq!(fixture.library.image_text(annotated).expect("a text"), None);
    assert_eq!(fixture.waiting(), vec![annotated]);
    fixture.record(annotated, "lundi");
    assert_eq!(fixture.found("lundi", true), vec![annotated]);
    assert!(fixture.waiting().is_empty());
}
