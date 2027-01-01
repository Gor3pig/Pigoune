use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use pigoune_core::annotations::{
    AnnotationDocument, AnnotationObject, Background, CaptureLayout, Color, Companion,
    CompanionFormat, Dressing, EditSession, Geometry, Options, Rect, Shape, definition,
};
use pigoune_core::{
    AssetCommand, AssetId, CompanionPicture, ImportOutcome, Library, companion_path,
    restore_backup, wait_for_deletions,
};
use tempfile::TempDir;

struct Fixture {
    workspace: TempDir,
    library: Library,
}

fn picture(content: &[u8]) -> CompanionPicture {
    CompanionPicture {
        companion: Companion::of(content, CompanionFormat::Jpeg),
        content: content.to_vec(),
    }
}

fn dressed_with(picture: &CompanionPicture) -> AnnotationDocument {
    let tint = Color {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    let background = Background::Picture {
        file: picture.companion,
        tint,
    };
    let mut document = AnnotationDocument::default();
    document.dressing = Some(Dressing::new(background, 8, 16, 55));
    document
}

impl Fixture {
    fn new() -> Self {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let library = Library::create(workspace.path(), "Essai").expect("library");
        Self { workspace, library }
    }

    fn source(&self, name: &str) -> PathBuf {
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png");
        let path = self.workspace.path().join(name);
        fs::copy(sample, &path).expect("copied");
        path
    }

    fn import(&mut self, name: &str) -> AssetId {
        let source = self.source(name);
        match self.library.import_file(&source, None).expect("imported") {
            ImportOutcome::Imported(id) => id,
            other => panic!("a new image, not {other:?}"),
        }
    }

    fn original(&self, id: AssetId) -> PathBuf {
        original_in(&self.library, id)
    }

    fn kept(&self, id: AssetId, picture: &CompanionPicture) -> PathBuf {
        let folder = self.original(id).parent().expect("folder").to_path_buf();
        companion_path(&folder, picture.companion)
    }

    fn unrecorded(&self) -> Vec<PathBuf> {
        let plan = self.library.health_plan().expect("plan");
        plan.run(|_| ControlFlow::Continue(()))
            .expect("not cancelled")
            .unrecorded
    }

    fn save(&mut self, id: AssetId, chosen: &CompanionPicture) {
        self.library
            .save_annotations_with(id, &dressed_with(chosen), std::slice::from_ref(chosen))
            .expect("saved");
    }
}

fn original_in(library: &Library, id: AssetId) -> PathBuf {
    let asset = library.asset(id).expect("lookup").expect("asset");
    library.root().join(asset.stored_path)
}

#[test]
fn the_picture_of_a_background_is_kept_beside_the_original_and_is_no_stray_file() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let before = fs::read(fixture.original(id)).expect("original");
    let chosen = picture(b"a reduced copy");
    fixture.save(id, &chosen);
    assert_eq!(
        fs::read(fixture.kept(id, &chosen)).expect("kept"),
        chosen.content
    );
    assert_eq!(fs::read(fixture.original(id)).expect("original"), before);
    assert_eq!(fixture.unrecorded(), Vec::<PathBuf>::new());
    let render = fixture
        .library
        .annotation_render(id)
        .expect("lookup")
        .expect("annotated");
    assert_eq!(
        companion_path(&render.folder, chosen.companion),
        fixture.kept(id, &chosen)
    );
}

#[test]
fn a_picture_that_is_no_longer_used_leaves_with_the_next_save() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let (first, second) = (picture(b"first"), picture(b"second"));
    fixture.save(id, &first);
    fixture.save(id, &second);
    assert!(!fixture.kept(id, &first).exists());
    assert!(fixture.kept(id, &second).is_file());
    fixture
        .library
        .save_annotations(id, &dressed_with(&second))
        .expect("saved again without the picture");
    assert!(fixture.kept(id, &second).is_file());
    fixture
        .library
        .save_annotations(id, &AnnotationDocument::default())
        .expect("cleared");
    assert!(!fixture.kept(id, &second).exists());
    assert!(fixture.original(id).is_file());
}

#[test]
fn a_picture_named_by_a_dressing_of_a_later_version_is_not_thrown_away() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let chosen = picture(b"kept for later");
    fixture.save(id, &chosen);
    let text = format!(
        r#"{{"dressing":{{"background":{{"kind":"mirror","image":"{}"}}}},"objects":[],"version":1}}"#,
        chosen.companion
    );
    let document = AnnotationDocument::from_json(&text).expect("read");
    fixture
        .library
        .save_annotations(id, &document)
        .expect("saved");
    assert!(fixture.kept(id, &chosen).is_file());
}

#[test]
fn an_original_named_like_a_picture_is_never_removed_nor_counted_as_missing() {
    let mut fixture = Fixture::new();
    let name = picture(b"anything").companion.file_name();
    let id = fixture.import(&name);
    fixture.save(id, &picture(b"other"));
    fixture
        .library
        .save_annotations(id, &AnnotationDocument::default())
        .expect("cleared");
    assert!(fixture.original(id).is_file());
    let archive = fixture.workspace.path().join("backup.zip");
    let report = fixture
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, |_| ControlFlow::Continue(()))
        .expect("backup")
        .expect("not cancelled");
    assert_eq!(report.unavailable, 0);
}

