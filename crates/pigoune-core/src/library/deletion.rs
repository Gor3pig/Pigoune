use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

pub struct Deletion {
    number: u64,
    place: Place,
}

struct Underway {
    deletions: Vec<Holder>,
    begun: u64,
    steps: u64,
}

struct Holder {
    number: u64,
    place: Place,
    folder: File,
    library: Weak<File>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    device: u64,
    inode: u64,
}

static UNDERWAY: Mutex<Underway> = Mutex::new(Underway {
    deletions: Vec::new(),
    begun: 0,
    steps: 0,
});
static ADVANCED: Condvar = Condvar::new();

impl Place {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        }
    }

    fn at(path: &Path) -> io::Result<Self> {
        fs::metadata(path).map(|metadata| Self::of(&metadata))
    }
}

impl Deletion {
    pub fn begin(root: &Path, access: Option<&Arc<File>>) -> io::Result<Self> {
        let folder = match access {
            Some(access) => access.try_clone()?,
            None => File::open(root)?,
        };
        let place = Place::of(&folder.metadata()?);
        let mut underway = underway();
        underway.begun += 1;
        let number = underway.begun;
        underway.deletions.push(Holder {
            number,
            place,
            folder,
            library: access.map(Arc::downgrade).unwrap_or_default(),
        });
        Ok(Self { number, place })
    }

    pub fn is_underway(root: &Path) -> bool {
        Place::at(root).is_ok_and(|place| underway().deletions.iter().any(|one| one.place == place))
    }

    pub fn still_concerns(&self, root: &Path) -> bool {
        Place::at(root).is_ok_and(|place| place == self.place)
    }

    pub fn advance() {
        underway().steps += 1;
        ADVANCED.notify_all();
    }
}

impl Drop for Deletion {
    fn drop(&mut self) {
        underway()
            .deletions
            .retain(|holder| holder.number != self.number);
        ADVANCED.notify_all();
    }
}

pub fn access_kept_by_a_deletion(folder: &File) -> Option<Arc<File>> {
    let place = Place::of(&folder.metadata().ok()?);
    let mut underway = underway();
    let mut holders: Vec<&mut Holder> = underway
        .deletions
        .iter_mut()
        .filter(|holder| holder.place == place)
        .collect();
    if holders
        .iter()
        .any(|holder| holder.library.strong_count() > 0)
    {
        return None;
    }
    let access = Arc::new(holders.first()?.folder.try_clone().ok()?);
    for holder in &mut holders {
        holder.library = Arc::downgrade(&access);
    }
    Some(access)
}

#[must_use]
pub fn deletions_are_underway() -> bool {
    !underway().deletions.is_empty()
}

pub fn wait_for_deletions(longest_silence: Duration) {
    let mut state = underway();
    while !state.deletions.is_empty() {
        let (steps, deletions) = (state.steps, state.deletions.len());
        let (next, silence) = ADVANCED
            .wait_timeout_while(state, longest_silence, |state| {
                state.steps == steps && state.deletions.len() == deletions
            })
            .unwrap_or_else(PoisonError::into_inner);
        if silence.timed_out() {
            return;
        }
        state = next;
    }
}

fn underway() -> MutexGuard<'static, Underway> {
    UNDERWAY.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{Deletion, deletions_are_underway, wait_for_deletions};

    #[test]
    fn waiting_lasts_as_long_as_a_deletion_advances_and_no_longer() {
        let folder = tempfile::tempdir().expect("folder");
        let [advancing_root, stuck_root] = ["advancing", "stuck"].map(|name| {
            let root = folder.path().join(name);
            fs::create_dir(&root).expect("created");
            root
        });
        let silence = Duration::from_millis(400);
        let advancing = Deletion::begin(&advancing_root, None).expect("begun");
        let started = Instant::now();
        let work = thread::spawn(move || {
            let _advancing = advancing;
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(100));
                Deletion::advance();
            }
        });
        wait_for_deletions(silence);
        assert!(started.elapsed() >= Duration::from_millis(800));
        assert!(!Deletion::is_underway(&advancing_root));
        work.join().expect("finished");

        let stuck = Deletion::begin(&stuck_root, None).expect("begun");
        assert!(deletions_are_underway());
        wait_for_deletions(silence);
        assert!(Deletion::is_underway(&stuck_root));
        drop(stuck);
        assert!(!Deletion::is_underway(&stuck_root));
    }
}
