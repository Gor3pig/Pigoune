use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib;
use pigoune_core::annotations::AnnotationDocument;
use pigoune_core::{Asset, AssetId, CompanionPicture};

use crate::capture_draft::Draft;

const FOLDER_NAME: &str = "annotation-drafts";
const ORIGIN_NAME: &str = "origin.ini";
const GROUP: &str = "Origin";
const LIBRARY: &str = "library";
const ASSET: &str = "asset";
const CONTENT: &str = "content";
const SAVED: &str = "saved";

#[derive(Debug, Clone)]
struct Origin {
    library: String,
    asset: AssetId,
    content_hash: String,
    saved: AnnotationDocument,
}

impl Origin {
    fn is_about(&self, asset: AssetId, content_hash: &str, saved: &AnnotationDocument) -> bool {
        self.asset == asset && self.content_hash == content_hash && self.saved == *saved
    }

    fn to_text(&self) -> Option<String> {
        let keys = glib::KeyFile::new();
        keys.set_string(GROUP, LIBRARY, &self.library);
        keys.set_string(GROUP, ASSET, &self.asset.to_string());
        keys.set_string(GROUP, CONTENT, &self.content_hash);
        keys.set_string(GROUP, SAVED, &self.saved.to_json().ok()?);
        Some(keys.to_data().to_string())
    }

