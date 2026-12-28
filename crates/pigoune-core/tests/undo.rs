use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pigoune_core::{
    AssetCommand, AssetId, AssetView, Change, CollectionCommand, CollectionError, CollectionId,
    HISTORY_LIMIT, ImportControl, ImportOutcome, Library, TagCommand, TextField, UndoError,
};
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

    fn collection(&mut self, name: &str) -> CollectionId {
        self.library
            .create_collection(name, None)
            .expect("collection is created")
    }

    fn import(&mut self, name: &str, collection: Option<CollectionId>) -> AssetId {
        match self
            .library
            .import_file(&fixture(name), collection)
            .expect("import succeeds")
        {
            ImportOutcome::Imported(id) => id,
            outcome => panic!("unexpected outcome {outcome:?}"),
        }
    }

    fn apply(&mut self, command: &AssetCommand) {
        self.library
            .apply_asset_command(command)
            .expect("command applies");
    }

    fn undo(&mut self) -> Option<Change> {
        self.library.undo().expect("undo succeeds")
    }

    fn redo(&mut self) -> Option<Change> {
        self.library.redo().expect("redo succeeds")
    }

    fn shown(&self, view: AssetView) -> Vec<AssetId> {
        let mut ids: Vec<AssetId> = self
            .library
            .visible_assets_in(view)
            .expect("assets are listed")
            .into_iter()
            .map(|asset| asset.id)
            .collect();
        ids.sort();
        ids
    }

    fn name_of(&self, asset: AssetId) -> String {
        self.library
            .asset(asset)
            .expect("asset is read")
            .expect("asset exists")
            .display_name
    }

    fn tag_names(&self) -> Vec<String> {
        self.library
            .tags()
            .expect("tags are listed")
            .into_iter()
            .map(|tag| tag.name)
            .collect()
    }
}

fn sample(name: &str) -> PathBuf {
    fixture(name)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn trash(assets: &[AssetId]) -> AssetCommand {
    AssetCommand::SetTrashed {
        assets: assets.to_vec(),
        trashed: true,
    }
}

#[test]
fn a_new_library_has_nothing_to_undo() {
    let mut fixture = Fixture::new();

    assert!(!fixture.library.can_undo());
    assert_eq!(fixture.undo(), None);
}

#[test]
fn undoing_a_trashing_brings_the_resources_back() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));

    let undone = fixture.undo();

    assert_eq!(undone, Some(Change::Asset(trash(&[dot]))));
    assert_eq!(fixture.shown(AssetView::All), vec![dot]);
    assert!(fixture.shown(AssetView::Trash).is_empty());
    assert!(!fixture.library.can_undo());
}

#[test]
fn successive_undos_go_back_from_the_latest_change() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let rename = AssetCommand::Rename {
        asset: dot,
        name: "Point".to_owned(),
    };
    let note = AssetCommand::SetText {
        asset: dot,
        field: TextField::Note,
        value: "Rouge".to_owned(),
    };
    let favorite = AssetCommand::SetFavorite {
        assets: vec![dot],
        favorite: true,
    };
    fixture.apply(&rename);
    fixture.apply(&note);
    fixture.apply(&favorite);

    assert_eq!(fixture.undo(), Some(Change::Asset(favorite)));
    assert_eq!(fixture.undo(), Some(Change::Asset(note)));
    assert_eq!(fixture.undo(), Some(Change::Asset(rename)));

    let asset = fixture
        .library
        .asset(dot)
        .expect("asset is read")
        .expect("asset exists");
    assert_eq!(asset.display_name, "red-dot");
    assert_eq!(asset.note, "");
    assert!(!asset.is_favorite);
    assert!(!fixture.library.can_undo());
}

#[test]
fn a_change_that_changed_nothing_is_not_recorded() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let favorite = AssetCommand::SetFavorite {
        assets: vec![dot],
        favorite: true,
    };
    fixture.apply(&favorite);
    fixture.apply(&favorite);
    fixture.apply(&AssetCommand::Rename {
        asset: dot,
        name: "red-dot".to_owned(),
    });

    assert_eq!(fixture.undo(), Some(Change::Asset(favorite)));
    assert!(!fixture.library.can_undo());
}

