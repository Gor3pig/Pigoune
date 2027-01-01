use std::path::{Path, PathBuf};

use pigoune_core::{
    AssetFilter, AssetId, AssetView, Beside, CURRENT_FORMAT_VERSION, CollectionCommand,
    CollectionId, DATABASE_FILE_NAME, ImportOutcome, Library, placed_beside,
};
use rusqlite::Connection;
use tempfile::TempDir;

const UNKNOWN: &str = "00000000-0000-7000-8000-000000000001";

struct Fixture {
    workspace: TempDir,
    library: Library,
    album: CollectionId,
    assets: Vec<AssetId>,
}

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn import(library: &mut Library, name: &str, collection: CollectionId) -> AssetId {
    match library
        .import_file(&sample(name), Some(collection))
        .expect("imported")
    {
        ImportOutcome::Imported(id) => id,
        other => panic!("unexpected outcome {other:?}"),
    }
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("workspace");
        let mut library = Library::create(workspace.path(), "Essai").expect("library");
        let album = library.create_collection("Album", None).expect("album");
        let assets = ["red-dot.png", "blue-photo.jpg", "green-square.webp"]
            .map(|name| import(&mut library, name, album))
            .to_vec();
        Self {
            workspace,
            library,
            album,
            assets,
        }
    }

    fn order(&self) -> Option<Vec<AssetId>> {
        self.library.hand_order(self.album).expect("read")
    }

    fn arrange(&mut self, order: Vec<AssetId>) {
        self.library
            .apply_collection_command(&CollectionCommand::ArrangeAssets {
                collection: self.album,
                order,
            })
            .expect("arranged");
    }
}

#[test]
fn a_collection_remembers_the_order_given_by_hand() {
    let mut fixture = Fixture::new();
    let assets = fixture.assets.clone();
    assert_eq!(fixture.order(), None);

    fixture
        .library
        .start_hand_order(fixture.album, &assets)
        .expect("started");
    assert_eq!(fixture.order(), Some(assets.clone()));
    assert!(
        fixture.library.latest_change().is_some(),
        "the collection was created before"
    );
    let before = fixture.library.latest_change();

    let moved = placed_beside(&assets, &[assets[2]], Beside::Before(assets[0]));
    fixture.arrange(moved.clone());
    assert_eq!(fixture.order(), Some(moved.clone()));
    assert_ne!(fixture.library.latest_change(), before);

    fixture.library.undo().expect("undone");
    assert_eq!(fixture.order(), Some(assets));
    fixture.library.redo().expect("redone");
    assert_eq!(fixture.order(), Some(moved.clone()));

    fixture
        .library
        .stop_hand_order(fixture.album)
        .expect("stopped");
    assert_eq!(fixture.order(), None);
    fixture
        .library
        .start_hand_order(fixture.album, &[])
        .expect("started again");
    assert_eq!(fixture.order(), Some(moved), "the order was kept aside");
}

#[test]
fn the_order_survives_closing_the_library_and_the_trash() {
    let mut fixture = Fixture::new();
    let order = vec![fixture.assets[1], fixture.assets[2], fixture.assets[0]];
    fixture
        .library
        .start_hand_order(fixture.album, &order)
        .expect("started");
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Trash { id: fixture.album })
        .expect("trashed");
    fixture.library.undo().expect("undone");
    let root = fixture.library.root().to_path_buf();
    drop(fixture.library);

    let library = Library::open(&root).expect("opened");

    assert_eq!(
        library.hand_order(fixture.album).expect("read"),
        Some(order)
    );
    drop(fixture.workspace);
}

#[test]
fn an_unknown_asset_or_collection_is_never_recorded() {
    let mut fixture = Fixture::new();
    let assets = fixture.assets.clone();
    fixture
        .library
        .start_hand_order(fixture.album, &assets)
        .expect("started");
    let mut order = assets.clone();
    order.insert(0, AssetId::parse(UNKNOWN).expect("an id"));
    fixture.arrange(order);
    assert_eq!(fixture.order(), Some(assets));

    let nowhere = CollectionId::parse(UNKNOWN).expect("an id");
    assert!(fixture.library.start_hand_order(nowhere, &[]).is_err());
    assert_eq!(fixture.library.hand_order(nowhere).expect("read"), None);
}

#[test]
fn a_format_18_library_gains_orders_and_criteria_and_keeps_everything_else() {
    let mut fixture = Fixture::new();
    let dots = fixture
        .library
        .create_smart_collection("Dots", &AssetFilter::text("dot"))
        .expect("saved");
    let root = fixture.library.root().to_path_buf();
    let assets = fixture.assets.clone();
    let album = fixture.album;
    drop(fixture.library);
    {
        let connection = Connection::open(root.join(DATABASE_FILE_NAME)).expect("database");
        connection
            .execute_batch(
                "DROP TABLE collection_orders;
                 ALTER TABLE collections DROP COLUMN hand_ordered;
                 ALTER TABLE smart_collections DROP COLUMN criteria;
                 PRAGMA user_version = 18;",
            )
            .expect("back to format 18");
    }

    let mut library = Library::open(&root).expect("the old library opens");

    assert_eq!(
        library.format_version().expect("version"),
        CURRENT_FORMAT_VERSION
    );
    assert_eq!(library.hand_order(album).expect("read"), None);
    let inside = library
        .visible_assets_in(AssetView::Collection(album))
        .expect("read");
    assert_eq!(inside.len(), 3);
    let found = library
        .visible_assets_in(AssetView::Smart(dots))
        .expect("read");
    assert_eq!(found.len(), 1);
    library.start_hand_order(album, &assets).expect("started");
    assert_eq!(library.hand_order(album).expect("read"), Some(assets));
}
