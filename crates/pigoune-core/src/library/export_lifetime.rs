use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{LibraryError, cache_guard};

pub const MINIMUM_KEEP_MS: u64 = 2 * 60 * 60 * 1000;
pub const NORMAL_KEEP_MS: u64 = 24 * 60 * 60 * 1000;
pub const BUDGET_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const RESERVE_FLOOR_BYTES: u64 = 1024 * 1024 * 1024;
const RESERVE_PERCENT_DENOMINATOR: u64 = 20;
const LARGEST_SMALL_COPY_BYTES: u64 = 100 * 1024 * 1024;
const SMALL_COPY_RESERVE_BYTES: u64 = 64 * 1024 * 1024;
const SMALL_COPY_MARGIN: u64 = 10;
const TIME_DIGITS: usize = 13;
const RANDOM_DIGITS: usize = 16;
const PRIVATE_FOLDER_MODE: u32 = 0o700;
const STAGING_SUFFIX: &str = ".partial";
const SIZE_SUFFIX: &str = ".bytes";
const DATE_TOLERANCE: Duration = Duration::from_secs(2);
const LONGEST_UNRECORDED_PREPARATION: Duration = Duration::from_mins(1);
const ROOT_SEPARATOR: char = ':';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeSpace {
    pub free: u64,
    pub total: u64,
}

pub type SpaceProbe<'a> = &'a dyn Fn(&Path) -> Option<VolumeSpace>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Operation,
    LooseFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub started_ms: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    Recent,
    Normal,
    Aged,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Shortage {
    Disk,
    Copies,
}

#[must_use]
pub fn age_of(started_ms: u64, now_ms: u64) -> Age {
    if started_ms > now_ms.saturating_add(NORMAL_KEEP_MS) {
        return Age::Aged;
    }
    let age = now_ms.saturating_sub(started_ms);
    if age < MINIMUM_KEEP_MS {
        Age::Recent
    } else if age < NORMAL_KEEP_MS {
        Age::Normal
    } else {
        Age::Aged
    }
}

#[must_use]
pub fn operation_name(now_ms: u64, random: u64) -> String {
    format!("{now_ms:013x}-{random:016x}")
}

#[must_use]
pub fn started_at(name: &str) -> Option<u64> {
    let (time, random) = name.split_once('-')?;
    let well_formed = time.len() == TIME_DIGITS
        && random.len() == RANDOM_DIGITS
        && time.chars().all(|digit| digit.is_ascii_hexdigit())
        && random.chars().all(|digit| digit.is_ascii_hexdigit());
    well_formed
        .then(|| u64::from_str_radix(time, 16).ok())
        .flatten()
}

#[must_use]
pub fn staging_name(operation: &str) -> String {
    format!(".{operation}{STAGING_SUFFIX}")
}

#[must_use]
pub fn size_name(operation: &str) -> String {
    format!(".{operation}{SIZE_SUFFIX}")
}

fn hidden_part<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let inner = name.strip_prefix('.')?.strip_suffix(suffix)?;
    started_at(inner).map(|_| inner)
}

#[must_use]
pub fn reserve_for(volume_bytes: u64) -> u64 {
    RESERVE_FLOOR_BYTES.max(volume_bytes / RESERVE_PERCENT_DENOMINATOR)
}

fn fits(protected_bytes: u64, needed: u64, space: Option<VolumeSpace>) -> bool {
    if protected_bytes.saturating_add(needed) > BUDGET_BYTES {
        return false;
    }
    space.is_none_or(|space| space.free >= needed.saturating_add(reserve_for(space.total)))
}

fn is_small_enough(needed: u64, space: Option<VolumeSpace>) -> bool {
    needed <= LARGEST_SMALL_COPY_BYTES
        && space.is_some_and(|space| {
            space.free >= needed.saturating_add(SMALL_COPY_RESERVE_BYTES)
                && space.free >= needed.saturating_mul(SMALL_COPY_MARGIN)
        })
}

pub fn make_room(
    entries: &[Entry],
    now_ms: u64,
    needed: u64,
    probe: &mut dyn FnMut() -> Option<VolumeSpace>,
    remove: &mut dyn FnMut(&Entry) -> io::Result<()>,
) -> Result<(), Shortage> {
    let mut kept: Vec<&Entry> = Vec::new();
    for entry in entries {
        if age_of(entry.started_ms, now_ms) == Age::Aged {
            let _ = remove(entry);
        } else {
            kept.push(entry);
        }
    }
    let mut protected: u64 = kept.iter().map(|entry| entry.bytes).sum();
    let recent: u64 = kept
        .iter()
        .filter(|entry| age_of(entry.started_ms, now_ms) == Age::Recent)
        .map(|entry| entry.bytes)
        .sum();
    if recent.saturating_add(needed) > BUDGET_BYTES {
        return Err(Shortage::Copies);
    }
    let mut normal: Vec<&Entry> = kept
        .into_iter()
        .filter(|entry| age_of(entry.started_ms, now_ms) == Age::Normal)
        .collect();
    normal.sort_by_key(|entry| entry.started_ms);
    let mut oldest_first = normal.into_iter();
    loop {
        if fits(protected, needed, probe()) {
            return Ok(());
        }
        let Some(entry) = oldest_first.next() else {
            return if protected.saturating_add(needed) > BUDGET_BYTES {
                Err(Shortage::Copies)
            } else if is_small_enough(needed, probe()) {
                Ok(())
            } else {
                Err(Shortage::Disk)
            };
        };
        if remove(entry).is_ok() {
            protected = protected.saturating_sub(entry.bytes);
        }
    }
}