#[test]
fn undoing_tags_and_collections_restores_them() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");
    let icons = fixture.collection("Icônes");
    let dot = fixture.import("red-dot.png", Some(logos));
    fixture
        .library
        .apply_tag_command(&TagCommand::Add {
            assets: vec![dot],
            name: "rouge".to_owned(),
        })
        .expect("tag is added");
    fixture
        .library
        .apply_collection_command(&CollectionCommand::MoveAssets {
            from: logos,
            to: icons,
            assets: vec![dot],
        })
        .expect("resource is moved");

    fixture.undo();
    assert_eq!(fixture.shown(AssetView::Collection(logos)), vec![dot]);
    assert!(fixture.shown(AssetView::Collection(icons)).is_empty());

    fixture.undo();
    assert!(fixture.tag_names().is_empty());
}

#[test]
fn undoing_a_collection_deletion_brings_back_its_resources() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");
    let dot = fixture.import("red-dot.png", Some(logos));
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Trash { id: logos })
        .expect("collection is deleted");

    fixture.undo();

    assert!(fixture.library.collection(logos).expect("read").is_some());
    assert_eq!(fixture.shown(AssetView::Collection(logos)), vec![dot]);
    assert!(fixture.shown(AssetView::Trash).is_empty());
}

#[test]
fn emptying_the_trash_forgets_the_history() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));

    fixture.library.empty_trash().expect("trash is emptied");

    assert!(!fixture.library.can_undo());
    assert_eq!(fixture.undo(), None);
}

#[test]
fn the_history_keeps_only_the_latest_changes() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    for index in 0..=HISTORY_LIMIT {
        fixture.apply(&AssetCommand::Rename {
            asset: dot,
            name: format!("Point {index}"),
        });
    }

    let mut undone = 0;
    while fixture.undo().is_some() {
        undone += 1;
    }

    assert_eq!(undone, HISTORY_LIMIT);
    assert_eq!(fixture.name_of(dot), "Point 0");
}

#[test]
fn a_refused_undo_is_forgotten_and_changes_nothing() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&AssetCommand::Rename {
        asset: dot,
        name: "Point".to_owned(),
    });
    let logos = fixture.collection("Logos");
    let square = fixture.import("green-square.webp", Some(logos));

    let refused = fixture.library.undo();

    assert!(matches!(
        refused,
        Err(UndoError::Collection(CollectionError::NotEmpty(name))) if name == "Logos"
    ));
    assert!(fixture.library.collection(logos).expect("read").is_some());
    assert_eq!(fixture.shown(AssetView::Collection(logos)), vec![square]);
    assert!(fixture.undo().is_some());
    assert_eq!(fixture.name_of(dot), "red-dot");
}

fn with_a_folder_that_refuses_writes<T>(
    fixture: &mut Fixture,
    action: impl FnOnce(&mut Library) -> T,
) -> Option<T> {
    let root = fixture.library.root().to_path_buf();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).expect("locked");
    let refuses = fs::write(root.join("probe"), "x").is_err();
    let outcome = action(&mut fixture.library);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).expect("unlocked");
    refuses.then_some(outcome)
}

#[test]
fn an_undo_the_disk_refused_can_be_tried_again() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    for name in ["Point", "Rond"] {
        fixture.apply(&AssetCommand::Rename {
            asset: dot,
            name: name.to_owned(),
        });
    }
    let latest = fixture.library.latest_change();

    let Some(refused) = with_a_folder_that_refuses_writes(&mut fixture, Library::undo) else {
        return;
    };

    assert!(refused.is_err());
    assert_eq!(fixture.name_of(dot), "Rond");
    assert_eq!(fixture.library.latest_change(), latest);
    assert!(!fixture.library.can_redo());
    assert!(fixture.undo().is_some());
    assert_eq!(fixture.name_of(dot), "Point");
    assert!(fixture.undo().is_some());
    assert_eq!(fixture.name_of(dot), "red-dot");
}

#[test]
fn a_redo_the_disk_refused_can_be_tried_again() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&AssetCommand::Rename {
        asset: dot,
        name: "Point".to_owned(),
    });
    assert!(fixture.undo().is_some());
    let latest = fixture.library.latest_redoable();

    let Some(refused) = with_a_folder_that_refuses_writes(&mut fixture, Library::redo) else {
        return;
    };

    assert!(refused.is_err());
    assert_eq!(fixture.name_of(dot), "red-dot");
    assert_eq!(fixture.library.latest_redoable(), latest);
    assert!(fixture.redo().is_some());
    assert_eq!(fixture.name_of(dot), "Point");
}

