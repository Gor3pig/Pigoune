use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use gtk::glib;
use pigoune_core::CompanionPicture;
use pigoune_core::annotations::AnnotationDocument;

const FOLDER_NAME: &str = "capture-draft";
const ORIGINAL_NAME: &str = "original.png";
const DOCUMENT_NAME: &str = "document.json";
const UNFINISHED_NAME: &str = "document.json.unfinished";
const UNFINISHED_ORIGINAL_NAME: &str = "original.png.unfinished";
const UNFINISHED_COMPANION_NAME: &str = "companion.unfinished";
const OWNER_ONLY: u32 = 0o700;

fn write_whole(file: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(file)?;
    file.write_all(content)?;
    file.sync_all()
}

pub fn create_private_folder(folder: &Path) -> io::Result<()> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::DirBuilder::new().mode(OWNER_ONLY).create(folder)?;
    if let Some(parent) = folder.parent()
        && let Ok(parent) = fs::File::open(parent)
    {
        let _ = parent.sync_all();
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Draft {
    folder: PathBuf,
}

impl Draft {
    pub fn standard() -> Self {
        Self::at(glib::user_data_dir().join("pigoune").join(FOLDER_NAME))
    }

    pub fn previous_location() -> Self {
        Self::at(glib::user_cache_dir().join("pigoune").join(FOLDER_NAME))
    }

    pub fn has_content(&self) -> bool {
        fs::read_dir(&self.folder).is_ok_and(|mut entries| entries.next().is_some())
    }

    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn clear(&self) {
        let _ = fs::remove_dir_all(&self.folder);
    }

    pub fn store_original(&self, png: &[u8]) -> io::Result<()> {
        self.write_atomically(UNFINISHED_ORIGINAL_NAME, ORIGINAL_NAME, png)
    }

    pub fn original_alone(&self) -> Option<(PathBuf, AnnotationDocument)> {
        let original = self.folder.join(ORIGINAL_NAME);
        (self.has_original() && !self.is_out_of_reach())
            .then(|| (original, AnnotationDocument::default()))
    }

    pub fn has_original(&self) -> bool {
        self.folder.join(ORIGINAL_NAME).is_file()
    }

    pub fn can_be_resumed_with(&self, png: &[u8]) -> bool {
        self.load()
            .is_some_and(|(original, _)| fs::read(original).is_ok_and(|kept| kept == png))
    }

    pub fn store_document(&self, document: &AnnotationDocument) -> io::Result<()> {
        let json = document.to_json().map_err(io::Error::other)?;
        self.write_atomically(UNFINISHED_NAME, DOCUMENT_NAME, json.as_bytes())
    }

    pub fn store_beside(&self, name: &str, content: &[u8]) -> io::Result<()> {
        self.write_atomically(UNFINISHED_NAME, name, content)
    }

    pub fn document_alone(&self) -> Option<AnnotationDocument> {
        let json = fs::read_to_string(self.folder.join(DOCUMENT_NAME)).ok()?;
        AnnotationDocument::from_json(&json).ok()
    }

    pub fn store_companion(&self, picture: &CompanionPicture) -> io::Result<()> {
        let name = picture.companion.file_name();
        if self.folder.join(&name).is_file() {
            return Ok(());
        }
        self.write_atomically(UNFINISHED_COMPANION_NAME, &name, &picture.content)
    }

    fn write_atomically(&self, unfinished: &str, name: &str, content: &[u8]) -> io::Result<()> {
        match create_private_folder(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                fs::set_permissions(&self.folder, fs::Permissions::from_mode(OWNER_ONLY))?;
            }
            created => created?,
        }
        let partial = self.folder.join(unfinished);
        let written = write_whole(&partial, content)
            .and_then(|()| fs::rename(&partial, self.folder.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
        written?;
        if let Ok(folder) = fs::File::open(&self.folder) {
            let _ = folder.sync_all();
        }
        Ok(())
    }

    pub fn is_out_of_reach(&self) -> bool {
        [ORIGINAL_NAME, DOCUMENT_NAME].iter().any(|name| {
            fs::File::open(self.folder.join(name))
                .is_err_and(|error| error.kind() != io::ErrorKind::NotFound)
        })
    }

    pub fn load(&self) -> Option<(PathBuf, AnnotationDocument)> {
        let original = self.folder.join(ORIGINAL_NAME);
        if !original.is_file() {
            return None;
        }
        Some((original, self.document_alone()?))
    }

    #[cfg(test)]
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};

    use pigoune_core::annotations::{
        AnnotationDocument, AnnotationObject, Geometry, Options, Rect, Shape,
    };

    use super::Draft;

    fn fresh() -> Draft {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "pigoune-draft-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let draft = Draft::at(folder);
        draft.clear();
        draft
    }

    fn document() -> AnnotationDocument {
        let shape = Shape::new(
            "blur",
            Geometry::Box(Rect {
                x: 1.0,
                y: 2.0,
                width: 30.0,
                height: 40.0,
            }),
            Options::new(),
        );
        AnnotationDocument::new(None, vec![AnnotationObject::new(1, shape)])
    }

    #[test]
    fn only_a_whole_draft_of_the_same_original_can_be_resumed() {
        let draft = fresh();
        assert!(!draft.can_be_resumed_with(b"pixels"));
        draft.store_original(b"pixels").expect("stored");
        assert!(!draft.can_be_resumed_with(b"pixels"), "half of a draft");
        draft.store_document(&document()).expect("stored");
        assert!(draft.can_be_resumed_with(b"pixels"));
        assert!(!draft.can_be_resumed_with(b"others"));
        draft.clear();
        assert!(!draft.can_be_resumed_with(b"pixels"));
    }

    #[test]
    fn an_original_without_a_readable_document_is_still_offered() {
        let draft = fresh();
        assert!(draft.original_alone().is_none());
        draft.store_original(b"pixels").expect("stored");
        assert!(draft.load().is_none());
        let (original, document) = draft.original_alone().expect("an original");
        assert_eq!(std::fs::read(original).expect("readable"), b"pixels");
        assert_eq!(document, AnnotationDocument::default());
        std::fs::write(draft.folder().join("document.json"), "not json").expect("damaged");
        assert!(draft.original_alone().is_some(), "the picture is not lost");
        draft.clear();
    }

    #[test]
    fn the_picture_of_a_background_is_kept_with_the_draft() {
        use pigoune_core::CompanionPicture;
        use pigoune_core::annotations::{Companion, CompanionFormat};
        let draft = fresh();
        let content = b"a reduced copy".to_vec();
        let companion = Companion::of(&content, CompanionFormat::Jpeg);
        let picture = CompanionPicture { companion, content };
        draft.store_companion(&picture).expect("stored");
        draft.store_companion(&picture).expect("already there");
        let file = pigoune_core::companion_path(draft.folder(), companion);
        assert_eq!(std::fs::read(file).expect("kept"), picture.content);
        draft.clear();
        assert!(!draft.has_content());
    }

    #[test]
    fn a_failed_write_leaves_no_unfinished_file_behind() {
        let draft = fresh();
        draft.store_original(b"png").expect("stored");
        let obstacle = draft.folder().join("document.json");
        std::fs::create_dir(&obstacle).expect("an obstacle");
        std::fs::write(obstacle.join("inside"), "full").expect("not empty");
        draft.store_document(&document()).expect_err("refused");
        let left = std::fs::read_dir(draft.folder()).expect("listed").count();
        assert_eq!(left, 2, "the original and the obstacle");
        draft.clear();
    }

    #[test]
    fn nothing_is_loaded_before_anything_is_stored() {
        assert!(fresh().load().is_none());
    }

    #[test]
    fn a_stored_draft_comes_back_with_its_document_and_its_image() {
        let draft = fresh();
        draft.store_original(b"png bytes").unwrap();
        draft.store_document(&document()).unwrap();

        let (original, loaded) = draft.load().expect("a draft");

        assert_eq!(std::fs::read(original).unwrap(), b"png bytes");
        assert_eq!(loaded, document());
        draft.clear();
    }

    #[test]
    fn a_draft_without_its_image_or_its_document_is_not_offered() {
        let draft = fresh();
        draft.store_document(&document()).unwrap();
        assert!(draft.load().is_none());
        draft.store_original(b"png").unwrap();
        std::fs::write(draft.folder().join("document.json"), "not json").unwrap();
        assert!(draft.load().is_none());
        draft.clear();
    }

    #[test]
    fn a_draft_folder_has_content_only_once_something_was_stored() {
        let draft = fresh();
        assert!(!draft.has_content());
        draft.store_document(&document()).unwrap();
        assert!(draft.has_content());
        draft.clear();
        assert!(!draft.has_content());
    }

    #[test]
    fn only_the_owner_can_look_into_a_draft_even_an_older_one() {
        let mode = |draft: &Draft| {
            let metadata = std::fs::metadata(draft.folder()).expect("a folder");
            metadata.permissions().mode() & 0o777
        };
        let new = fresh();
        new.store_original(b"png").expect("stored");
        assert_eq!(mode(&new), 0o700);

        let older = fresh();
        std::fs::create_dir_all(older.folder()).expect("created");
        std::fs::set_permissions(older.folder(), std::fs::Permissions::from_mode(0o755))
            .expect("opened to everyone");
        older.store_document(&document()).expect("stored");
        assert_eq!(mode(&older), 0o700);

        new.clear();
        older.clear();
    }

    #[test]
    fn clearing_removes_the_whole_draft() {
        let draft = fresh();
        draft.store_original(b"png").unwrap();
        draft.store_document(&document()).unwrap();
        draft.clear();
        assert!(draft.load().is_none());
        assert!(!draft.folder().exists());
    }

    #[test]
    fn a_newer_document_replaces_the_older_one() {
        let draft = fresh();
        draft.store_original(b"png").unwrap();
        draft
            .store_document(&AnnotationDocument::default())
            .unwrap();
        draft.store_document(&document()).unwrap();
        assert_eq!(draft.load().unwrap().1, document());
        draft.clear();
    }
}
