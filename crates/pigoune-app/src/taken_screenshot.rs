use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use gtk::{gio, glib};

use crate::host_path;

const LEAST_PRECISE_DISK: Duration = Duration::from_secs(2);
const OWNER_ONLY: u32 = 0o700;
const PASSING_PLACES: [&str; 3] = ["/tmp", "/var/tmp", "/run"];
const CACHE_FOLDER: &str = ".cache";
const MOST_NAMES_TRIED: u32 = 99;
const LONGEST_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    Gone,
    Kept,
    KeptIn(PathBuf),
    KeptReadOnly(PathBuf),
    KeptOnThisDisk,
    NotLocated,
    NotStoredYet,
    LeftToTheSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    Doubt,
    ReadOnly,
    NoLinks,
}

#[derive(Debug, Clone)]
pub struct TakenScreenshot {
    path: PathBuf,
    content: glib::Bytes,
    stamp: Option<Stamp>,
}

impl TakenScreenshot {
    pub fn read(path: PathBuf, asked: SystemTime) -> io::Result<Self> {
        let before = Stamp::of_a_plain_file(&path);
        let content = glib::Bytes::from_owned(fs::read(&path)?);
        let stamp = Stamp::of_a_plain_file(&path)
            .filter(|stamp| Some(*stamp) == before)
            .filter(|stamp| stamp.is_between(asked, SystemTime::now()));
        Ok(Self {
            path,
            content,
            stamp,
        })
    }

    pub fn content(&self) -> &glib::Bytes {
        &self.content
    }

    pub fn deletion(self, chosen: Option<PathBuf>) -> impl Future<Output = Fate> {
        let running = Running::start();
        let deletion = gio::spawn_blocking(move || {
            let _running = running;
            self.delete(chosen.as_deref())
        });
        async move { deletion.await.unwrap_or(Fate::Kept) }
    }

    fn delete(&self, chosen: Option<&Path>) -> Fate {
        self.delete_located(chosen, host_path::true_path)
    }

    fn delete_located(
        &self,
        chosen: Option<&Path>,
        true_path: impl Fn(&Path) -> Option<PathBuf>,
    ) -> Fate {
        if is_missing(&self.path) {
            return Fate::Gone;
        }
        match self.located(chosen, true_path) {
            Ok(place) => match self.delete_only_this_one(&place) {
                Ok(()) => Fate::Gone,
                Err(obstacle) => obstacle.fate_in(chosen),
            },
            Err(fate) => fate,
        }
    }

    fn located(
        &self,
        chosen: Option<&Path>,
        true_path: impl Fn(&Path) -> Option<PathBuf>,
    ) -> Result<PathBuf, Fate> {
        let original = true_path(&self.path).ok_or(Fate::NotLocated)?;
        if original == self.path {
            return Ok(original);
        }
        let reached = chosen.and_then(|chosen| {
            let folder = true_path(chosen)?;
            let inside = original.strip_prefix(folder).ok()?;
            is_a_plain_way_down(inside).then(|| chosen.join(inside))
        });
        reached.ok_or_else(|| where_it_stays(&original))
    }

    fn delete_only_this_one(&self, place: &Path) -> Result<(), Obstacle> {
        let stamp = self.recognized_at(place).ok_or(Obstacle::Doubt)?;
        let aside = Aside::next_to(place)?;
        aside.could_be_given_back(place)?;
        #[cfg(test)]
        tests::reach(tests::Step::Checked);
        if !aside.receive(place) {
            return Err(Obstacle::Doubt);
        }
        #[cfg(test)]
        tests::reach(tests::Step::SetAside);
        if self.is_proven_by(&aside.file, stamp) && aside.delete() {
            return Ok(());
        }
        aside.put_back(place);
        Err(Obstacle::Doubt)
    }

    fn is_proven_by(&self, file: &Path, stamp: Stamp) -> bool {
        let is_unchanged = || Stamp::of_a_plain_file(file) == Some(stamp);
        is_unchanged() && is_missing(&self.path) && self.has_the_content_of(file) && {
            #[cfg(test)]
            tests::reach(tests::Step::Compared);
            is_unchanged()
        }
    }

