use std::path::Path;

use pigoune_core::{
    AssetId, ImportOutcome, Library, NewName, RenameRule, Side, batch_command, new_names,
};
use tempfile::TempDir;

const FIXTURES: [&str; 3] = ["dark-circle.svg", "blinking.png", "blue-photo.jpg"];

struct Fixture {
    workspace: TempDir,
    library: Library,
    assets: Vec<AssetId>,
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library is created");
        let mut assets = Vec::new();
        for file in FIXTURES {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(file);
            let ImportOutcome::Imported(asset) =
                library.import_file(&source, None).expect("import succeeds")
            else {
                panic!("the fixture is new");
            };
            assets.push(asset);
        }
        Self {
            workspace,
            library,
            assets,
        }
    }

    fn names(&self) -> Vec<String> {
        self.assets
            .iter()
            .map(|asset| {
                self.library
                    .asset(*asset)
                    .expect("asset is read")
                    .expect("asset exists")
                    .display_name
            })
            .collect()
    }

    fn original_files(&self) -> Vec<String> {
        self.assets
            .iter()
            .map(|asset| {
                self.library
                    .asset(*asset)
                    .expect("asset is read")
                    .expect("asset exists")
                    .original_file_name
            })
            .collect()
    }

    fn pairs(&self) -> Vec<(AssetId, String)> {
        self.assets.iter().copied().zip(self.names()).collect()
    }
}

fn numbering() -> RenameRule {
    RenameRule::Number {
        base: "Holiday".to_owned(),
        start: 1,
        digits: 2,
        separator: " ".to_owned(),
        side: Side::After,
        keep_names: false,
    }
}

#[test]
fn a_batch_renames_every_asset_in_one_step_and_one_undo_restores_them_all() {
    let mut fixture = Fixture::new();
    let before = fixture.names();
    let files_before = fixture.original_files();
    let command = batch_command(&numbering(), &fixture.pairs())
        .expect("valid")
        .expect("something changes");

    fixture
        .library
        .apply_asset_command(&command)
        .expect("the batch applies");
    assert_eq!(
        fixture.names(),
        vec!["Holiday 01", "Holiday 02", "Holiday 03"]
    );
    assert_eq!(
        fixture.original_files(),
        files_before,
        "the original files keep their names"
    );

    fixture.library.undo().expect("undo works");
    assert_eq!(fixture.names(), before, "a single undo restores every name");
    fixture.library.redo().expect("redo works");
    assert_eq!(
        fixture.names(),
        vec!["Holiday 01", "Holiday 02", "Holiday 03"]
    );
}

#[test]
fn the_preview_matches_what_the_batch_does() {
    let mut fixture = Fixture::new();
    let rule = RenameRule::Replace {
        find: "-".to_owned(),
        with: " ".to_owned(),
        match_case: false,
    };
    let names = fixture.names();
    let names_as_text: Vec<&str> = names.iter().map(String::as_str).collect();
    let preview = new_names(&rule, &names_as_text);
    let command = batch_command(&rule, &fixture.pairs())
        .expect("valid")
        .expect("dark-circle has a hyphen");
    fixture
        .library
        .apply_asset_command(&command)
        .expect("applies");
    let after = fixture.names();
    for ((before, outcome), now) in names.iter().zip(preview).zip(after) {
        match outcome {
            NewName::Unchanged => assert_eq!(&now, before),
            NewName::Changed(expected) => assert_eq!(now, expected),
            NewName::Empty => panic!("no name becomes empty"),
        }
    }
}

#[test]
fn duplicate_names_are_allowed() {
    let mut fixture = Fixture::new();
    let names = fixture.names();
    let rule = RenameRule::Replace {
        find: names[1].clone(),
        with: names[0].clone(),
        match_case: true,
    };
    let command = batch_command(&rule, &fixture.pairs())
        .expect("valid")
        .expect("the second name changes");

    fixture
        .library
        .apply_asset_command(&command)
        .expect("applies");

    assert_eq!(fixture.names()[0], fixture.names()[1]);
}

#[test]
fn a_batch_that_renames_a_nameless_file_can_be_undone() {
    let mut fixture = Fixture::new();
    let nameless = fixture.workspace.path().join(" .png");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png");
    std::fs::copy(sample, &nameless).expect("copied");
    let ImportOutcome::Imported(asset) = fixture
        .library
        .import_file(&nameless, None)
        .expect("import succeeds")
    else {
        panic!("the file is new");
    };
    fixture.assets.push(asset);
    let before = fixture.names();
    let command = batch_command(&numbering(), &fixture.pairs())
        .expect("valid")
        .expect("something changes");
    fixture
        .library
        .apply_asset_command(&command)
        .expect("renamed");

    fixture.library.undo().expect("undone");

    assert_eq!(fixture.names(), before);
}