pub fn secure_root(root: &Path) -> Result<(), LibraryError> {
    if let Ok(metadata) = fs::symlink_metadata(root)
        && !metadata.is_dir()
    {
        return Err(LibraryError::UnsafeCache(root.to_path_buf()));
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_FOLDER_MODE)
        .create(root)?;
    match fs::set_permissions(root, fs::Permissions::from_mode(PRIVATE_FOLDER_MODE)) {
        Err(error) if !is_refused_by_the_drive(&error) => Err(error.into()),
        _ => Ok(()),
    }
}

fn is_refused_by_the_drive(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
    )
}

pub struct Reservation {
    library_root: PathBuf,
    bytes: u64,
}

static RESERVED: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

impl Reservation {
    pub fn of(library_root: &Path, bytes: u64) -> (Self, u64) {
        let mut all = reserved();
        let total = all.entry(library_root.to_path_buf()).or_default();
        let others = *total;
        *total = others.saturating_add(bytes);
        let reservation = Self {
            library_root: library_root.to_path_buf(),
            bytes,
        };
        (reservation, others)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut all = reserved();
        if let Some(total) = all.get_mut(&self.library_root) {
            *total = total.saturating_sub(self.bytes);
            if *total == 0 {
                all.remove(&self.library_root);
            }
        }
    }
}