    fn recognized_at(&self, place: &Path) -> Option<Stamp> {
        let given = self.stamp?;
        let stamp = Stamp::of_a_plain_file(place)?;
        let is_the_given_one = if place == self.path {
            stamp == given
        } else {
            stamp.looks_like(given) && self.is_still_given()
        };
        (is_the_given_one && self.has_the_content_of(place)).then_some(stamp)
    }

    fn is_still_given(&self) -> bool {
        self.stamp.is_some() && Stamp::of_a_plain_file(&self.path) == self.stamp
    }

    fn has_the_content_of(&self, file: &Path) -> bool {
        fs::read(file).is_ok_and(|content| content == self.content.as_ref())
    }
}

impl Obstacle {
    fn fate_in(self, chosen: Option<&Path>) -> Fate {
        match (self, chosen) {
            (Self::NoLinks, _) => Fate::KeptOnThisDisk,
            (Self::ReadOnly, Some(folder)) => Fate::KeptReadOnly(folder.to_path_buf()),
            (Self::ReadOnly, None) | (Self::Doubt, _) => Fate::Kept,
        }
    }

    fn of_a_new_folder(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::ReadOnly,
            _ => Self::Doubt,
        }
    }

    fn of_a_link(error: &io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported => Self::NoLinks,
            _ => Self::Doubt,
        }
    }
}

static RUNNING: Mutex<u32> = Mutex::new(0);
static FINISHED: Condvar = Condvar::new();

struct Running;

impl Running {
    fn start() -> Self {
        *running() += 1;
        Self
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        *running() -= 1;
        FINISHED.notify_all();
    }
}

fn running() -> MutexGuard<'static, u32> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn wait_for_the_deletions() {
    let _ = FINISHED.wait_timeout_while(running(), LONGEST_WAIT, |running| *running > 0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: SystemTime,
}

impl Stamp {
    fn of_a_plain_file(path: &Path) -> Option<Self> {
        let metadata = fs::symlink_metadata(path).ok()?;
        let has_one_name = metadata.nlink() == 1;
        (metadata.is_file() && has_one_name).then_some(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            length: metadata.len(),
            modified: metadata.modified().ok()?,
        })
    }

    fn is_between(self, start: SystemTime, end: SystemTime) -> bool {
        self.modified + LEAST_PRECISE_DISK >= start && self.modified <= end + LEAST_PRECISE_DISK
    }

    fn looks_like(self, other: Self) -> bool {
        self.length == other.length && self.modified == other.modified
    }
}

struct Aside {
    folder: PathBuf,
    file: PathBuf,
}

impl Aside {
    fn next_to(place: &Path) -> Result<Self, Obstacle> {
        let name = format!("Pigoune {}", glib::uuid_string_random());
        let folder = place.parent().ok_or(Obstacle::Doubt)?.join(name);
        let file = folder.join(place.file_name().ok_or(Obstacle::Doubt)?);
        fs::DirBuilder::new()
            .mode(OWNER_ONLY)
            .create(&folder)
            .map_err(|error| Obstacle::of_a_new_folder(&error))?;
        Ok(Self { folder, file })
    }

    fn could_be_given_back(&self, place: &Path) -> Result<(), Obstacle> {
        let trial = fs::hard_link(place, &self.file)
            .map_err(|error| Obstacle::of_a_link(&error))
            .and_then(|()| self.delete_name().then_some(()).ok_or(Obstacle::Doubt));
        if trial.is_err() {
            self.close();
        }
        trial
    }

    fn receive(&self, place: &Path) -> bool {
        let is_received = fs::rename(place, &self.file).is_ok() || !is_missing(&self.file);
        if !is_received {
            self.close();
        }
        is_received
    }