    fn read(folder: &Path) -> Option<Self> {
        let text = fs::read_to_string(folder.join(ORIGIN_NAME)).ok()?;
        let keys = glib::KeyFile::new();
        keys.load_from_data(&text, glib::KeyFileFlags::NONE).ok()?;
        Some(Self {
            library: keys.string(GROUP, LIBRARY).ok()?.to_string(),
            asset: AssetId::parse(&keys.string(GROUP, ASSET).ok()?)?,
            content_hash: keys.string(GROUP, CONTENT).ok()?.to_string(),
            saved: AnnotationDocument::from_json(&keys.string(GROUP, SAVED).ok()?).ok()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ItemDraft {
    folder: PathBuf,
    origin: Origin,
}

impl ItemDraft {
    pub fn of(library: &Path, asset: &Asset, saved: &AnnotationDocument) -> Self {
        Self::among(&standard_folder(), library, asset, saved)
    }

    fn among(all: &Path, library: &Path, asset: &Asset, saved: &AnnotationDocument) -> Self {
        let origin = Origin {
            library: library.to_string_lossy().into_owned(),
            asset: asset.id,
            content_hash: asset.content_hash.clone(),
            saved: saved.clone(),
        };
        Self {
            folder: folder_for(all, &origin),
            origin,
        }
    }

    pub fn waiting() -> Vec<Self> {
        Self::waiting_among(&standard_folder())
    }

    fn waiting_among(all: &Path) -> Vec<Self> {
        let mut found: Vec<Self> = fs::read_dir(all)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let folder = entry.path();
                let origin = Origin::read(&folder)?;
                Some(Self { folder, origin })
            })
            .collect();
        found.sort_by_key(|draft| draft.origin.asset);
        found
    }

    pub fn was_made_in(&self, library: &Path) -> bool {
        self.origin.library == library.to_string_lossy()
    }

    pub fn asset(&self) -> AssetId {
        self.origin.asset
    }

    pub fn is_still_about(&self, asset: &Asset, saved: &AnnotationDocument) -> bool {
        self.origin.is_about(asset.id, &asset.content_hash, saved) && self.kept().is_some()
    }

    pub fn keep(&self, document: &AnnotationDocument, pictures: &[CompanionPicture]) {
        if self
            .kept()
            .is_some_and(|kept| kept.same_content_as(document))
        {
            return;
        }
        let draft = self.draft();
        let Some(origin) = self.origin.to_text() else {
            return;
        };
        let is_kept = draft.store_beside(ORIGIN_NAME, origin.as_bytes()).is_ok();
        for picture in pictures {
            let _ = draft.store_companion(picture);
        }
        if is_kept {
            let _ = draft.store_document(document);
        }
    }

    pub fn kept(&self) -> Option<AnnotationDocument> {
        let wanted = &self.origin;
        Origin::read(&self.folder)?
            .is_about(wanted.asset, &wanted.content_hash, &wanted.saved)
            .then(|| self.draft().document_alone())
            .flatten()
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn forget(&self) {
        self.draft().clear();
    }

    fn draft(&self) -> Draft {
        Draft::at(self.folder.clone())
    }
}

fn folder_for(all: &Path, wanted: &Origin) -> PathBuf {
    let usual = all.join(wanted.asset.to_string());
    let known = ItemDraft::waiting_among(all)
        .into_iter()
        .filter(|draft| draft.origin.asset == wanted.asset)
        .map(|draft| {
            let is_ours = draft.origin.library == wanted.library;
            let is_about = draft
                .origin
                .is_about(wanted.asset, &wanted.content_hash, &wanted.saved);
            (is_about, is_ours, draft.folder)
        })
        .filter(|(is_about, is_ours, _)| *is_about || *is_ours)
        .max();
    if let Some((_, _, folder)) = known {
        return folder;
    }
    let mut folder = usual.clone();
    let mut number = 2_u32;
    while Origin::read(&folder).is_some() {
        folder = usual.with_file_name(format!("{}-{number}", wanted.asset));
        number += 1;
    }
    folder
}

fn standard_folder() -> PathBuf {
    glib::user_data_dir().join("pigoune").join(FOLDER_NAME)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    use pigoune_core::annotations::{
        AnnotationDocument, AnnotationObject, Geometry, Options, Rect, Shape,
    };
    use pigoune_core::{Asset, AssetFormat, AssetId};

    use super::ItemDraft;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            Self(std::env::temp_dir().join(format!(
                "pigoune-item-drafts-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            )))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn numbered(number: u8) -> AssetId {
        AssetId::parse(&format!("00000000-0000-7000-8000-0000000000{number:02}")).expect("an id")
    }

    fn asset(number: u8, content_hash: &str) -> Asset {
        Asset {
            id: numbered(number),
            display_name: "Rocket".to_owned(),
            original_file_name: "rocket.png".to_owned(),
            stored_path: PathBuf::from("originals/rocket.png"),
            format: AssetFormat::Png,
            dimensions: None,
            byte_size: 1,
            content_hash: content_hash.to_owned(),
            is_animated: false,
            embedded_sizes: Vec::new(),
            added_at_unix_ms: 0,
            file_created_at_unix_ms: None,
            file_modified_at_unix_ms: None,
            trashed_at_unix_ms: None,
            is_favorite: false,
            note: String::new(),
            source_url: String::new(),
            license: String::new(),
            author: String::new(),
            colors: Vec::new(),
        }
    }

    fn with_a_box(x: f32) -> AnnotationDocument {
        let place = Rect {
            x,
            y: 2.0,
            width: 30.0,
            height: 40.0,
        };
        let shape = Shape::new("rectangle", Geometry::Box(place), Options::new());
        AnnotationDocument::new(None, vec![AnnotationObject::new(1, shape)])
    }

    const LIBRARY: &str = "/pictures/it's = [mine]; ok";

    #[test]
    fn a_draft_comes_back_only_for_the_same_image_and_the_same_saved_work() {
        let folder = Folder::new();
        let library = Path::new(LIBRARY);
        let (image, saved) = (asset(7, "abc"), with_a_box(1.0));
        let draft = ItemDraft::among(&folder.0, library, &image, &saved);
        assert!(draft.kept().is_none());
        draft.keep(&with_a_box(9.0), &[]);
        assert_eq!(draft.kept(), Some(with_a_box(9.0)));
        draft.keep(&with_a_box(12.0), &[]);
        assert_eq!(draft.kept(), Some(with_a_box(12.0)));

        let moved = Path::new("/elsewhere");
        let after_a_move = ItemDraft::among(&folder.0, moved, &image, &saved);
        assert!(after_a_move.kept().is_some(), "the library may be renamed");
        for (image, saved) in [
            (asset(8, "abc"), with_a_box(1.0)),
            (asset(7, "xyz"), with_a_box(1.0)),
            (asset(7, "abc"), with_a_box(2.0)),
        ] {
            let other = ItemDraft::among(&folder.0, library, &image, &saved);
            assert!(other.kept().is_none());
        }
        assert!(draft.kept().is_some(), "looking does not remove anything");
    }

    #[test]
    fn the_drafts_are_found_and_forgotten_one_by_one() {
        let folder = Folder::new();
        let library = Path::new(LIBRARY);
        let nothing = AnnotationDocument::default();
        assert!(ItemDraft::waiting_among(&folder.0).is_empty());
        for number in [9, 3] {
            ItemDraft::among(&folder.0, library, &asset(number, "abc"), &nothing)
                .keep(&with_a_box(4.0), &[]);
        }
        std::fs::create_dir(folder.0.join("something else")).expect("created");
        let found = ItemDraft::waiting_among(&folder.0);
        let assets: Vec<_> = found.iter().map(ItemDraft::asset).collect();
        assert_eq!(assets, [numbered(3), numbered(9)]);
        assert!(found[0].was_made_in(library) && !found[0].was_made_in(Path::new("/elsewhere")));
        assert!(found[0].is_still_about(&asset(3, "abc"), &nothing));
        assert!(!found[0].is_still_about(&asset(3, "abc"), &with_a_box(1.0)));
        assert!(!found[0].is_still_about(&asset(3, "xyz"), &nothing));
        found[0].forget();
        assert_eq!(ItemDraft::waiting_among(&folder.0).len(), 1);
    }

    #[test]
    fn a_copy_of_the_library_never_removes_the_draft_of_the_other_one() {
        let folder = Folder::new();
        let (library, copy) = (Path::new(LIBRARY), Path::new("/copy"));
        let (image, nothing) = (asset(7, "abc"), AnnotationDocument::default());
        let draft = ItemDraft::among(&folder.0, library, &image, &nothing);
        draft.keep(&with_a_box(9.0), &[]);

        let other = ItemDraft::among(&folder.0, copy, &image, &with_a_box(1.0));
        assert!(other.kept().is_none());
        other.forget();
        assert_eq!(draft.kept(), Some(with_a_box(9.0)));
        other.keep(&with_a_box(5.0), &[]);
        assert_eq!(draft.kept(), Some(with_a_box(9.0)));
        let again = ItemDraft::among(&folder.0, copy, &image, &with_a_box(1.0));
        assert_eq!(again.kept(), Some(with_a_box(5.0)));
        assert_eq!(ItemDraft::waiting_among(&folder.0).len(), 2);
        again.forget();
        assert_eq!(draft.kept(), Some(with_a_box(9.0)));

        let later = ItemDraft::among(&folder.0, library, &image, &with_a_box(2.0));
        later.keep(&with_a_box(3.0), &[]);
        assert!(draft.kept().is_none(), "an outdated draft is replaced");
        assert_eq!(ItemDraft::waiting_among(&folder.0).len(), 1);
    }

    #[test]
    fn half_of_a_draft_is_not_offered() {
        let folder = Folder::new();
        let library = Path::new(LIBRARY);
        let nothing = AnnotationDocument::default();
        let draft = ItemDraft::among(&folder.0, library, &asset(1, "abc"), &nothing);
        draft.keep(&with_a_box(4.0), &[]);
        std::fs::write(draft.folder().join("document.json"), "half").expect("damaged");
        assert!(draft.kept().is_none());
        draft.keep(&with_a_box(4.0), &[]);
        std::fs::write(draft.folder().join("origin.ini"), "half").expect("damaged");
        assert!(draft.kept().is_none());
        assert!(ItemDraft::waiting_among(&folder.0).is_empty());
    }
}