#[test]
fn only_a_picture_that_matches_its_name_and_the_document_is_written() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let chosen = picture(b"right");
    let unused = picture(b"unused");
    let forged = CompanionPicture {
        companion: chosen.companion,
        content: b"wrong".to_vec(),
    };
    fixture
        .library
        .save_annotations_with(id, &dressed_with(&chosen), &[forged, unused.clone()])
        .expect("saved");
    assert!(!fixture.kept(id, &chosen).exists());
    assert!(!fixture.kept(id, &unused).exists());
}

#[test]
fn a_new_capture_enters_the_library_with_its_picture() {
    let mut fixture = Fixture::new();
    let source = fixture.source("capture.png");
    let chosen = picture(b"with the capture");
    let id = fixture
        .library
        .import_with_annotations_and(
            &source,
            &dressed_with(&chosen),
            std::slice::from_ref(&chosen),
            None,
        )
        .expect("imported");
    assert_eq!(
        fs::read(fixture.kept(id, &chosen)).expect("kept"),
        chosen.content
    );
    assert_eq!(fixture.unrecorded(), Vec::<PathBuf>::new());
}

#[test]
fn a_link_in_the_place_of_the_folder_is_refused_and_nothing_is_written_through_it() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let folder = fixture.original(id).parent().expect("folder").to_path_buf();
    let elsewhere = fixture.workspace.path().join("elsewhere");
    fs::rename(&folder, &elsewhere).expect("moved");
    std::os::unix::fs::symlink(&elsewhere, &folder).expect("linked");
    let count = fs::read_dir(&elsewhere).expect("listed").count();
    let chosen = picture(b"never");
    fixture
        .library
        .save_annotations_with(id, &dressed_with(&chosen), std::slice::from_ref(&chosen))
        .expect_err("refused");
    assert_eq!(fs::read_dir(&elsewhere).expect("listed").count(), count);
    assert_eq!(fixture.library.annotations(id).expect("lookup"), None);
}

#[test]
fn a_restored_backup_and_an_emptied_trash_follow_the_picture() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let chosen = picture(b"saved with the rest");
    fixture.save(id, &chosen);
    let archive = fixture.workspace.path().join("backup.zip");
    let report = fixture
        .library
        .backup_plan(true)
        .expect("plan")
        .run(&archive, true, |_| ControlFlow::Continue(()))
        .expect("backup")
        .expect("not cancelled");
    assert_eq!((report.unavailable, report.files), (0, 3));
    let folder = fixture.workspace.path().join("restored");
    fs::create_dir(&folder).expect("folder");
    let restored = restore_backup(&archive, &folder, |_| ControlFlow::Continue(()))
        .expect("restored")
        .expect("not cancelled");
    let library = Library::open(&restored.library).expect("opens");
    let beside = original_in(&library, id);
    let kept = companion_path(beside.parent().expect("folder"), chosen.companion);
    assert_eq!(fs::read(kept).expect("restored"), chosen.content);

    let kept = fixture.kept(id, &chosen);
    fixture
        .library
        .apply_asset_command(&AssetCommand::SetTrashed {
            assets: vec![id],
            trashed: true,
        })
        .expect("trashed");
    assert!(kept.is_file(), "the trash keeps everything");
    fixture.library.empty_trash().expect("deleted");
    wait_for_deletions(std::time::Duration::from_secs(10));
    assert!(!kept.exists());
    assert!(!kept.parent().expect("folder").exists());
}

#[test]
fn forgetting_a_lost_image_leaves_no_picture_behind() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let chosen = picture(b"alone");
    fixture.save(id, &chosen);
    let kept = fixture.kept(id, &chosen);
    fs::remove_file(fixture.original(id)).expect("lost");
    fixture
        .library
        .remove_record_of_missing_file(id)
        .expect("forgotten");
    assert!(!kept.exists());
    assert_eq!(fixture.unrecorded(), Vec::<PathBuf>::new());
}

#[test]
fn an_original_without_a_record_is_found_again_and_its_pictures_are_not_offered() {
    let mut fixture = Fixture::new();
    let id = fixture.import("photo.png");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blue-photo.jpg");
    let chosen = picture(&fs::read(sample).expect("sample"));
    fixture.save(id, &chosen);
    let original = fixture.original(id);
    let beside = fixture.kept(id, &chosen);
    let database = fixture.library.root().join("library.db");
    rusqlite::Connection::open(database)
        .expect("database")
        .execute("DELETE FROM assets WHERE id = ?1", [id.to_string()])
        .expect("record removed");

    let inside = |path: &Path| {
        path.strip_prefix(fixture.library.root())
            .expect("inside")
            .to_path_buf()
    };
    let (original, beside) = (inside(&original), inside(&beside));
    assert_eq!(fixture.unrecorded(), std::slice::from_ref(&original));
    fixture
        .library
        .adopt_unrecorded(&beside)
        .expect_err("a picture is not an original");
    assert_eq!(
        fixture
            .library
            .adopt_unrecorded(&original)
            .expect("adopted"),
        id
    );
    assert_eq!(inside_library(&fixture.library, id), original);
}