    fn put_back(&self, place: &Path) {
        let is_a_folder = fs::symlink_metadata(&self.file).is_ok_and(|found| found.is_dir());
        let is_back = names_like(place).any(|name| {
            if is_a_folder {
                is_missing(&name) && fs::rename(&self.file, &name).is_ok()
            } else {
                fs::hard_link(&self.file, &name).is_ok()
            }
        });
        if is_back && is_a_folder {
            self.close();
        } else if is_back {
            self.delete();
        }
    }

    fn delete(&self) -> bool {
        let is_deleted = self.delete_name();
        if is_deleted {
            self.close();
        }
        is_deleted
    }

    fn delete_name(&self) -> bool {
        fs::remove_file(&self.file).is_ok()
    }

    fn close(&self) {
        let _ = fs::remove_dir(&self.folder);
    }
}

fn names_like(place: &Path) -> impl Iterator<Item = PathBuf> {
    let stem = place.file_stem().unwrap_or_default().to_os_string();
    let extension = place.extension().map(ToOwned::to_owned);
    let others = (2..=MOST_NAMES_TRIED).map(move |number| {
        let mut name = stem.clone();
        name.push(format!(" ({number})"));
        if let Some(extension) = &extension {
            name.push(".");
            name.push(extension);
        }
        place.with_file_name(name)
    });
    std::iter::once(place.to_path_buf()).chain(others)
}