fn reserved() -> MutexGuard<'static, BTreeMap<PathBuf, u64>> {
    RESERVED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn written_so_far(roots: &[&Path]) -> u64 {
    let operations: Vec<String> = underway().iter().map(|name| staging_name(name)).collect();
    roots
        .iter()
        .flat_map(|root| operations.iter().map(|name| root.join(name)))
        .filter_map(|staging| fs::read_dir(staging).ok())
        .flat_map(Iterator::flatten)
        .filter_map(|file| file.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

pub struct Underway(String);

static UNDERWAY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

impl Underway {
    pub fn begin(operation: &str) -> Self {
        underway().insert(operation.to_owned());
        Self(operation.to_owned())
    }
}

impl Drop for Underway {
    fn drop(&mut self) {
        underway().remove(&self.0);
    }
}

pub fn is_underway(operation: &str) -> bool {
    underway().contains(operation)
}

fn underway() -> MutexGuard<'static, BTreeSet<String>> {
    UNDERWAY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn create_staging(root: &Path, operation: &str) -> io::Result<PathBuf> {
    let published = root.join(operation);
    if fs::symlink_metadata(&published).is_ok() {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    let staging = root.join(staging_name(operation));
    fs::DirBuilder::new()
        .mode(PRIVATE_FOLDER_MODE)
        .create(&staging)?;
    Ok(staging)
}

pub fn publish(root: &Path, operation: &str, bytes: u64) -> io::Result<PathBuf> {
    let staging = root.join(staging_name(operation));
    let published = root.join(operation);
    let mut size_file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.join(size_name(operation)))?;
    size_file.write_all(bytes.to_string().as_bytes())?;
    drop(size_file);
    fs::rename(&staging, &published)?;
    Ok(published)
}

pub fn discard_staging(root: &Path, operation: &str) {
    let _ = cache_guard::remove_tree_keeping_links(&root.join(staging_name(operation)));
    cache_guard::remove_plain_file(&root.join(size_name(operation)));
}

fn folder_bytes(folder: &Path) -> u64 {
    fs::read_dir(folder).map_or(0, |children| {
        children
            .flatten()
            .filter_map(|child| child.metadata().ok())
            .filter(fs::Metadata::is_file)
            .map(|metadata| metadata.len())
            .sum()
    })
}

fn size_record(root: &Path, operation: &str) -> Option<u64> {
    fs::read_to_string(root.join(size_name(operation)))
        .ok()
        .and_then(|text| text.trim().parse().ok())
}

fn recorded_bytes(root: &Path, operation: &str) -> u64 {
    size_record(root, operation).unwrap_or_else(|| folder_bytes(&root.join(operation)))
}

fn prepared_at(root: &Path, operation: &str) -> Option<SystemTime> {
    fs::symlink_metadata(root.join(size_name(operation)))
        .and_then(|record| record.modified())
        .ok()
        .or_else(|| {
            let started = Duration::from_millis(started_at(operation)?);
            UNIX_EPOCH.checked_add(started + LONGEST_UNRECORDED_PREPARATION)
        })
        .and_then(|prepared| prepared.checked_add(DATE_TOLERANCE))
}

fn plain_files_in(folder: &Path) -> Vec<fs::Metadata> {
    let Ok(children) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for child in children.flatten() {
        match child.metadata() {
            Ok(metadata) if metadata.is_file() => files.push(metadata),
            Ok(metadata) if metadata.is_dir() => files.extend(plain_files_in(&child.path())),
            _ => {}
        }
    }
    files
}

fn holds_edits(root: &Path, operation: &str) -> bool {
    let Some(prepared) = prepared_at(root, operation) else {
        return false;
    };
    let files = plain_files_in(&root.join(operation));
    let changed_since = files
        .iter()
        .filter_map(|file| file.modified().ok())
        .any(|modified| modified > prepared);
    let present: u64 = files.iter().map(fs::Metadata::len).sum();
    changed_since || size_record(root, operation).is_some_and(|recorded| present > recorded)
}

fn located<'a, 'b>(roots: &[&'a Path], name: &'b str) -> Option<(&'a Path, &'b str)> {
    let (index, name) = name.split_once(ROOT_SEPARATOR)?;
    Some((*roots.get(index.parse::<usize>().ok()?)?, name))
}

fn exceeds_the_budget(entries: &[Entry], needed: u64) -> bool {
    let held: u64 = entries.iter().map(|entry| entry.bytes).sum();
    held.saturating_add(needed) > BUDGET_BYTES
}

fn modified_ms(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(0))
}

pub fn make_room_across(
    roots: &[&Path],
    now_ms: u64,
    needed: u64,
    others: u64,
    protected: &dyn Fn(&Path) -> bool,
    probe: &mut dyn FnMut() -> Option<VolumeSpace>,
) -> Result<(), Shortage> {
    let mut entries = vec![Entry {
        name: String::new(),
        kind: EntryKind::Operation,
        started_ms: now_ms,
        bytes: others,
    }];
    let mut left_for_us = || {
        let unwritten = others.saturating_sub(written_so_far(roots));
        probe().map(|space| VolumeSpace {
            free: space.free.saturating_sub(unwritten),
            ..space
        })
    };
    for (index, root) in roots.iter().enumerate() {
        for mut entry in list_entries(root) {
            if protected(&root.join(&entry.name)) {
                entry.started_ms = now_ms;
            }
            entry.name = format!("{index}{ROOT_SEPARATOR}{}", entry.name);
            entries.push(entry);
        }
    }
    if exceeds_the_budget(&entries, needed) {
        entries.retain(|entry| {
            located(roots, &entry.name).is_none_or(|(root, name)| !holds_edits(root, name))
        });
    }
    make_room(&entries, now_ms, needed, &mut left_for_us, &mut |entry| {
        let Some((root, name)) = located(roots, &entry.name) else {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        };
        remove_entry(
            root,
            &Entry {
                name: name.to_owned(),
                ..entry.clone()
            },
        )
    })
}

#[must_use]
pub fn list_entries(root: &Path) -> Vec<Entry> {
    let Ok(children) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for child in children.flatten() {
        let name = child.file_name().to_string_lossy().into_owned();
        let Ok(metadata) = fs::symlink_metadata(child.path()) else {
            continue;
        };
        if let Some(started_ms) = started_at(&name)
            && metadata.is_dir()
        {
            entries.push(Entry {
                bytes: recorded_bytes(root, &name),
                name,
                kind: EntryKind::Operation,
                started_ms,
            });
        } else if metadata.is_file() && !name.starts_with('.') {
            entries.push(Entry {
                bytes: metadata.len(),
                name,
                kind: EntryKind::LooseFile,
                started_ms: modified_ms(&metadata),
            });
        }
    }
    entries
}

pub fn remove_entry(root: &Path, entry: &Entry) -> io::Result<()> {
    let path = root.join(&entry.name);
    let metadata = fs::symlink_metadata(&path)?;
    match entry.kind {
        EntryKind::Operation if metadata.is_dir() && holds_edits(root, &entry.name) => Ok(()),
        EntryKind::Operation if metadata.is_dir() => {
            let kept = cache_guard::remove_tree_keeping_links(&path)?;
            let size_file = root.join(size_name(&entry.name));
            if kept.is_some() && cache_guard::holds_plain_file(&path)? {
                return Err(io::Error::other("plain files remain"));
            }
            cache_guard::remove_plain_file(&size_file);
            if kept.is_some() && fs::symlink_metadata(&size_file).is_ok() {
                return Err(io::Error::other("the size record remains"));
            }
            Ok(())
        }
        EntryKind::LooseFile if metadata.is_file() => fs::remove_file(&path),
        _ => Ok(()),
    }
}

pub fn remove_unfinished(root: &Path) {
    let Ok(children) = fs::read_dir(root) else {
        return;
    };
    for child in children.flatten() {
        let name = child.file_name().to_string_lossy().into_owned();
        let Ok(metadata) = fs::symlink_metadata(child.path()) else {
            continue;
        };
        let operation =
            hidden_part(&name, STAGING_SUFFIX).or_else(|| hidden_part(&name, SIZE_SUFFIX));
        if operation.is_some_and(|operation| underway().contains(operation)) {
            continue;
        }
        if hidden_part(&name, STAGING_SUFFIX).is_some() && metadata.is_dir() {
            let _ = cache_guard::remove_tree_keeping_links(&child.path());
        } else if let Some(operation) = hidden_part(&name, SIZE_SUFFIX)
            && fs::symlink_metadata(root.join(operation)).is_err()
        {
            cache_guard::remove_plain_file(&child.path());
        }
    }
}

pub fn tidy(root: &Path, now_ms: u64) {
    tidy_except(root, now_ms, &|_| false);
}

pub fn tidy_except(root: &Path, now_ms: u64, protected: &dyn Fn(&Path) -> bool) {
    remove_unfinished(root);
    for entry in list_entries(root) {
        if age_of(entry.started_ms, now_ms) == Age::Aged && !protected(&root.join(&entry.name)) {
            let _ = remove_entry(root, &entry);
        }
    }
}

pub fn tidy_children(parent: &Path, now_ms: u64, is_root_name: &dyn Fn(&str) -> bool) {
    let Ok(children) = fs::read_dir(parent) else {
        return;
    };
    for child in children.flatten() {
        let name = child.file_name().to_string_lossy().into_owned();
        let is_folder = fs::symlink_metadata(child.path()).is_ok_and(|metadata| metadata.is_dir());
        if is_folder && is_root_name(&name) {
            tidy(&child.path(), now_ms);
            let _ = fs::remove_dir(child.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::{
        Age, BUDGET_BYTES, Entry, EntryKind, MINIMUM_KEEP_MS, NORMAL_KEEP_MS, Shortage,
        VolumeSpace, age_of, list_entries, make_room, make_room_across, operation_name,
        remove_entry, reserve_for, secure_root, started_at, tidy, tidy_except,
    };

    const HOUR: u64 = 60 * 60 * 1000;
    const GIB: u64 = 1024 * 1024 * 1024;
    const NOW: u64 = 1_000 * HOUR;

    fn operation(hours_old: u64, bytes: u64) -> Entry {
        let started_ms = NOW - hours_old * HOUR;
        Entry {
            name: operation_name(started_ms, hours_old),
            kind: EntryKind::Operation,
            started_ms,
            bytes,
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "it stands in for a probe that may not know the free space"
    )]
    fn roomy() -> Option<VolumeSpace> {
        Some(VolumeSpace {
            free: 500 * GIB,
            total: 1000 * GIB,
        })
    }

    #[test]
    fn a_name_carries_its_start_and_is_never_the_same_twice_at_one_instant() {
        let first = operation_name(NOW, 1);
        let second = operation_name(NOW, 2);
        assert_ne!(first, second);
        assert_eq!(started_at(&first), Some(NOW));
        assert_eq!(started_at("legacy-name.png"), None);
        assert_eq!(started_at("zzzzzzzzzzzzz-0000000000000000"), None);
    }

    #[test]
    fn the_age_has_three_stages_and_a_clock_in_the_far_future_never_protects_forever() {
        assert_eq!(age_of(NOW, NOW), Age::Recent);
        assert_eq!(age_of(NOW - MINIMUM_KEEP_MS + 1, NOW), Age::Recent);
        assert_eq!(age_of(NOW - MINIMUM_KEEP_MS, NOW), Age::Normal);
        assert_eq!(age_of(NOW - NORMAL_KEEP_MS + 1, NOW), Age::Normal);
        assert_eq!(age_of(NOW - NORMAL_KEEP_MS, NOW), Age::Aged);
        assert_eq!(age_of(NOW + HOUR, NOW), Age::Recent);
        assert_eq!(age_of(NOW + 2 * NORMAL_KEEP_MS, NOW), Age::Aged);
    }

    #[test]
    fn the_reserve_is_one_gibibyte_or_five_percent_of_the_volume() {
        assert_eq!(reserve_for(10 * GIB), GIB);
        assert_eq!(reserve_for(100 * GIB), 5 * GIB);
    }

    #[test]
    fn nothing_is_removed_when_everything_fits() {
        let entries = [operation(1, GIB), operation(5, GIB)];
        let removed = RefCell::new(Vec::new());
        let result = make_room(&entries, NOW, GIB, &mut roomy, &mut |entry| {
            removed.borrow_mut().push(entry.name.clone());
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert!(removed.borrow().is_empty());
    }

    #[test]
    fn entries_older_than_a_day_are_removed_even_when_there_is_room() {
        let entries = [operation(30, GIB), operation(1, GIB)];
        let removed = RefCell::new(Vec::new());
        make_room(&entries, NOW, GIB, &mut roomy, &mut |entry| {
            removed.borrow_mut().push(entry.started_ms);
            Ok(())
        })
        .expect("there is room");
        assert_eq!(*removed.borrow(), [NOW - 30 * HOUR]);
    }

    #[test]
    fn the_budget_frees_the_oldest_normal_entries_first_and_never_a_recent_one() {
        let entries = [
            operation(1, 3 * GIB),
            operation(10, 3 * GIB),
            operation(20, 3 * GIB),
        ];
        let removed = RefCell::new(Vec::new());
        let result = make_room(&entries, NOW, GIB, &mut roomy, &mut |entry| {
            removed.borrow_mut().push(entry.started_ms);
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert_eq!(*removed.borrow(), [NOW - 20 * HOUR]);
    }

    #[test]
    fn a_recent_entry_is_never_removed_so_the_new_operation_fails_instead() {
        let entries = [operation(0, 6 * GIB), operation(1, 2 * GIB)];
        let removed = Cell::new(0);
        let result = make_room(&entries, NOW, GIB, &mut roomy, &mut |_| {
            removed.set(removed.get() + 1);
            Ok(())
        });
        assert_eq!(result, Err(Shortage::Copies));
        assert_eq!(removed.get(), 0);
    }

    #[test]
    fn nothing_normal_is_removed_when_the_request_can_never_fit_the_budget() {
        let entries = [operation(5, GIB)];
        let removed = Cell::new(0);
        let result = make_room(&entries, NOW, BUDGET_BYTES + 1, &mut roomy, &mut |_| {
            removed.set(removed.get() + 1);
            Ok(())
        });
        assert_eq!(result, Err(Shortage::Copies));
        assert_eq!(removed.get(), 0);
    }

    #[test]
    fn a_full_disk_frees_normal_entries_then_gives_up_without_touching_recent_ones() {
        let entries = [operation(1, GIB), operation(8, GIB), operation(9, GIB)];
        let free = Cell::new(0);
        let removed = RefCell::new(Vec::new());
        let result = make_room(
            &entries,
            NOW,
            GIB,
            &mut || {
                Some(VolumeSpace {
                    free: free.get(),
                    total: 100 * GIB,
                })
            },
            &mut |entry| {
                removed.borrow_mut().push(entry.started_ms);
                Ok(())
            },
        );
        assert_eq!(result, Err(Shortage::Disk));
        assert_eq!(*removed.borrow(), [NOW - 9 * HOUR, NOW - 8 * HOUR]);
    }

    #[test]
    fn a_small_copy_is_allowed_on_a_nearly_full_disk_but_a_large_one_is_not() {
        const MIB: u64 = 1024 * 1024;
        let room = |needed: u64, free: u64| {
            let mut probe = || {
                Some(VolumeSpace {
                    free,
                    total: 1000 * GIB,
                })
            };
            make_room(&[], NOW, needed, &mut probe, &mut |_| Ok(()))
        };

        assert_eq!(room(20 * 1024, 30 * GIB), Ok(()));
        assert_eq!(room(20 * 1024, 65 * MIB), Ok(()));
        assert_eq!(room(20 * 1024, 64 * MIB), Err(Shortage::Disk));
        assert_eq!(room(50 * MIB, 500 * MIB), Ok(()));
        assert_eq!(room(50 * MIB, 499 * MIB), Err(Shortage::Disk));
        assert_eq!(room(100 * MIB, 30 * GIB), Ok(()));
        assert_eq!(room(101 * MIB, 30 * GIB), Err(Shortage::Disk));
        assert_eq!(room(101 * MIB, 60 * GIB), Ok(()));
    }

    #[test]
    fn older_exports_are_still_removed_before_a_small_copy_uses_the_reserve() {
        let entries = [operation(8, GIB)];
        let removed = Cell::new(0);
        let result = make_room(
            &entries,
            NOW,
            1024,
            &mut || {
                Some(VolumeSpace {
                    free: GIB / 2,
                    total: 100 * GIB,
                })
            },
            &mut |_| {
                removed.set(removed.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(removed.get(), 1);
    }

    #[test]
    fn a_volume_whose_free_space_returns_after_a_removal_lets_the_operation_through() {
        let entries = [operation(8, GIB), operation(9, GIB)];
        let freed = Cell::new(0);
        let result = make_room(
            &entries,
            NOW,
            GIB,
            &mut || {
                Some(VolumeSpace {
                    free: freed.get() * 10 * GIB,
                    total: 100 * GIB,
                })
            },
            &mut |_| {
                freed.set(freed.get() + 1);
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(freed.get(), 1);
    }

    #[test]
    fn a_planted_link_in_place_of_the_export_folder_is_refused_and_left_alone() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = workspace.path().join("outside");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("keep.txt"), b"keep").expect("file");
        let root = workspace.path().join("export");
        symlink(&outside, &root).expect("link");

        assert!(matches!(
            secure_root(&root),
            Err(super::LibraryError::UnsafeCache(_))
        ));

        assert!(
            fs::symlink_metadata(&root)
                .expect("root")
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn an_operation_holding_links_is_left_in_place_and_nothing_outside_is_touched() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = workspace.path().join("outside");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("keep.txt"), b"keep").expect("file");
        let root = workspace.path().join("export");
        secure_root(&root).expect("root");
        let name = operation_name(NOW - 30 * HOUR, 7);
        fs::create_dir(root.join(&name)).expect("operation");
        symlink(&outside, root.join(&name).join("escape")).expect("link");
        symlink(outside.join("keep.txt"), root.join(&name).join("file")).expect("link");

        let entries = list_entries(&root);
        assert_eq!(entries.len(), 1);
        remove_entry(&root, &entries[0]).expect("only links remain");

        assert!(root.join(&name).join("escape").is_symlink());
        assert!(root.join(&name).join("file").is_symlink());
        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn a_link_named_like_an_operation_is_not_treated_as_one() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = workspace.path().join("outside");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("keep.txt"), b"keep").expect("file");
        let root = workspace.path().join("export");
        secure_root(&root).expect("root");
        let name = operation_name(NOW - 30 * HOUR, 7);
        symlink(&outside, root.join(&name)).expect("link");

        tidy(&root, NOW);

        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn tidying_removes_unfinished_work_and_old_operations_but_keeps_the_rest() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("export");
        secure_root(&root).expect("root");
        let old = operation_name(NOW - 30 * HOUR, 1);
        let young = operation_name(NOW - HOUR, 2);
        let unfinished = operation_name(NOW - HOUR, 3);
        for name in [&old, &young] {
            fs::create_dir(root.join(name)).expect("operation");
            fs::write(root.join(name).join("a.png"), b"a").expect("file");
            fs::write(root.join(format!(".{name}.bytes")), b"1").expect("size");
        }
        fs::create_dir(root.join(format!(".{unfinished}.partial"))).expect("partial");
        fs::write(root.join(format!(".{unfinished}.bytes")), b"1").expect("orphan size");
        fs::create_dir(root.join("unknown folder")).expect("unknown");

        tidy(&root, NOW);

        assert!(!root.join(&old).exists());
        assert!(!root.join(format!(".{old}.bytes")).exists());
        assert!(root.join(&young).join("a.png").exists());
        assert!(root.join(format!(".{young}.bytes")).exists());
        assert!(!root.join(format!(".{unfinished}.partial")).exists());
        assert!(!root.join(format!(".{unfinished}.bytes")).exists());
        assert!(root.join("unknown folder").exists());
    }

    fn published(root: &std::path::Path, hours_old: u64, bytes: u64) -> std::path::PathBuf {
        secure_root(root).expect("root");
        let name = operation_name(NOW - hours_old * HOUR, hours_old);
        let staging = super::create_staging(root, &name).expect("staging");
        fs::write(staging.join("a.png"), b"a").expect("file");
        super::publish(root, &name, bytes).expect("published")
    }

    #[test]
    fn two_roots_share_one_budget_and_free_the_oldest_normal_entry_of_either() {
        let workspace = tempfile::tempdir().expect("workspace");
        let first = workspace.path().join("first");
        let second = workspace.path().join("second");
        let oldest = published(&first, 20, 3 * GIB);
        let middle = published(&second, 10, 3 * GIB);
        let recent = published(&first, 1, 3 * GIB);

        let result = make_room_across(&[&first, &second], NOW, GIB, 0, &|_| false, &mut roomy);

        assert_eq!(result, Ok(()));
        assert!(!oldest.exists());
        assert!(middle.exists());
        assert!(recent.exists());
    }

    #[test]
    fn a_single_root_behaves_as_before() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("only");
        let aged = published(&root, 30, GIB);
        let recent = published(&root, 1, GIB);

        make_room_across(&[&root], NOW, GIB, 0, &|_| false, &mut roomy).expect("there is room");

        assert!(!aged.exists());
        assert!(recent.exists());
    }

    #[test]
    fn a_missing_root_counts_for_nothing() {
        let workspace = tempfile::tempdir().expect("workspace");
        let missing = workspace.path().join("missing");

        let result = make_room_across(&[&missing], NOW, GIB, 0, &|_| false, &mut roomy);

        assert_eq!(result, Ok(()));
    }

    #[test]
    fn a_protected_entry_is_kept_whatever_its_age_and_counts_as_recent() {
        let workspace = tempfile::tempdir().expect("workspace");
        let first = workspace.path().join("first");
        let second = workspace.path().join("second");
        let protected_old = published(&first, 30, 6 * GIB);
        let normal = published(&second, 10, GIB);
        let keep = protected_old.clone();

        let result = make_room_across(
            &[&first, &second],
            NOW,
            3 * GIB,
            0,
            &|path| path == keep,
            &mut roomy,
        );

        assert_eq!(result, Err(Shortage::Copies));
        assert!(protected_old.exists());
        assert!(normal.exists());
    }

    #[test]
    fn a_protected_normal_entry_is_spared_while_an_older_unprotected_one_is_freed() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("root");
        let protected_normal = published(&root, 5, 4 * GIB);
        let older = published(&root, 20, 3 * GIB);
        let keep = protected_normal.clone();

        let result = make_room_across(&[&root], NOW, 2 * GIB, 0, &|path| path == keep, &mut roomy);

        assert_eq!(result, Ok(()));
        assert!(protected_normal.exists());
        assert!(!older.exists());
    }

    #[test]
    fn tidying_can_spare_a_protected_old_operation() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("root");
        let spared = published(&root, 30, 1);
        let removed = published(&root, 40, 1);
        let keep = spared.clone();

        tidy_except(&root, NOW, &|path| path == keep);

        assert!(spared.exists());
        assert!(!removed.exists());
    }

    fn with_links(operation: &std::path::Path, outside: &std::path::Path) {
        fs::create_dir(operation.join("sub")).expect("sub");
        fs::write(operation.join("sub/b.png"), vec![1_u8; 4096]).expect("file");
        symlink(outside.join("keep.txt"), operation.join("link")).expect("link");
        symlink(outside, operation.join("sub/folder-link")).expect("link");
    }

    fn outside_witness(workspace: &std::path::Path) -> std::path::PathBuf {
        let outside = workspace.join("outside");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("keep.txt"), b"keep").expect("witness");
        outside
    }

    fn recorded_size_of(root: &std::path::Path, operation: &std::path::Path) -> std::path::PathBuf {
        let name = operation.file_name().expect("name").to_string_lossy();
        root.join(super::size_name(&name))
    }

    fn running_as_root() -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::metadata("/proc/self").is_ok_and(|metadata| metadata.uid() == 0)
    }

    #[test]
    fn removing_an_operation_that_holds_links_succeeds_once_every_plain_file_is_gone() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = outside_witness(workspace.path());
        let root = workspace.path().join("export");
        let operation = published(&root, 30, 5 * GIB);
        with_links(&operation, &outside);
        let entries = list_entries(&root);
        assert_eq!(entries[0].bytes, 5 * GIB);

        remove_entry(&root, &entries[0]).expect("the plain files are gone");

        assert!(!operation.join("a.png").exists());
        assert!(!operation.join("sub/b.png").exists());
        assert!(operation.join("link").is_symlink());
        assert!(operation.join("sub/folder-link").is_symlink());
        assert!(!recorded_size_of(&root, &operation).exists());
        assert_eq!(list_entries(&root)[0].bytes, 0);
        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn an_operation_that_kept_only_links_no_longer_weighs_on_the_budget() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = outside_witness(workspace.path());
        let root = workspace.path().join("export");
        let operation = published(&root, 5, 9 * GIB);
        with_links(&operation, &outside);

        let result = make_room_across(&[&root], NOW, GIB, 0, &|_| false, &mut roomy);

        assert_eq!(result, Ok(()));
        assert!(operation.join("link").is_symlink());
        assert!(!operation.join("a.png").exists());
        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn a_plain_file_that_cannot_be_removed_keeps_the_whole_operation_counted() {
        if running_as_root() {
            return;
        }
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = outside_witness(workspace.path());
        let root = workspace.path().join("export");
        let operation = published(&root, 5, 9 * GIB);
        with_links(&operation, &outside);
        fs::set_permissions(operation.join("sub"), fs::Permissions::from_mode(0o500))
            .expect("read only folder");

        let entries = list_entries(&root);
        let removal = remove_entry(&root, &entries[0]);
        let result = make_room_across(&[&root], NOW, GIB, 0, &|_| false, &mut roomy);

        fs::set_permissions(operation.join("sub"), fs::Permissions::from_mode(0o700))
            .expect("folder restored");
        assert!(removal.is_err());
        assert!(operation.join("sub/b.png").exists());
        assert!(recorded_size_of(&root, &operation).exists());
        assert_eq!(list_entries(&root)[0].bytes, 9 * GIB);
        assert_eq!(result, Err(Shortage::Copies));
        assert_eq!(fs::read(outside.join("keep.txt")).expect("kept"), b"keep");
    }

    #[test]
    fn an_operation_without_links_is_removed_with_its_size_record_as_before() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("export");
        let operation = published(&root, 30, GIB);
        let entries = list_entries(&root);

        remove_entry(&root, &entries[0]).expect("removed");

        assert!(!operation.exists());
        assert!(!recorded_size_of(&root, &operation).exists());
    }

    #[test]
    fn a_protected_operation_holding_links_is_neither_cleaned_nor_uncounted() {
        let workspace = tempfile::tempdir().expect("workspace");
        let outside = outside_witness(workspace.path());
        let root = workspace.path().join("clipboard");
        let operation = published(&root, 30, 6 * GIB);
        with_links(&operation, &outside);
        let keep = operation.clone();

        let result = make_room_across(&[&root], NOW, 3 * GIB, 0, &|path| path == keep, &mut roomy);
        tidy_except(&root, NOW, &|path| path == keep);

        assert_eq!(result, Err(Shortage::Copies));
        assert!(operation.join("a.png").exists());
        assert!(operation.join("sub/b.png").exists());
        assert!(recorded_size_of(&root, &operation).exists());
        assert!(operation.join("link").is_symlink());
    }

    fn edit_later(file: &std::path::Path, contents: &[u8]) {
        fs::write(file, contents).expect("edited");
        let later = std::time::SystemTime::now() + std::time::Duration::from_mins(1);
        fs::File::options()
            .write(true)
            .open(file)
            .and_then(|file| file.set_modified(later))
            .expect("dated");
    }

    #[test]
    fn a_copy_edited_by_another_application_outlives_every_cleanup() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("open");
        let edited = published(&root, 30, 1);
        let untouched = published(&root, 31, 1);
        edit_later(&edited.join("a.png"), b"b");

        tidy(&root, NOW);
        make_room_across(&[&root], NOW, GIB, 0, &|_| false, &mut roomy).expect("there is room");

        assert_eq!(fs::read(edited.join("a.png")).expect("kept"), b"b");
        assert!(recorded_size_of(&root, &edited).exists());
        assert!(!untouched.exists());
    }

    #[test]
    fn a_file_saved_beside_the_copy_is_kept_whatever_its_date() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("open");
        let operation = published(&root, 30, 1);
        fs::create_dir(operation.join("versions")).expect("folder");
        let beside = operation.join("versions/mine.svg");
        fs::write(&beside, b"mine").expect("saved beside");
        fs::File::options()
            .write(true)
            .open(&beside)
            .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
            .expect("dated");

        tidy(&root, NOW);

        assert_eq!(fs::read(&beside).expect("kept"), b"mine");
    }

    #[test]
    fn a_copy_without_its_size_record_is_kept_once_edited() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("open");
        let operation = published(&root, 30, 1);
        fs::remove_file(recorded_size_of(&root, &operation)).expect("record removed");
        edit_later(&operation.join("a.png"), b"b");

        tidy(&root, NOW);

        assert!(operation.join("a.png").exists());
    }

    #[test]
    fn edited_copies_are_spared_by_a_full_disk_which_still_frees_the_others() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("open");
        let edited = published(&root, 20, GIB);
        let untouched = published(&root, 10, GIB);
        edit_later(&edited.join("a.png"), b"b");
        let watched = untouched.clone();
        let mut space = || {
            Some(VolumeSpace {
                free: if watched.exists() { 0 } else { 500 * GIB },
                total: 1000 * GIB,
            })
        };

        let result = make_room_across(&[&root], NOW, GIB, 0, &|_| false, &mut space);

        assert_eq!(result, Ok(()));
        assert!(edited.join("a.png").exists());
        assert!(!untouched.exists());
    }

    #[test]
    fn edited_copies_never_use_up_the_budget_of_the_next_copies() {
        let workspace = tempfile::tempdir().expect("workspace");
        let root = workspace.path().join("open");
        let recent = published(&root, 1, 5 * GIB);
        let normal = published(&root, 10, 5 * GIB);
        edit_later(&recent.join("a.png"), b"b");
        edit_later(&normal.join("a.png"), b"b");

        let result = make_room_across(&[&root], NOW, 7 * GIB, 0, &|_| false, &mut roomy);

        assert_eq!(result, Ok(()));
        assert!(recent.join("a.png").exists());
        assert!(normal.join("a.png").exists());
    }
}
