use std::path::{Path, PathBuf};

use pigoune_core::{
    AssetCommand, AssetFilter, AssetId, AssetView, CollectionCommand, CollectionId, ImportOutcome,
    Library, TagCommand, TextField,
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

    fn set_text(&mut self, asset: AssetId, field: TextField, value: &str) {
        self.apply(&AssetCommand::SetText {
            asset,
            field,
            value: value.to_owned(),
        });
    }

    fn tag(&mut self, asset: AssetId, name: &str) {
        self.library
            .apply_tag_command(&TagCommand::Add {
                assets: vec![asset],
                name: name.to_owned(),
            })
            .expect("tag is added");
    }

    fn found(&self, view: AssetView, query: &str) -> Vec<AssetId> {
        let mut ids: Vec<AssetId> = self
            .library
            .find_assets_in(view, &AssetFilter::text(query))
            .expect("search succeeds")
            .into_iter()
            .map(|asset| asset.id)
            .collect();
        ids.sort();
        ids
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn sorted(mut ids: Vec<AssetId>) -> Vec<AssetId> {
    ids.sort();
    ids
}

#[test]
fn an_empty_query_shows_the_whole_view() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let svg = fixture.import("dark-circle.svg", None);

    assert_eq!(fixture.found(AssetView::All, "   "), sorted(vec![dot, svg]));
}

#[test]
fn the_name_is_searched_by_any_part_of_a_word() {
    let mut fixture = Fixture::new();
    fixture.import("red-dot.png", None);
    let svg = fixture.import("dark-circle.svg", None);

    assert_eq!(fixture.found(AssetView::All, "dar"), [svg]);
    assert_eq!(fixture.found(AssetView::All, "CIRC"), [svg]);
}

#[test]
fn every_text_field_and_the_tags_are_searched() {
    let mut fixture = Fixture::new();
    let note = fixture.import("red-dot.png", None);
    let source = fixture.import("dark-circle.svg", None);
    let license = fixture.import("still.gif", None);
    let author = fixture.import("spinner.gif", None);
    let tagged = fixture.import("green-square.webp", None);
    fixture.set_text(note, TextField::Note, "pour la vitrine");
    fixture.set_text(source, TextField::SourceUrl, "https://exemple.org/logos");
    fixture.set_text(license, TextField::License, "CC-BY-SA");
    fixture.set_text(author, TextField::Author, "Camille Martin");
    fixture.tag(tagged, "printemps");

    assert_eq!(fixture.found(AssetView::All, "vitrine"), [note]);
    assert_eq!(fixture.found(AssetView::All, "exemple.org"), [source]);
    assert_eq!(fixture.found(AssetView::All, "cc-by"), [license]);
    assert_eq!(fixture.found(AssetView::All, "camille"), [author]);
    assert_eq!(fixture.found(AssetView::All, "printemps"), [tagged]);
}

#[test]
fn accents_and_case_do_not_matter() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.set_text(dot, TextField::Note, "Logo de l'École");
    fixture.tag(dot, "Été");

    assert_eq!(fixture.found(AssetView::All, "ecole"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "ÉCOLE"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "ete"), [dot]);
}

#[test]
fn ligatures_are_found_with_their_plain_letters() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.set_text(dot, TextField::Note, "Un cœur pour ma sœur");
    fixture.tag(dot, "Œuvre");

    assert_eq!(fixture.found(AssetView::All, "coeur"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "CŒUR"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "soeur"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "oeuvre"), [dot]);
    assert!(fixture.found(AssetView::All, "ceur").is_empty());
}

#[test]
fn every_word_must_be_found_somewhere() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let svg = fixture.import("dark-circle.svg", None);
    fixture.tag(dot, "rouge");
    fixture.tag(svg, "noir");

    assert_eq!(fixture.found(AssetView::All, "dot rouge"), [dot]);
    assert!(fixture.found(AssetView::All, "dot noir").is_empty());
}

#[test]
fn symbols_between_words_are_ignored() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.import("dark-circle.svg", None);
    fixture.tag(dot, "rouge");

    assert_eq!(fixture.found(AssetView::All, "dot + rouge"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "dot & rouge"), [dot]);
}