#[test]
fn undoing_a_creation_removes_the_empty_collection() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");

    let undone = fixture.undo();

    assert!(matches!(
        undone,
        Some(Change::Collection(CollectionCommand::Create { collection }))
            if collection.id == logos && collection.name == "Logos"
    ));
    assert!(fixture.library.collection(logos).expect("read").is_none());
    assert!(!fixture.library.can_undo());
}

#[test]
fn creations_are_undone_from_the_latest_sub_collection() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");
    let brands = fixture
        .library
        .create_collection("Marques", Some(logos))
        .expect("sub-collection is created");

    fixture.undo();
    assert!(fixture.library.collection(brands).expect("read").is_none());
    assert!(fixture.library.collection(logos).expect("read").is_some());

    fixture.undo();
    assert!(fixture.library.collection(logos).expect("read").is_none());
}

#[test]
fn each_recorded_change_gets_a_new_stamp() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    assert_eq!(fixture.library.latest_change(), None);

    fixture.apply(&trash(&[dot]));
    let first = fixture.library.latest_change();
    fixture.apply(&trash(&[dot]));
    assert_eq!(fixture.library.latest_change(), first);

    fixture.undo();
    fixture.apply(&trash(&[dot]));
    let second = fixture.library.latest_change();

    assert!(first.is_some());
    assert!(second.is_some());
    assert_ne!(first, second);
}

#[test]
fn a_change_is_undone_by_its_stamp_only_while_it_is_the_latest() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));
    let trashing = fixture
        .library
        .latest_change()
        .expect("trashing is recorded");
    let svg = fixture.import("dark-circle.svg", None);
    let favorite = AssetCommand::SetFavorite {
        assets: vec![svg],
        favorite: true,
    };
    fixture.apply(&favorite);

    let stale = fixture
        .library
        .undo_change(trashing)
        .expect("stale undo is harmless");
    assert_eq!(stale, None);
    assert_eq!(fixture.shown(AssetView::Trash), vec![dot]);

    fixture.undo();
    let undone = fixture
        .library
        .undo_change(trashing)
        .expect("latest change is undone");
    assert_eq!(undone, Some(Change::Asset(trash(&[dot]))));
    assert_eq!(fixture.shown(AssetView::Trash), Vec::<AssetId>::new());
}

#[test]
fn an_undone_favorite_change_names_only_the_resources_that_changed() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let circle = fixture.import("dark-circle.svg", None);
    fixture.apply(&AssetCommand::SetFavorite {
        assets: vec![dot],
        favorite: true,
    });

    fixture.apply(&AssetCommand::SetFavorite {
        assets: vec![dot, circle],
        favorite: true,
    });

    assert_eq!(
        fixture.undo(),
        Some(Change::Asset(AssetCommand::SetFavorite {
            assets: vec![circle],
            favorite: true,
        }))
    );
}

#[test]
fn an_undone_collection_addition_names_only_the_resources_that_changed() {
    let mut fixture = Fixture::new();
    let tech = fixture.collection("Tech");
    let dot = fixture.import("red-dot.png", Some(tech));
    let circle = fixture.import("dark-circle.svg", None);

    fixture
        .library
        .apply_collection_command(&CollectionCommand::AddAssets {
            collection: tech,
            assets: vec![dot, circle],
        })
        .expect("assets are added");

    assert_eq!(
        fixture.undo(),
        Some(Change::Collection(CollectionCommand::AddAssets {
            collection: tech,
            assets: vec![circle],
        }))
    );
}

#[test]
fn an_undone_tag_link_names_only_the_resources_that_changed() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let circle = fixture.import("dark-circle.svg", None);
    fixture
        .library
        .apply_tag_command(&TagCommand::Add {
            assets: vec![dot],
            name: "logo".to_owned(),
        })
        .expect("tag is added");
    let tag = fixture
        .library
        .tag_named("logo")
        .expect("tag is read")
        .expect("tag exists")
        .id;
    fixture
        .library
        .apply_tag_command(&TagCommand::Link {
            tag,
            assets: vec![dot, circle],
        })
        .expect("tag is linked");

    assert_eq!(
        fixture.undo(),
        Some(Change::Tag(TagCommand::Link {
            tag,
            assets: vec![circle],
        }))
    );
}

