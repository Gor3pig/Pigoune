use std::path::{Path, PathBuf};

use pigoune_core::{
    AssetCommand, AssetError, AssetId, CollectionCommand, ImportOutcome, Library, TagCommand,
    TextField,
};
use tempfile::TempDir;

struct Fixture {
    workspace: TempDir,
    library: Library,
    asset: AssetId,
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library is created");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dark-circle.svg");
        let ImportOutcome::Imported(asset) =
            library.import_file(&source, None).expect("import succeeds")
        else {
            panic!("the fixture is new");
        };
        Self {
            workspace,
            library,
            asset,
        }
    }

    fn apply(&mut self, command: &AssetCommand) -> AssetCommand {
        self.library
            .apply_asset_command(command)
            .expect("command applies")
    }

    fn read(&self) -> pigoune_core::Asset {
        self.library
            .asset(self.asset)
            .expect("asset is read")
            .expect("asset exists")
    }

    fn file(&self) -> PathBuf {
        self.library.root().join(&(self.read()).stored_path)
    }
}

#[test]
fn renaming_changes_only_the_displayed_name_and_can_be_undone() {
    let mut fixture = Fixture::new();
    let file_before = fixture.file();

    let undo = fixture.apply(&AssetCommand::Rename {
        asset: fixture.asset,
        name: "  Logo GitHub ".to_owned(),
    });
    assert_eq!(fixture.read().display_name, "Logo GitHub");
    assert_eq!(fixture.read().original_file_name, "dark-circle.svg");
    assert_eq!(fixture.file(), file_before);

    fixture.apply(&undo);
    assert_eq!(fixture.read().display_name, "dark-circle");
}

#[test]
fn a_blank_name_is_refused() {
    let mut fixture = Fixture::new();

    let result = fixture.library.apply_asset_command(&AssetCommand::Rename {
        asset: fixture.asset,
        name: "   ".to_owned(),
    });

    assert!(matches!(result, Err(AssetError::InvalidName)), "{result:?}");
    assert_eq!(fixture.read().display_name, "dark-circle");
}

#[test]
fn every_optional_field_starts_empty_and_can_be_set_then_undone() {
    let mut fixture = Fixture::new();
    let values = [
        (TextField::Note, "Logo officiel, version sombre."),
        (TextField::SourceUrl, "https://github.com/logos"),
        (TextField::License, "Usage selon la charte de GitHub"),
        (TextField::Author, "GitHub"),
    ];
    let read_field = |asset: &pigoune_core::Asset, field: TextField| match field {
        TextField::Note => asset.note.clone(),
        TextField::SourceUrl => asset.source_url.clone(),
        TextField::License => asset.license.clone(),
        TextField::Author => asset.author.clone(),
    };

    for (field, value) in values {
        assert_eq!(read_field(&fixture.read(), field), "");
        let undo = fixture.apply(&AssetCommand::SetText {
            asset: fixture.asset,
            field,
            value: format!(" {value} "),
        });
        assert_eq!(read_field(&fixture.read(), field), value);
        fixture.apply(&undo);
        assert_eq!(read_field(&fixture.read(), field), "");
    }
}

#[test]
fn a_field_can_be_emptied_again() {
    let mut fixture = Fixture::new();
    fixture.apply(&AssetCommand::SetText {
        asset: fixture.asset,
        field: TextField::Author,
        value: "GitHub".to_owned(),
    });

    fixture.apply(&AssetCommand::SetText {
        asset: fixture.asset,
        field: TextField::Author,
        value: "  ".to_owned(),
    });

    assert_eq!(fixture.read().author, "");
}

#[test]
fn an_empty_source_is_filled_but_a_chosen_one_is_kept() {
    let mut fixture = Fixture::new();
    let filled = |fixture: &mut Fixture, address: &str| {
        let asset = fixture.asset;
        fixture
            .library
            .fill_empty_source(asset, address)
            .expect("filled")
    };
    assert!(filled(&mut fixture, "https://example.org/a.png"));
    assert!(!filled(&mut fixture, "https://example.org/b.png"));
    assert_eq!(fixture.read().source_url, "https://example.org/a.png");
}

#[test]
fn a_new_version_takes_after_the_one_it_replaces_and_leaves_it_alone() {
    let mut fixture = Fixture::new();
    let older = fixture.asset;
    let collection = fixture
        .library
        .create_collection("Logos", None)
        .expect("a collection");
    fixture
        .library
        .apply_collection_command(&CollectionCommand::AddAssets {
            collection,
            assets: vec![older],
        })
        .expect("filed");
    fixture
        .library
        .apply_tag_command(&TagCommand::Add {
            assets: vec![older],
            name: "brand".to_owned(),
        })
        .expect("tagged");
    for (field, value) in [
        (TextField::Author, "Ada"),
        (TextField::License, "CC0"),
        (TextField::SourceUrl, "https://example.org"),
        (TextField::Note, "first draft"),
    ] {
        fixture.apply(&AssetCommand::SetText {
            asset: older,
            field,
            value: value.to_owned(),
        });
    }
    let before = fixture.read();
    let drawing = std::fs::read_to_string(fixture.file()).expect("read");
    let source = fixture.workspace.path().join("dark-circle.svg");
    std::fs::write(&source, format!("{drawing}<!-- v2 -->")).expect("written");
    let Ok(ImportOutcome::Imported(newer)) = fixture.library.import_file(&source, None) else {
        panic!("the new version is another file");
    };

    fixture
        .library
        .take_after_version(newer, older)
        .expect("handed on");

    assert_eq!(fixture.read(), before, "the older version does not change");
    let asset = fixture.library.asset(newer).expect("read").expect("known");
    assert_eq!(asset.display_name, "dark-circle (2)");
    assert_eq!(
        (asset.author, asset.license, asset.source_url, asset.note),
        (
            "Ada".to_owned(),
            "CC0".to_owned(),
            "https://example.org".to_owned(),
            String::new()
        )
    );
    let held = |id| fixture.library.collections_of(id).expect("read");
    assert_eq!(held(newer), held(older));
    let tags = |id| fixture.library.tags_of(id).expect("read");
    assert_eq!(tags(newer), tags(older));
    assert_eq!(tags(newer).len(), 1);
}