fn inside_library(library: &Library, id: AssetId) -> PathBuf {
    library
        .asset(id)
        .expect("lookup")
        .expect("asset")
        .stored_path
}

#[test]
fn a_picture_never_replaces_an_original_that_has_its_name() {
    let mut fixture = Fixture::new();
    let chosen = picture(b"a reduced copy");
    let id = fixture.import(&chosen.companion.file_name());
    let original = fixture.original(id);
    let content = fs::read(&original).expect("original");
    let saved = fixture.library.save_annotations_with(
        id,
        &dressed_with(&chosen),
        std::slice::from_ref(&chosen),
    );
    assert_eq!(fs::read(&original).expect("still there"), content);
    saved.expect_err("the picture has no place of its own");
}

fn with_placed(picture: &CompanionPicture) -> AnnotationDocument {
    let place = Rect {
        x: 1.0,
        y: 2.0,
        width: 30.0,
        height: 20.0,
    };
    let shape = Shape::of_a_picture(picture.companion, place);
    AnnotationDocument::new(None, vec![AnnotationObject::new(1, shape)])
}

#[test]
fn a_picture_placed_on_an_image_lives_and_leaves_with_its_annotation() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let before = fs::read(fixture.original(id)).expect("original");
    let (logo, background) = (picture(b"a logo"), picture(b"a background"));
    let mut document = with_placed(&logo);
    document.objects[0].state.hidden = true;
    document.dressing = dressed_with(&background).dressing;
    let pictures = [logo.clone(), background.clone()];
    for _ in 0..2 {
        fixture
            .library
            .save_annotations_with(id, &document, &pictures)
            .expect("saved");
    }
    assert!(fixture.kept(id, &logo).is_file(), "even a hidden one");
    assert!(fixture.kept(id, &background).is_file());
    assert_eq!(fixture.unrecorded(), Vec::<PathBuf>::new());
    let stored = fixture.library.annotation_document(id).expect("read");
    assert_eq!(stored.as_ref(), Some(&document));

    fixture
        .library
        .save_annotations(id, &with_placed(&logo))
        .expect("saved without its background");
    assert!(fixture.kept(id, &logo).is_file());
    assert!(!fixture.kept(id, &background).exists());
    fixture
        .library
        .save_annotations(id, &AnnotationDocument::default())
        .expect("emptied");
    assert!(!fixture.kept(id, &logo).exists());
    assert_eq!(fs::read(fixture.original(id)).expect("original"), before);
}

#[test]
fn a_damaged_copy_is_written_again() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let logo = picture(b"a logo");
    let save = |fixture: &mut Fixture| {
        fixture
            .library
            .save_annotations_with(id, &with_placed(&logo), std::slice::from_ref(&logo))
            .expect("saved");
    };
    save(&mut fixture);
    fs::write(fixture.kept(id, &logo), "damaged").expect("damaged");
    save(&mut fixture);
    let kept = fs::read(fixture.kept(id, &logo)).expect("kept");
    assert_eq!(kept, logo.content);
}

#[test]
fn a_second_capture_leaves_even_when_an_annotation_remembers_it() {
    let mut fixture = Fixture::new();
    let id = fixture.import("a.png");
    let (first, other) = (picture(b"a private capture"), picture(b"another one"));
    let color = Color {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    };
    let beside = |second: &CompanionPicture| {
        Dressing::new(Background::Color { color }, 8, 0, 0)
            .with_layout(CaptureLayout::Side)
            .with_second(Some(second.companion))
    };
    let mut document = AnnotationDocument::default();
    document.dressing = Some(beside(&first));
    let mut session = EditSession::new(document);
    session.set_picture_size(1000, 800);
    let proportions = vec![(first.companion, 1.25), (other.companion, 1.25)];
    session.know_proportions(proportions);
    let place = Rect {
        x: 1400.0,
        y: 200.0,
        width: 60.0,
        height: 40.0,
    };
    let options = Options::defaults(definition("rectangle").expect("a tool").options);
    session.add(Shape::new("rectangle", Geometry::Box(place), options));
    let pictures = [first.clone(), other.clone()];
    let mut save = |session: &EditSession| {
        let saved = fixture
            .library
            .save_annotations_with(id, session.document(), &pictures);
        saved.expect("saved");
        [&first, &other].map(|picture| fixture.kept(id, picture).is_file())
    };
    assert_eq!(save(&session), [true, false]);
    session.set_dressing(Some(beside(&other)));
    let text = session.document().to_json().expect("written");
    assert!(
        text.contains(&first.companion.to_string()),
        "its place is known"
    );
    assert_eq!(save(&session), [false, true]);
    session.set_dressing(None);
    assert_eq!(save(&session), [false, false]);
    session.set_dressing(Some(beside(&first)));
    assert_eq!(save(&session), [true, false]);
}