#[test]
fn an_import_that_restores_a_resource_forgets_its_trashing() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));

    let outcome = fixture
        .library
        .import_file(&sample("red-dot.png"), None)
        .expect("import succeeds");

    assert_eq!(outcome, ImportOutcome::RestoredFromTrash(dot));
    assert!(!fixture.library.can_undo());
    assert_eq!(fixture.undo(), None);
}

#[test]
fn an_import_that_restores_one_resource_keeps_the_trashing_of_the_others() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let circle = fixture.import("dark-circle.svg", None);
    fixture.apply(&trash(&[dot, circle]));

    fixture
        .library
        .import_file(&sample("red-dot.png"), None)
        .expect("import succeeds");

    assert_eq!(fixture.undo(), Some(Change::Asset(trash(&[circle]))));
    assert_eq!(fixture.shown(AssetView::All), vec![dot, circle]);
}

#[test]
fn a_new_library_has_nothing_to_redo() {
    let mut fixture = Fixture::new();

    assert!(!fixture.library.can_redo());
    assert_eq!(fixture.redo(), None);
}

#[test]
fn redoing_an_undone_trashing_trashes_the_resources_again() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));
    fixture.undo();

    assert!(fixture.library.can_redo());
    let redone = fixture.redo();

    assert_eq!(redone, Some(Change::Asset(trash(&[dot]))));
    assert!(fixture.shown(AssetView::All).is_empty());
    assert_eq!(fixture.shown(AssetView::Trash), vec![dot]);
    assert!(!fixture.library.can_redo());
    assert!(fixture.library.can_undo());
}

#[test]
fn a_redone_change_can_be_undone_again() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));
    fixture.undo();
    fixture.redo();

    fixture.undo();

    assert_eq!(fixture.shown(AssetView::All), vec![dot]);
}

#[test]
fn several_undos_are_redone_in_the_original_order() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let first = AssetCommand::Rename {
        asset: dot,
        name: "Premier".to_owned(),
    };
    let second = AssetCommand::Rename {
        asset: dot,
        name: "Second".to_owned(),
    };
    fixture.apply(&first);
    fixture.apply(&second);
    fixture.undo();
    fixture.undo();

    fixture.redo();
    assert_eq!(fixture.name_of(dot), "Premier");
    fixture.redo();
    assert_eq!(fixture.name_of(dot), "Second");
    assert_eq!(fixture.redo(), None);
}

#[test]
fn a_new_change_forgets_what_could_be_redone() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));
    fixture.undo();

    fixture.apply(&AssetCommand::Rename {
        asset: dot,
        name: "Autre".to_owned(),
    });

    assert!(!fixture.library.can_redo());
    assert_eq!(fixture.redo(), None);
}

#[test]
fn emptying_the_trash_forgets_what_could_be_redone() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let other = fixture.import("dark-circle.svg", None);
    fixture.apply(&trash(&[dot]));
    fixture.apply(&AssetCommand::Rename {
        asset: other,
        name: "Autre".to_owned(),
    });
    fixture.undo();
    fixture.apply(&trash(&[other]));
    fixture.undo();

    fixture.library.empty_trash().expect("trash is emptied");

    assert!(!fixture.library.can_redo());
}

#[test]
fn undoing_and_redoing_a_collection_creation_works() {
    let mut fixture = Fixture::new();
    fixture.collection("Tech");
    fixture.undo();
    assert!(
        fixture
            .library
            .visible_collections()
            .expect("list")
            .is_empty()
    );

    fixture.redo();

    assert_eq!(
        fixture.library.visible_collections().expect("list").len(),
        1
    );
}

