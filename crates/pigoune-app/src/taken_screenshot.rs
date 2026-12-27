use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib;

#[derive(Debug, Clone)]
pub struct TakenScreenshot {
    path: PathBuf,
    content: glib::Bytes,
    folder: Option<PathBuf>,
}

impl TakenScreenshot {
    pub fn new(path: PathBuf, content: glib::Bytes) -> Self {
        Self {
            path,
            content,
            folder: None,
        }
    }

    pub fn also_searched_in(self, folder: Option<PathBuf>) -> Self {
        Self { folder, ..self }
    }

    pub fn delete(&self) -> bool {
        let given = self.path.as_path();
        !given.exists()
            || self.delete_copy(given)
            || self
                .in_the_chosen_folder()
                .iter()
                .any(|copy| self.delete_copy(copy))
    }

    fn in_the_chosen_folder(&self) -> Vec<PathBuf> {
        let (Some(folder), Some(name)) = (&self.folder, self.path.file_name()) else {
            return Vec::new();
        };
        let inside = fs::read_dir(folder).into_iter().flatten().flatten();
        let folders = inside.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
        std::iter::once(folder.join(name))
            .chain(folders.map(|entry| entry.path().join(name)))
            .collect()
    }

    fn delete_copy(&self, copy: &Path) -> bool {
        let is_this_one = fs::read(copy).is_ok_and(|content| content == self.content.as_ref());
        is_this_one && fs::remove_file(copy).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use gtk::glib;

    use super::TakenScreenshot;

    struct Place {
        root: PathBuf,
        given: PathBuf,
        folder: PathBuf,
    }

    impl Place {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("pigoune-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let folder = root.join("Screenshots");
            fs::create_dir_all(root.join("portal")).expect("created");
            fs::create_dir_all(&folder).expect("created");
            Self {
                given: root.join("portal/shot.png"),
                folder,
                root,
            }
        }

        fn write(&self, path: &Path, content: &[u8]) {
            fs::write(path, content).expect("written");
            assert!(path.starts_with(&self.root));
        }

        fn taken(&self) -> TakenScreenshot {
            TakenScreenshot::new(self.given.clone(), glib::Bytes::from_static(b"pixels"))
        }

        fn protect_the_given_file(&self, protected: bool) {
            let mode = if protected { 0o500 } else { 0o700 };
            let portal = self.given.parent().expect("a folder");
            fs::set_permissions(portal, fs::Permissions::from_mode(mode)).expect("changed");
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            self.protect_the_given_file(false);
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn the_file_of_the_screenshot_is_deleted() {
        let place = Place::new("taken-plain");
        place.write(&place.given, b"pixels");
        assert!(place.taken().delete());
        assert!(!place.given.exists());
        assert!(place.taken().delete(), "nothing is left to delete");
    }

    #[test]
    fn a_file_that_is_not_this_screenshot_is_never_deleted() {
        let place = Place::new("taken-other");
        let namesake = place.folder.join("shot.png");
        place.write(&place.given, b"another picture");
        place.write(&namesake, b"a third one");

        let taken = place.taken().also_searched_in(Some(place.folder.clone()));

        assert!(!taken.delete());
        assert!(place.given.exists());
        assert!(namesake.exists());
    }

    #[test]
    fn a_protected_file_is_found_in_the_chosen_folder() {
        let place = Place::new("taken-folder");
        let original = place.folder.join("shot.png");
        let neighbour = place.folder.join("shot 2.png");
        place.write(&place.given, b"pixels");
        place.write(&original, b"pixels");
        place.write(&neighbour, b"pixels");
        place.protect_the_given_file(true);

        assert!(!place.taken().delete(), "no folder was chosen");
        assert!(original.exists());

        let taken = place.taken().also_searched_in(Some(place.folder.clone()));
        assert!(taken.delete());
        assert!(!original.exists());
        assert!(neighbour.exists(), "only the file of that name is deleted");
    }

    #[test]
    fn the_folder_above_the_screenshots_can_be_chosen_too() {
        let place = Place::new("taken-above");
        let original = place.folder.join("shot.png");
        let namesake = place.root.join("shot.png");
        place.write(&place.given, b"pixels");
        place.write(&original, b"pixels");
        place.write(&namesake, b"another picture");
        place.protect_the_given_file(true);

        let taken = place.taken().also_searched_in(Some(place.root.clone()));

        assert!(taken.delete());
        assert!(!original.exists());
        assert!(namesake.exists());
    }
}