#[test]
fn a_comma_accepts_either_group_of_words() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let svg = fixture.import("dark-circle.svg", None);
    fixture.import("green-square.webp", None);
    fixture.tag(dot, "rouge");
    fixture.tag(svg, "noir");

    assert_eq!(
        fixture.found(AssetView::All, "rouge, noir"),
        sorted(vec![dot, svg])
    );
    assert_eq!(
        fixture.found(AssetView::All, "dot rouge, circle"),
        sorted(vec![dot, svg])
    );
    assert_eq!(fixture.found(AssetView::All, "dot noir, circle"), [svg]);
}

#[test]
fn empty_groups_are_ignored() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let svg = fixture.import("dark-circle.svg", None);

    assert_eq!(
        fixture.found(AssetView::All, " , ,"),
        sorted(vec![dot, svg])
    );
    assert_eq!(fixture.found(AssetView::All, "dot,"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "+"), sorted(vec![dot, svg]));
}

#[test]
fn words_beyond_the_limit_are_ignored() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.import("dark-circle.svg", None);

    assert_eq!(
        fixture.found(
            AssetView::All,
            "dot, qx1, qx2, qx3, qx4, qx5, qx6, qx7, circle"
        ),
        [dot]
    );
}

#[test]
fn a_word_cannot_span_two_fields() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.set_text(dot, TextField::Note, "rouge");

    assert!(fixture.found(AssetView::All, "dotrouge").is_empty());
    assert_eq!(fixture.found(AssetView::All, "dot rouge"), [dot]);
}

#[test]
fn the_search_stays_inside_the_selected_view() {
    let mut fixture = Fixture::new();
    let logos = fixture
        .library
        .create_collection("Logos", None)
        .expect("collection is created");
    let inside = fixture.import("red-dot.png", Some(logos));
    let outside = fixture.import("still.gif", None);
    let trashed = fixture.import("spinner.gif", None);
    for asset in [inside, outside, trashed] {
        fixture.tag(asset, "marque");
    }
    fixture.apply(&AssetCommand::SetTrashed {
        assets: vec![trashed],
        trashed: true,
    });

    assert_eq!(
        fixture.found(AssetView::Collection(logos), "marque"),
        [inside]
    );
    assert_eq!(
        fixture.found(AssetView::All, "marque"),
        sorted(vec![inside, outside])
    );
    assert_eq!(fixture.found(AssetView::Trash, "marque"), [trashed]);
}

#[test]
fn search_results_follow_every_change_made_after_a_search() {
    let mut fixture = Fixture::new();
    let red = fixture.import("red-dot.png", None);
    let navy = fixture.import("navy-tile.bmp", None);
    fixture.set_text(red, TextField::Note, "sunrise");

    assert_eq!(fixture.found(AssetView::All, "sunrise"), [red]);
    assert!(fixture.found(AssetView::All, "harbor").is_empty());

    fixture.set_text(navy, TextField::Note, "harbor");
    fixture.set_text(red, TextField::Note, "");
    assert_eq!(fixture.found(AssetView::All, "harbor"), [navy]);
    assert!(fixture.found(AssetView::All, "sunrise").is_empty());

    fixture.tag(navy, "ocean");
    assert_eq!(fixture.found(AssetView::All, "ocean"), [navy]);

    fixture.apply(&AssetCommand::SetTrashed {
        assets: vec![navy],
        trashed: true,
    });
    assert!(fixture.found(AssetView::All, "ocean").is_empty());
    assert_eq!(fixture.found(AssetView::Trash, "ocean"), [navy]);

    fixture
        .library
        .undo()
        .expect("undo runs")
        .expect("something is undone");
    assert_eq!(fixture.found(AssetView::All, "ocean"), [navy]);
}

fn rename(fixture: &mut Fixture, asset: AssetId, name: &str) {
    fixture.apply(&AssetCommand::Rename {
        asset,
        name: name.to_owned(),
    });
}

#[test]
fn the_original_file_name_is_searched_without_its_extension() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    fixture.import("still.gif", None);
    rename(&mut fixture, dot, "Point");

    assert_eq!(fixture.found(AssetView::All, "red-dot"), [dot]);
    assert_eq!(fixture.found(AssetView::All, "point"), [dot]);
    assert!(fixture.found(AssetView::All, "png").is_empty());
}