fn is_missing(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

fn is_a_plain_way_down(inside: &Path) -> bool {
    inside.file_name().is_some()
        && inside
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn where_it_stays(original: &Path) -> Fate {
    let Some(folder) = original.parent() else {
        return Fate::Kept;
    };
    let is_a_cache = folder
        .components()
        .any(|component| component.as_os_str() == CACHE_FOLDER);
    if is_a_cache || PASSING_PLACES.iter().any(|place| folder.starts_with(place)) {
        Fate::LeftToTheSystem
    } else {
        Fate::KeptIn(folder.to_path_buf())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::fs::{self, Permissions};
    use std::io::{self, Write};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, SystemTime};

    use super::{Fate, Obstacle, TakenScreenshot};

    const EPERM: i32 = 1;
    const ENOENT: i32 = 2;
    const ENOSYS: i32 = 38;
    const EOPNOTSUPP: i32 = 95;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Step {
        Checked,
        SetAside,
        Compared,
    }

    type Interruption = Box<dyn Fn()>;

    thread_local! {
        static INTERRUPTION: RefCell<Option<(Step, Interruption)>> = const { RefCell::new(None) };
    }

    pub fn reach(step: Step) {
        let due = INTERRUPTION.with_borrow_mut(|planned| planned.take_if(|(at, _)| *at == step));
        if let Some((_, interruption)) = due {
            interruption();
        }
    }

    fn interrupt(step: Step, interruption: impl Fn() + 'static) {
        INTERRUPTION.set(Some((step, Box::new(interruption))));
    }

    struct Place {
        root: PathBuf,
        pictures: PathBuf,
        shot: PathBuf,
        asked: SystemTime,
    }

    impl Place {
        fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let root = std::env::temp_dir().join(format!(
                "pigoune-taken-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&root);
            let pictures = root.join("Pictures");
            fs::create_dir_all(pictures.join("Backup")).expect("created");
            let place = Self {
                shot: pictures.join("shot.png"),
                pictures,
                root,
                asked: SystemTime::now(),
            };
            write(&place.shot, "pixels");
            place
        }

        fn taken(&self) -> TakenScreenshot {
            self.taken_through(&self.shot)
        }

        fn taken_through(&self, path: &Path) -> TakenScreenshot {
            TakenScreenshot::read(path.to_path_buf(), self.asked).expect("read")
        }

        fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
            let mut found = BTreeMap::new();
            collect(&self.root, &mut found);
            found
        }

        fn contents(&self) -> Vec<String> {
            self.files()
                .into_values()
                .map(|content| String::from_utf8(content).expect("text"))
                .collect()
        }

        fn in_a_sandbox(&self) -> Sandbox<'_> {
            let portal = self.root.join("portal");
            fs::create_dir_all(portal.join("one")).expect("created");
            symlink(&self.pictures, portal.join("two")).expect("linked");
            Sandbox {
                place: self,
                given: portal.join("one/shot.png"),
                chosen: portal.join("two"),
            }
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    struct Sandbox<'a> {
        place: &'a Place,
        given: PathBuf,
        chosen: PathBuf,
    }

    impl Sandbox<'_> {
        fn delete(&self, original: &str, chosen: &str) -> Fate {
            let original = PathBuf::from(original.replace('~', &self.home()));
            let folder = PathBuf::from(chosen.replace('~', &self.home()));
            self.taken()
                .delete_located(Some(&self.chosen), |path| match path {
                    path if path == self.given => Some(original.clone()),
                    path if path == self.chosen => Some(folder.clone()),
                    path => Some(path.to_path_buf()),
                })
        }

        fn taken(&self) -> TakenScreenshot {
            let mut taken = self.place.taken();
            taken.path.clone_from(&self.given);
            write(&self.given, "pixels");
            let modified = fs::metadata(&self.place.shot)
                .and_then(|metadata| metadata.modified())
                .expect("a date");
            dated(&self.given, modified);
            taken.stamp = super::Stamp::of_a_plain_file(&self.given);
            taken
        }

        fn home(&self) -> String {
            self.place.root.to_str().expect("a path").to_owned()
        }

        fn gives_the_file_it_deletes(&self) {
            let given = self.given.clone();
            interrupt(Step::SetAside, move || {
                fs::remove_file(&given).expect("the portal gave this very file");
            });
        }
    }

    fn collect(folder: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(folder).expect("a folder").flatten() {
            let kind = entry.file_type().expect("a kind");
            if kind.is_dir() {
                collect(&entry.path(), found);
            } else if kind.is_file() {
                found.insert(entry.path(), fs::read(entry.path()).expect("readable"));
            }
        }
    }

    fn write(path: &Path, content: &str) {
        fs::write(path, content).expect("written");
    }

    fn dated(path: &Path, modified: SystemTime) {
        fs::File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(modified))
            .expect("dated");
    }

    #[test]
    fn only_the_file_of_the_screenshot_is_deleted() {
        let place = Place::new();
        write(&place.pictures.join("shot 2.png"), "pixels");
        write(&place.pictures.join("Backup/shot.png"), "pixels");
        write(&place.root.join("shot.png"), "pixels");
        let mut expected = place.files();
        expected.remove(&place.shot);

        let taken = place.taken();

        assert_eq!(taken.delete(None), Fate::Gone);
        assert_eq!(place.files(), expected);
        assert_eq!(taken.delete(None), Fate::Gone, "nothing is left to delete");
        assert_eq!(place.files(), expected);
        let folders = fs::read_dir(&place.pictures).expect("a folder").count();
        assert_eq!(folders, 2, "no folder is left behind");
    }

    #[test]
    fn a_file_older_than_the_request_is_never_deleted() {
        let place = Place::new();
        dated(&place.shot, place.asked - Duration::from_secs(3));
        assert_eq!(place.taken().delete(None), Fate::Kept);
        assert!(place.shot.exists());

        dated(&place.shot, place.asked + Duration::from_secs(3600));
        assert_eq!(place.taken().delete(None), Fate::Kept);
        assert!(place.shot.exists());

        dated(&place.shot, place.asked - Duration::from_secs(1));
        assert_eq!(place.taken().delete(None), Fate::Gone);
    }

    #[test]
    fn a_file_changed_since_it_was_read_is_never_deleted() {
        let place = Place::new();
        let taken = place.taken();
        let read = fs::metadata(&place.shot)
            .and_then(|metadata| metadata.modified())
            .expect("a date");
        write(&place.shot, "PIXELS");
        dated(&place.shot, read);
        assert_eq!(taken.delete(None), Fate::Kept);
        assert_eq!(place.contents(), ["PIXELS"]);
    }

    #[test]
    fn the_same_picture_written_again_by_someone_else_is_never_deleted() {
        let place = Place::new();
        let taken = place.taken();
        write(&place.root.join("copy"), "pixels");
        fs::rename(place.root.join("copy"), &place.shot).expect("replaced");
        assert_eq!(taken.delete(None), Fate::Kept);
        assert!(place.shot.exists());
    }

    #[test]
    fn links_and_shared_files_are_never_deleted() {
        let place = Place::new();
        let link = place.pictures.join("link.png");
        symlink(&place.shot, &link).expect("linked");
        assert_eq!(place.taken_through(&link).delete(None), Fate::Kept);
        assert!(link.is_symlink() && place.shot.exists());

        let taken = place.taken();
        fs::hard_link(&place.shot, place.pictures.join("same.png")).expect("linked");
        assert_eq!(taken.delete(None), Fate::Kept);
        assert_eq!(place.taken().delete(None), Fate::Kept);
        assert!(place.shot.exists());
    }

    #[test]
    fn a_folder_put_in_its_place_is_never_deleted() {
        let place = Place::new();
        let taken = place.taken();
        fs::remove_file(&place.shot).expect("removed");
        fs::create_dir(&place.shot).expect("created");
        write(&place.shot.join("inside.png"), "pixels");
        assert_eq!(taken.delete(None), Fate::Kept);
        assert_eq!(place.contents(), ["pixels"]);
    }

    #[test]
    fn a_file_put_in_its_place_at_the_last_moment_is_given_back() {
        let place = Place::new();
        let taken = place.taken();
        let newcomer = place.root.join("newcomer");
        write(&newcomer, "precious");
        let shot = place.shot.clone();
        interrupt(Step::Checked, move || {
            fs::rename(&newcomer, &shot).expect("replaced");
        });

        assert_eq!(taken.delete(None), Fate::Kept);

        assert_eq!(fs::read(&place.shot).expect("given back"), b"precious");
        assert_eq!(place.files().len(), 1);
        assert_eq!(fs::read_dir(&place.pictures).expect("a folder").count(), 2);
    }

    #[test]
    fn giving_a_file_back_never_overwrites_another_one() {
        let place = Place::new();
        let taken = place.taken();
        let shot = place.shot.clone();
        let newcomer = place.root.join("newcomer");
        write(&newcomer, "precious");
        interrupt(Step::Checked, move || {
            fs::rename(&newcomer, &shot).expect("replaced");
            let shot = shot.clone();
            interrupt(Step::SetAside, move || write(&shot, "precious too"));
        });

        assert_eq!(taken.delete(None), Fate::Kept);

        assert_eq!(fs::read(&place.shot).expect("kept"), b"precious too");
        let mut contents = place.contents();
        contents.sort();
        assert_eq!(contents, ["precious", "precious too"]);
        let beside = place.pictures.join("shot (2).png");
        assert_eq!(fs::read(beside).expect("beside"), b"precious");
        assert_eq!(fs::read_dir(&place.pictures).expect("a folder").count(), 3);
    }

    #[test]
    fn a_folder_put_in_its_place_at_the_last_moment_is_given_back() {
        let place = Place::new();
        let taken = place.taken();
        let shot = place.shot.clone();
        interrupt(Step::Checked, move || {
            fs::remove_file(&shot).expect("removed");
            fs::create_dir(&shot).expect("created");
            write(&shot.join("inside.png"), "pixels");
        });
        assert_eq!(taken.delete(None), Fate::Kept);
        assert_eq!(
            fs::read(place.shot.join("inside.png")).expect("given back"),
            b"pixels"
        );
        assert_eq!(fs::read_dir(&place.pictures).expect("a folder").count(), 2);
    }

    #[test]
    fn a_change_made_during_the_last_check_is_never_lost() {
        let place = Place::new();
        let taken = place.taken();
        let opened = fs::File::options()
            .append(true)
            .open(&place.shot)
            .expect("opened");
        interrupt(Step::Compared, move || {
            (&opened).write_all(b" and more").expect("changed");
        });
        assert_eq!(taken.delete(None), Fate::Kept);
        assert_eq!(
            fs::read(&place.shot).expect("given back"),
            b"pixels and more"
        );
    }

    #[test]
    fn quitting_waits_for_a_deletion_that_has_started() {
        let place = Place::new();
        let fate = place.taken().deletion(None);
        super::wait_for_the_deletions();
        assert!(!place.shot.exists());
        drop(fate);
    }

    #[test]
    fn a_sudden_stop_never_loses_anything() {
        for step in [Step::Checked, Step::SetAside] {
            let place = Place::new();
            write(&place.pictures.join("neighbour.png"), "neighbour");
            let taken = place.taken();
            let stopped = std::thread::spawn(move || {
                interrupt(step, || std::panic::resume_unwind(Box::new("stopped")));
                taken.delete(None)
            })
            .join();
            assert!(stopped.is_err());
            let mut contents = place.contents();
            contents.sort();
            assert_eq!(contents, ["neighbour", "pixels"]);
        }
    }

    #[test]
    fn a_sandbox_deletes_the_very_place_the_portal_names() {
        let place = Place::new();
        write(&place.pictures.join("Backup/shot.png"), "pixels");
        let sandbox = place.in_a_sandbox();
        sandbox.gives_the_file_it_deletes();

        let fate = sandbox.delete("~/Pictures/shot.png", "~/Pictures");

        assert_eq!(fate, Fate::Gone);
        assert!(!place.shot.exists());
        assert_eq!(place.contents(), ["pixels"], "the backup is untouched");
    }

    #[test]
    fn a_sandbox_gives_back_a_file_that_was_not_the_given_one() {
        let place = Place::new();
        let sandbox = place.in_a_sandbox();
        let before = place.files();

        let fate = sandbox.delete("~/Pictures/shot.png", "~/Pictures");

        assert_eq!(fate, Fate::Kept);
        assert!(before.keys().all(|file| file.exists()));

        let given = sandbox.given.clone();
        interrupt(Step::SetAside, move || dated(&given, SystemTime::now()));
        let fate = sandbox.delete("~/Pictures/shot.png", "~/Pictures");
        assert_eq!(fate, Fate::Kept, "the given file has to disappear");
        assert!(before.keys().all(|file| file.exists()));
    }

    #[test]
    fn a_sandbox_never_searches_for_a_screenshot_saved_elsewhere() {
        let place = Place::new();
        write(&place.pictures.join("Backup/shot.png"), "pixels");
        let sandbox = place.in_a_sandbox();
        let elsewhere = |folder: &str| Fate::KeptIn(PathBuf::from(folder));

        assert_eq!(
            sandbox.delete("/srv/someone/Documents/shot.png", "~/Pictures"),
            elsewhere("/srv/someone/Documents")
        );
        assert_eq!(
            sandbox.delete("/srv/someone/Pictures/shot.png", "/srv/someone/Pic"),
            elsewhere("/srv/someone/Pictures")
        );
        assert_eq!(
            sandbox.delete("/srv/someone/../shot.png", "/srv/someone"),
            elsewhere("/srv/someone/..")
        );
        assert_eq!(
            sandbox.delete("/srv/someone/.shots/shot.png", "~/Pictures"),
            elsewhere("/srv/someone/.shots")
        );
        for passing in [
            "/tmp/out.png",
            "/run/user/1000/hypr/xdph_screenshot_1f.png",
            "/srv/someone/.cache/io.elementary.portals.screenshot-1.png",
        ] {
            assert_eq!(
                sandbox.delete(passing, "~/Pictures"),
                Fate::LeftToTheSystem,
                "{passing}"
            );
        }
        assert_eq!(place.contents().len(), 3, "nothing was deleted");
    }

    #[test]
    fn a_silent_portal_deletes_nothing() {
        let place = Place::new();
        let sandbox = place.in_a_sandbox();
        let taken = sandbox.taken();
        let fate = taken.delete_located(Some(&sandbox.chosen), |_| None);
        assert_eq!(fate, Fate::NotLocated);

        let original = place.shot.clone();
        let without_its_folder = |path: &Path| (path == sandbox.given).then(|| original.clone());
        for chosen in [Some(sandbox.chosen.as_path()), None] {
            assert_eq!(
                taken.delete_located(chosen, without_its_folder),
                super::where_it_stays(&original)
            );
        }
        assert_eq!(place.contents().len(), 2);
    }

    #[test]
    fn a_folder_that_may_only_be_read_is_named_and_left_as_it_is() {
        let place = Place::new();
        let sandbox = place.in_a_sandbox();
        let before = place.files();
        let rights = |mode| fs::set_permissions(&place.pictures, Permissions::from_mode(mode));

        rights(0o500).expect("read only");
        let fate = sandbox.delete("~/Pictures/shot.png", "~/Pictures");
        rights(0o700).expect("given back");

        assert_eq!(fate, Fate::KeptReadOnly(sandbox.chosen.clone()));
        assert!(before.keys().all(|file| file.exists()));
    }

    #[test]
    fn a_disk_without_links_is_told_apart_from_a_doubt() {
        let of = |code| Obstacle::of_a_link(&io::Error::from_raw_os_error(code));
        for refused in [EPERM, EOPNOTSUPP, ENOSYS] {
            assert_eq!(of(refused).fate_in(None), Fate::KeptOnThisDisk);
        }
        assert_eq!(of(ENOENT).fate_in(None), Fate::Kept);
    }

    #[test]
    fn nothing_else_disappears_while_other_programs_replace_files() {
        let place = Place::new();
        for index in 0..20 {
            write(&place.pictures.join(format!("near {index}.png")), "pixels");
            write(
                &place.pictures.join(format!("Backup/{index}.png")),
                "pixels",
            );
        }
        fs::remove_file(&place.shot).expect("removed");
        let neighbours = place.files();
        let mut given_back = 0;
        for round in 0..1500_u32 {
            write(&place.shot, "pixels");
            let taken = place.taken();
            let newcomer = place.root.join("newcomer");
            let precious = format!("precious {round}");
            write(&newcomer, &precious);
            let shot = place.shot.clone();
            let rival = std::thread::spawn(move || {
                for _ in 0..(round % 300) * 40 {
                    std::hint::spin_loop();
                }
                fs::rename(&newcomer, &shot).expect("replaced");
            });
            let fate = taken.delete(None);
            rival.join().expect("finished");
            given_back += u32::from(fate == Fate::Kept);

            let mut files = place.files();
            for (path, content) in &neighbours {
                assert_eq!(files.remove(path).as_ref(), Some(content), "{round}");
            }
            let left: Vec<PathBuf> = files.keys().cloned().collect();
            assert!(
                files
                    .into_values()
                    .any(|content| content == precious.as_bytes()),
                "the file of the other program is still there in round {round}"
            );
            for path in left {
                fs::remove_file(path).expect("cleaned");
            }
        }
        assert!(given_back < 1500, "screenshots are still deleted");
    }

    #[test]
    fn a_single_line_deletes_files_and_only_inside_the_folder_made_for_it() {
        let source = include_str!("taken_screenshot.rs");
        let code = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .expect("code");
        let count = |text: &str| code.matches(text).count();
        assert_eq!(count("remove_file("), 1);
        assert_eq!(count("fs::remove_file(&self.file)"), 1);
        assert_eq!(count("remove_dir("), 1);
        assert_eq!(count("fs::remove_dir(&self.folder)"), 1);
        assert_eq!(count("fs::rename("), 2);
        assert_eq!(count("fs::rename(&self.file, &name)"), 1);
        assert_eq!(count("fs::rename(place, &self.file)"), 1);
        for never in [
            "remove_dir_all",
            "read_dir",
            "trash",
            "fs::write",
            "File::create",
        ] {
            assert_eq!(count(never), 0, "{never}");
        }
    }
}
