use std::path::{Path, PathBuf};

use pigoune_core::{AssetId, AssetRelations, ImportOutcome, Library, TagCommand};
use tempfile::TempDir;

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

    fn import(&mut self, name: &str, collection: Option<pigoune_core::CollectionId>) -> AssetId {
        match self
            .library
            .import_file(&fixture(name), collection)
            .expect("import succeeds")
        {
            ImportOutcome::Imported(id) => id,
            outcome => panic!("unexpected outcome {outcome:?}"),
        }
    }

    fn tag(&mut self, assets: &[AssetId], name: &str) {
        self.library
            .apply_tag_command(&TagCommand::Add {
                assets: assets.to_vec(),
                name: name.to_owned(),
            })
            .expect("tag is added");
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn an_asset_without_tags_or_collections_is_answered_with_nothing() {
    let mut fixture = Fixture::new();
    let bare = fixture.import("blue-photo.jpg", None);
    let relations = fixture.library.relations_of(&[bare]).expect("relations");
    assert_eq!(relations.get(&bare), Some(&AssetRelations::default()));
}

#[test]
fn tags_come_as_full_paths_sorted_without_regard_to_case() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("blue-photo.jpg", None);
    fixture.tag(&[asset], "Work/Projects/Beta");
    fixture.tag(&[asset], "animals");
    fixture.tag(&[asset], "Work/Clients");
    let relations = fixture.library.relations_of(&[asset]).expect("relations");
    let paths: Vec<Vec<String>> = relations[&asset].tags.clone();
    assert_eq!(
        paths,
        vec![
            vec!["animals".to_owned()],
            vec!["Work".to_owned(), "Clients".to_owned()],
            vec!["Work".to_owned(), "Projects".to_owned(), "Beta".to_owned()],
        ]
    );
}

#[test]
fn collections_come_by_name_and_trashed_ones_are_left_out() {
    let mut fixture = Fixture::new();
    let kept = fixture
        .library
        .create_collection("Zebra", None)
        .expect("collection");
    let other = fixture
        .library
        .create_collection("apple", None)
        .expect("collection");
    let asset = fixture.import("blue-photo.jpg", Some(kept));
    let second = fixture.import("blinking.png", Some(other));
    fixture
        .library
        .apply_collection_command(&pigoune_core::CollectionCommand::Trash { id: other })
        .expect("deleted");
    let relations = fixture
        .library
        .relations_of(&[asset, second])
        .expect("relations");
    assert_eq!(relations[&asset].collections, vec!["Zebra".to_owned()]);
    assert!(relations[&second].collections.is_empty());
}

#[test]
fn many_assets_are_answered_together_and_each_gets_its_own_answer() {
    let mut fixture = Fixture::new();
    let first = fixture.import("blue-photo.jpg", None);
    let second = fixture.import("blinking.png", None);
    fixture.tag(&[first], "One");
    fixture.tag(&[first, second], "Both");
    let relations = fixture
        .library
        .relations_of(&[first, second, first])
        .expect("relations");
    assert_eq!(relations.len(), 2);
    assert_eq!(relations[&first].tags.len(), 2);
    assert_eq!(relations[&second].tags, vec![vec!["Both".to_owned()]]);
}

#[test]
fn asking_for_nothing_answers_nothing() {
    let fixture = Fixture::new();
    assert!(
        fixture
            .library
            .relations_of(&[])
            .expect("relations")
            .is_empty()
    );
}
