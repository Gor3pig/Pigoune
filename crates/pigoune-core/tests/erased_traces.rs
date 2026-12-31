use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pigoune_core::annotations::{
    AnnotationDocument, EditSession, Geometry, Options, Point, Shape, TEXT,
};
use pigoune_core::{AssetCommand, AssetId, ImportOutcome, Library, TextField, wait_for_deletions};
use tempfile::TempDir;

const NAME: &str = "unmistakable-name";
const NOTE: &str = "unmistakable note";
const TYPED: &str = "unmistakable annotation";

struct Fixture {
    _workspace: TempDir,
    library: Library,
    erased: AssetId,
}

fn import(library: &mut Library, folder: &Path, name: &str) -> AssetId {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png");
    let mut content = fs::read(sample).expect("read");
    content.extend(name.bytes());
    let source = folder.join(format!("{name}.png"));
    fs::write(&source, content).expect("written");
    match library.import_file(&source, None).expect("imported") {
        ImportOutcome::Imported(id) => id,
        other => panic!("a new image, not {other:?}"),
    }
}

fn annotated_with(text: &str) -> AnnotationDocument {
    let mut session = EditSession::new(AnnotationDocument::default());
    let place = Geometry::Anchor(Point { x: 1.0, y: 1.0 });
    let shape = Shape::new("text", place, Options::defaults(TEXT.options));
    session.add(shape.with_option("content", text.into()));
    session.document().clone()
}

fn write_about(library: &mut Library, asset: AssetId, note: &str, text: &str) {
    library
        .apply_asset_command(&AssetCommand::SetText {
            asset,
            field: TextField::Note,
            value: note.to_owned(),
        })
        .expect("a note");
    library
        .save_annotations(asset, &annotated_with(text))
        .expect("annotated");
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library");
        let erased = import(&mut library, workspace.path(), NAME);
        write_about(&mut library, erased, NOTE, TYPED);
        for number in 0..40 {
            let kept = import(&mut library, workspace.path(), &format!("kept-{number}"));
            write_about(&mut library, kept, "a note", "a text");
        }
        assert_eq!(traces_in(library.root()).len(), 4);
        Self {
            _workspace: workspace,
            library,
            erased,
        }
    }

    fn empty_the_trash(&mut self) {
        self.library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![self.erased],
                trashed: true,
            })
            .expect("trashed");
        self.library.empty_trash().expect("emptied");
        wait_for_deletions(Duration::from_secs(10));
    }
}

fn files_under(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).expect("a folder").flatten();
    entries
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

fn traces_in(root: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut found = Vec::new();
    for path in files_under(root) {
        let content = fs::read(&path).expect("read");
        for words in [NAME, NOTE, TYPED] {
            if content
                .windows(words.len())
                .any(|part| part == words.as_bytes())
            {
                found.push((path.clone(), words));
            }
        }
    }
    found
}

fn annotated(library: &Library) -> Vec<(AssetId, AnnotationDocument)> {
    let assets = library.visible_assets().expect("assets");
    let document_of = |id| {
        library
            .annotation_document(id)
            .expect("read")
            .expect("kept")
    };
    assets
        .iter()
        .map(|asset| (asset.id, document_of(asset.id)))
        .collect()
}

#[test]
fn an_emptied_trash_leaves_no_trace_in_the_library() {
    let mut fixture = Fixture::new();
    let everything = annotated(&fixture.library);
    fixture.empty_the_trash();
    assert_eq!(traces_in(fixture.library.root()), []);
    let kept = annotated(&fixture.library);
    assert_eq!(kept.len(), 40);
    assert!(kept.iter().all(|asset| everything.contains(asset)));
}

fn make_the_deletion_old(root: &Path) {
    let connection = rusqlite::Connection::open(root.join("library.db")).expect("opened");
    connection
        .execute(
            "UPDATE assets SET added_at_unix_ms = 1, trashed_at_unix_ms = 2
             WHERE trashed_at_unix_ms IS NOT NULL",
            [],
        )
        .expect("an old deletion");
}

#[test]
fn an_expired_trash_leaves_no_trace_in_the_library() {
    let mut fixture = Fixture::new();
    fixture
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![fixture.erased],
            trashed: true,
        })
        .expect("trashed");
    make_the_deletion_old(fixture.library.root());
    let emptied = fixture.library.empty_expired_trash().expect("emptied");
    assert_eq!(emptied.removed, 1);
    wait_for_deletions(Duration::from_secs(10));
    assert_eq!(traces_in(fixture.library.root()), []);
}

fn with_what_an_older_version_left() -> Fixture {
    let mut fixture = Fixture::new();
    let root = fixture.library.root().to_path_buf();
    drop(fixture.library);
    let connection = rusqlite::Connection::open(root.join("library.db")).expect("opened");
    connection
        .execute_batch("PRAGMA secure_delete = OFF; PRAGMA foreign_keys = ON;")
        .expect("as before");
    connection
        .execute("DELETE FROM assets WHERE id = ?1", [fixture.erased])
        .expect("deleted as before");
    drop(connection);
    fs::remove_dir_all(root.join("files")).expect("only the database matters");
    assert!(
        !traces_in(&root).is_empty(),
        "the older version leaves traces"
    );
    fixture.library = Library::open(&root).expect("opened");
    fixture.erased = fixture.library.visible_assets().expect("assets")[0].id;
    fixture
}

#[test]
fn emptying_the_trash_cleans_what_an_older_version_left_behind() {
    let mut fixture = with_what_an_older_version_left();
    fixture.empty_the_trash();
    assert_eq!(traces_in(fixture.library.root()), []);
}

#[test]
fn an_expired_trash_cleans_what_an_older_version_left_behind() {
    let mut fixture = with_what_an_older_version_left();
    fixture
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![fixture.erased],
            trashed: true,
        })
        .expect("trashed");
    make_the_deletion_old(fixture.library.root());
    let emptied = fixture.library.empty_expired_trash().expect("emptied");
    assert_eq!(emptied.removed, 1);
    wait_for_deletions(Duration::from_secs(10));
    assert_eq!(traces_in(fixture.library.root()), []);
}