#[test]
fn the_names_of_the_collections_and_of_their_parents_are_searched() {
    let mut fixture = Fixture::new();
    let client = fixture
        .library
        .create_collection("Studio Lumen", None)
        .expect("collection");
    let logos = fixture
        .library
        .create_collection("Élans", Some(client))
        .expect("collection");
    let filed = fixture.import("red-dot.png", Some(logos));
    let loose = fixture.import("dark-circle.svg", None);

    assert_eq!(fixture.found(AssetView::All, "lumen"), [filed]);
    assert_eq!(fixture.found(AssetView::All, "elan dot"), [filed]);
    assert!(fixture.found(AssetView::All, "elan circle").is_empty());
    assert_eq!(fixture.found(AssetView::All, "-lumen"), [loose]);

    fixture
        .library
        .apply_collection_command(&CollectionCommand::AddAssets {
            collection: logos,
            assets: vec![loose],
        })
        .expect("filed");
    assert_eq!(
        fixture.found(AssetView::All, "lumen"),
        sorted(vec![filed, loose])
    );
    fixture
        .library
        .apply_collection_command(&CollectionCommand::Rename {
            id: client,
            name: "Atelier".to_owned(),
        })
        .expect("renamed");
    assert!(fixture.found(AssetView::All, "lumen").is_empty());
    assert_eq!(fixture.found(AssetView::All, "atelier").len(), 2);

    let imported = fixture.import("still.gif", Some(logos));
    assert!(fixture.found(AssetView::All, "atelier").contains(&imported));
}

#[test]
fn a_hyphen_before_a_word_leaves_out_what_contains_it() {
    let mut fixture = Fixture::new();
    let dot = fixture.import("red-dot.png", None);
    let circle = fixture.import("dark-circle.svg", None);
    fixture.tag(dot, "brouillon");

    assert_eq!(fixture.found(AssetView::All, "-brouillon"), [circle]);
    assert_eq!(fixture.found(AssetView::All, "-Circle"), [dot]);
    assert!(fixture.found(AssetView::All, "dot -brouillon").is_empty());
    assert_eq!(fixture.found(AssetView::All, "red-dot"), [dot]);
    assert_eq!(
        fixture.found(AssetView::All, "dot, -brouillon"),
        sorted(vec![dot, circle])
    );
}

#[test]
fn a_number_sign_looks_for_that_exact_tag() {
    let mut fixture = Fixture::new();
    let english = fixture.import("red-dot.png", None);
    let pencil = fixture.import("dark-circle.svg", None);
    let coded = fixture.import("still.gif", None);
    fixture.tag(english, "en");
    fixture.tag(pencil, "encre");
    rename(&mut fixture, coded, "fond #ffcc00");

    assert_eq!(fixture.found(AssetView::All, "#en"), [english]);
    assert_eq!(fixture.found(AssetView::All, "#EN"), [english]);
    assert_eq!(
        fixture.found(AssetView::All, "-#en"),
        sorted(vec![pencil, coded])
    );
    assert_eq!(fixture.found(AssetView::All, "#ffcc"), [coded]);
    assert!(fixture.found(AssetView::All, "#absent").is_empty());
}

#[test]
fn an_exact_tag_also_finds_its_sub_tags() {
    let mut fixture = Fixture::new();
    let asset = fixture.import("red-dot.png", None);
    fixture.tag(asset, "chat");
    fixture.tag(asset, "animal");
    let tags = fixture.library.tags().expect("tags");
    let id = |name: &str| tags.iter().find(|tag| tag.name == name).expect("tag").id;
    let (animal, cat) = (id("animal"), id("chat"));
    fixture
        .library
        .apply_tag_command(&TagCommand::Unlink {
            tag: animal,
            assets: vec![asset],
        })
        .expect("removed");
    fixture
        .library
        .apply_tag_command(&TagCommand::Move {
            tag: cat,
            parent: Some(animal),
        })
        .expect("moved");

    assert_eq!(fixture.found(AssetView::All, "#animal"), [asset]);
}
