use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};

use gtk::{gio, glib};

const PORTAL_BUS_NAME: &str = "org.freedesktop.portal.Documents";
const PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/documents";
const PORTAL_INTERFACE: &str = "org.freedesktop.portal.Documents";
const PORTAL_TIMEOUT_MS: i32 = 1000;
const DOCUMENTS_MOUNT_NAME: &str = "doc";
const DOCUMENTS_INSIDE_FLATPAK: &str = "/run/flatpak/doc";

thread_local! {
    static KNOWN_HOST_PATHS: RefCell<HashMap<PathBuf, PathBuf>> = RefCell::new(HashMap::new());
}

#[must_use]
pub fn documents_mount() -> PathBuf {
    glib::user_runtime_dir().join(DOCUMENTS_MOUNT_NAME)
}

#[must_use]
pub fn known_everywhere(path: &Path) -> PathBuf {
    known_through(path, &documents_mount())
}

fn known_through(path: &Path, mount: &Path) -> PathBuf {
    path.strip_prefix(DOCUMENTS_INSIDE_FLATPAK)
        .map_or_else(|_| path.to_path_buf(), |inside| mount.join(inside))
}

#[must_use]
pub fn shown_path(path: &Path) -> PathBuf {
    let path = &known_everywhere(path);
    let Some(document) = DocumentPath::within(path, &documents_mount()) else {
        return path.clone();
    };
    if let Some(known) = KNOWN_HOST_PATHS.with_borrow(|known| known.get(path).cloned()) {
        return known;
    }
    let shown = host_document_path(&document.id)
        .map_or_else(|| path.clone(), |host| document.placed_in(&host));
    KNOWN_HOST_PATHS.with_borrow_mut(|known| known.insert(path.clone(), shown.clone()));
    shown
}

#[must_use]
pub fn true_path(path: &Path) -> Option<PathBuf> {
    true_path_beside(path, &documents_mount(), host_document_path)
}

fn true_path_beside(
    path: &Path,
    mount: &Path,
    host_of: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let path = &known_through(path, mount);
    if !path.starts_with(mount) {
        return Some(path.clone());
    }
    let document = DocumentPath::within(path, mount)?;
    let host = host_of(&document.id).filter(|host| host.is_absolute())?;
    Some(document.placed_in(&host))
}

#[must_use]
pub fn shown_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|path| shown_path(Path::new(path)).to_string_lossy().into_owned())
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
struct DocumentPath {
    id: String,
    inside: PathBuf,
}

impl DocumentPath {
    fn within(path: &Path, mount: &Path) -> Option<Self> {
        let mut components = path.strip_prefix(mount).ok()?.components();
        let Some(Component::Normal(id)) = components.next() else {
            return None;
        };
        let Some(Component::Normal(_document_name)) = components.next() else {
            return None;
        };
        Some(Self {
            id: id.to_str()?.to_owned(),
            inside: components.as_path().to_path_buf(),
        })
    }

    fn placed_in(&self, host: &Path) -> PathBuf {
        host.components().chain(self.inside.components()).collect()
    }
}

fn host_document_path(id: &str) -> Option<PathBuf> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = bus
        .call_sync(
            Some(PORTAL_BUS_NAME),
            PORTAL_OBJECT_PATH,
            PORTAL_INTERFACE,
            "GetHostPaths",
            Some(&(vec![id],).into()),
            Some(glib::VariantTy::new("(a{say})").ok()?),
            gio::DBusCallFlags::NONE,
            PORTAL_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (paths,) = reply.get::<(HashMap<String, Vec<u8>>,)>()?;
    paths.get(id).map(|bytes| path_from_bytes(bytes))
}

fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    let without_terminator = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    PathBuf::from(OsString::from_vec(without_terminator.to_vec()))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{DocumentPath, known_through, path_from_bytes, true_path_beside};

    const MOUNT: &str = "/run/user/1000/doc";

    #[test]
    fn a_document_path_names_its_portal_document() {
        assert_eq!(
            DocumentPath::within(
                Path::new("/run/user/1000/doc/a1b2/Logos.pigoune"),
                Path::new(MOUNT)
            ),
            Some(DocumentPath {
                id: "a1b2".to_owned(),
                inside: PathBuf::new(),
            })
        );
    }

    #[test]
    fn a_path_inside_a_document_keeps_its_inner_part() {
        assert_eq!(
            DocumentPath::within(
                Path::new("/run/user/1000/doc/a1b2/Documents/Logos.pigoune"),
                Path::new(MOUNT)
            ),
            Some(DocumentPath {
                id: "a1b2".to_owned(),
                inside: PathBuf::from("Logos.pigoune"),
            })
        );
    }

    #[test]
    fn an_ordinary_path_is_not_a_document() {
        assert_eq!(
            DocumentPath::within(Path::new("/srv/graphics/Logos.pigoune"), Path::new(MOUNT)),
            None
        );
        assert_eq!(
            DocumentPath::within(Path::new("/run/user/1000/doc/a1b2"), Path::new(MOUNT)),
            None
        );
    }

    #[test]
    fn a_true_path_is_never_guessed() {
        let mount = Path::new(MOUNT);
        let host = |id: &str| (id == "a1b2").then(|| PathBuf::from("/srv/Pictures/shot.png"));
        let of = |path: &str| true_path_beside(Path::new(path), mount, host);
        let expected = Some(PathBuf::from("/srv/Pictures/shot.png"));

        assert_eq!(of("/srv/Pictures/shot.png"), expected);
        let given = of("/run/user/1000/doc/a1b2/shot.png").expect("known");
        assert_eq!(given.as_os_str(), "/srv/Pictures/shot.png");
        assert_eq!(of("/run/user/1000/doc/unknown/shot.png"), None);
        assert_eq!(of("/run/user/1000/doc/a1b2"), None);
        assert_eq!(
            true_path_beside(Path::new("/run/user/1000/doc/a1b2/shot.png"), mount, |_| {
                Some(PathBuf::new())
            }),
            None
        );
    }

    #[test]
    fn both_addresses_of_the_documents_lead_to_the_same_true_path() {
        let folder = |_: &str| Some(PathBuf::from("/srv/Pictures/Screenshots"));
        for mount in [MOUNT, "/run/flatpak/doc"] {
            let chosen = Path::new(mount).join("a1b2/Screenshots");
            let shot = chosen.join("shot.png");
            let true_path = |path: &Path| true_path_beside(path, Path::new(MOUNT), folder);
            assert_eq!(
                true_path(&chosen),
                Some(PathBuf::from("/srv/Pictures/Screenshots"))
            );
            assert_eq!(
                true_path(&shot),
                Some(PathBuf::from("/srv/Pictures/Screenshots/shot.png"))
            );
            assert_eq!(
                true_path_beside(&shot, Path::new(MOUNT), |_| None),
                None,
                "a silent portal never makes {mount} a true path"
            );
        }
    }

    #[test]
    fn only_the_documents_of_the_sandbox_get_the_address_known_everywhere() {
        let known = |path: &str| known_through(Path::new(path), Path::new(MOUNT));
        assert_eq!(
            known("/run/flatpak/doc/a1b2/Logos.pigoune"),
            Path::new("/run/user/1000/doc/a1b2/Logos.pigoune")
        );
        for unchanged in [
            "/run/user/1000/doc/a1b2/Logos.pigoune",
            "/run/flatpak/documents/Logos.pigoune",
            "/srv/run/flatpak/doc/a1b2/Logos.pigoune",
        ] {
            assert_eq!(known(unchanged), Path::new(unchanged));
        }
    }

    #[test]
    fn a_true_path_inside_a_folder_keeps_its_inner_part() {
        assert_eq!(
            true_path_beside(
                Path::new("/run/user/1000/doc/a1b2/Pictures/Screenshots"),
                Path::new(MOUNT),
                |_| Some(PathBuf::from("/srv/Pictures"))
            ),
            Some(PathBuf::from("/srv/Pictures/Screenshots"))
        );
    }

    #[test]
    fn the_portal_path_loses_its_final_zero_byte() {
        assert_eq!(
            path_from_bytes(b"/srv/graphics/Logos.pigoune\0"),
            PathBuf::from("/srv/graphics/Logos.pigoune")
        );
        assert_eq!(
            path_from_bytes(b"/srv/graphics/Logos.pigoune"),
            PathBuf::from("/srv/graphics/Logos.pigoune")
        );
    }
}