#[test]
fn a_change_is_redone_by_its_stamp_only_while_it_is_the_latest_undone() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    assert_eq!(fixture.library.latest_redoable(), None);
    fixture.apply(&trash(&[dot]));
    let stamp = fixture
        .library
        .latest_change()
        .expect("a change is recorded");
    fixture.undo();

    assert_eq!(fixture.library.latest_redoable(), Some(stamp));
    let redone = fixture.library.redo_change(stamp).expect("redo succeeds");

    assert_eq!(redone, Some(Change::Asset(trash(&[dot]))));
    assert_eq!(fixture.shown(AssetView::Trash), vec![dot]);
    assert_eq!(fixture.library.latest_redoable(), None);
    assert_eq!(fixture.library.latest_change(), Some(stamp));
}

#[test]
fn a_stale_stamp_redoes_nothing() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.apply(&trash(&[dot]));
    let stamp = fixture
        .library
        .latest_change()
        .expect("a change is recorded");
    fixture.undo();
    fixture.apply(&AssetCommand::Rename {
        asset: dot,
        name: "Autre".to_owned(),
    });

    assert_eq!(fixture.library.latest_redoable(), None);
    assert_eq!(
        fixture.library.redo_change(stamp).expect("no failure"),
        None
    );
    assert!(fixture.shown(AssetView::Trash).is_empty());
}

#[test]
fn moving_a_collection_is_undone_even_after_a_folder_was_imported() {
    let folder = tempfile::tempdir().expect("temporary directory");
    let mut library = Library::create(folder.path(), "Undo").expect("library is created");
    let first = library.create_collection("First", None).expect("created");
    let second = library.create_collection("Second", None).expect("created");
    library
        .apply_collection_command(&CollectionCommand::Move {
            id: first,
            parent: Some(second),
        })
        .expect("moved");
    let imported = folder.path().join("Imported");
    std::fs::create_dir(&imported).expect("folder is created");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png"),
        imported.join("red-dot.png"),
    )
    .expect("copied");
    library
        .import_paths(
            &[imported],
            None,
            |_| true,
            |_| pigoune_core::ImportControl::Continue,
        )
        .expect("the folder is imported");
    let newcomer = library
        .visible_collections()
        .expect("collections")
        .into_iter()
        .find(|collection| collection.name == "Imported")
        .expect("the folder became a collection")
        .id;

    assert!(library.undo().expect("the move is undone").is_some());

    assert_eq!(
        library.sibling_order(None).expect("order"),
        [first, second, newcomer]
    );
    assert!(library.redo().expect("the move is done again").is_some());
    assert_eq!(
        library.sibling_order(None).expect("order"),
        [second, newcomer]
    );
}

#[test]
fn deleting_a_collection_again_leaves_an_image_filed_elsewhere_since() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");
    let kept = fixture.collection("Kept");
    let dot = fixture.import("red-dot.png", Some(logos));
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Trash { id: logos })
        .expect("collection is deleted");
    let outcome = fixture
        .library
        .import_file(&self::fixture("red-dot.png"), Some(kept))
        .expect("import succeeds");
    assert_eq!(outcome, ImportOutcome::RestoredFromTrash(dot));

    fixture.undo();
    fixture.redo();

    assert_eq!(fixture.shown(AssetView::Collection(kept)), vec![dot]);
    assert!(fixture.shown(AssetView::Trash).is_empty());
}

#[test]
fn deleting_a_collection_again_takes_what_it_received_since() {
    let mut fixture = Fixture::new();
    let logos = fixture.collection("Logos");
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Trash { id: logos })
        .expect("collection is deleted");
    fixture.undo();
    let folder = tempfile::tempdir().expect("temporary directory");
    let inside = folder.path().join("Inside");
    std::fs::create_dir(&inside).expect("folder is created");
    std::fs::copy(self::fixture("red-dot.png"), inside.join("red-dot.png")).expect("copied");
    fixture
        .library
        .import_paths(
            &[inside],
            Some(logos),
            |_| true,
            |_| ImportControl::Continue,
        )
        .expect("import succeeds");
    let dot = fixture.shown(AssetView::All)[0];

    fixture.redo();
    let visible = fixture.library.visible_collections().expect("read");
    assert!(visible.is_empty(), "no collection stays without its parent");
    assert_eq!(fixture.shown(AssetView::Trash), vec![dot]);

    fixture.undo();
    assert_eq!(
        fixture.library.visible_collections().expect("read").len(),
        2
    );
    assert_eq!(fixture.shown(AssetView::All), vec![dot]);
}
