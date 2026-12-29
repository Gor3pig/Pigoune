use std::fs::{self, File};
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::backup_io::{BackupPhase, BackupProgress, Meter};
use super::export_lifetime::{self, Underway};
use super::portable_name::with_accepted_name;
use super::{
    AssetId, Library, LibraryError, cache_guard, delivery, ignored_duplicates, layout, schema,
};

pub const BACKUP_EXTENSION: &str = "zip";
const ZIP_LIMIT: u64 = 0xFFFF_FFFF;
const FILE_MODE: u32 = 0o644;

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("this file is not a Pigoune backup")]
    NotABackup,
    #[error("the backup is damaged ({0})")]
    Damaged(String),
    #[error(
        "the backup holds a library in format version {found}, but this version of Pigoune supports up to {supported}"
    )]
    NewerFormat { found: u32, supported: u32 },
    #[error(transparent)]
    Library(#[from] LibraryError),
}

impl From<io::Error> for BackupError {
    fn from(error: io::Error) -> Self {
        Self::Library(error.into())
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Library(error.into())
    }
}

impl From<zip::result::ZipError> for BackupError {
    fn from(error: zip::result::ZipError) -> Self {
        match error {
            zip::result::ZipError::Io(error) => error.into(),
            _ => Self::NotABackup,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupReport {
    pub archive: PathBuf,
    pub files: usize,
    pub bytes: u64,
    pub unavailable: usize,
    pub verified: bool,
}

#[derive(Debug)]
struct Snapshot {
    path: PathBuf,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

const SNAPSHOT_PREFIX: &str = "backup-";
const SNAPSHOT_SUFFIX: &str = ".db";

#[derive(Debug)]
pub struct BackupPlan {
    root: PathBuf,
    folder_name: String,
    snapshot: Snapshot,
    include_trash: bool,
    assets: Vec<(AssetId, PathBuf)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Database,
    AssetFile,
}

struct Entry {
    kind: EntryKind,
    name: String,
    source: PathBuf,
    size: u64,
}

struct WatchedSource {
    file: File,
    has_failed: bool,
}

impl WatchedSource {
    fn new(file: File) -> Self {
        Self {
            file,
            has_failed: false,
        }
    }
}

impl Read for WatchedSource {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file
            .read(buffer)
            .inspect_err(|_| self.has_failed = true)
    }
}

type WrittenFiles = (Vec<(String, u64)>, usize);

struct Inventory {
    entries: Vec<Entry>,
    unavailable: usize,
}

impl Library {
    pub fn backup_plan(&self, include_trash: bool) -> Result<BackupPlan, LibraryError> {
        cache_guard::ensure_cache_folder(&self.root)?;
        let snapshot = Snapshot {
            path: layout::cache_dir(&self.root).join(format!(
                "{SNAPSHOT_PREFIX}{}{SNAPSHOT_SUFFIX}",
                Uuid::now_v7()
            )),
        };
        let target = snapshot
            .path
            .to_str()
            .ok_or_else(|| LibraryError::UnsafeCache(snapshot.path.clone()))?;
        self.connection.execute("VACUUM main INTO ?1", [target])?;
        let assets = self.backed_up_assets(include_trash)?;
        let folder_name = self
            .root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| LibraryError::NotFound(self.root.clone()))?;
        Ok(BackupPlan {
            root: self.root.clone(),
            folder_name,
            snapshot,
            include_trash,
            assets,
        })
    }

    fn backed_up_assets(
        &self,
        include_trash: bool,
    ) -> Result<Vec<(AssetId, PathBuf)>, LibraryError> {
        let query = if include_trash {
            "SELECT id, stored_path FROM assets"
        } else {
            "SELECT id, stored_path FROM assets WHERE trashed_at_unix_ms IS NULL"
        };
        let mut statement = self.connection.prepare(query)?;
        Ok(statement
            .query_map([], |row| {
                Ok((row.get(0)?, PathBuf::from(row.get::<_, String>(1)?)))
            })?
            .collect::<Result<_, _>>()?)
    }
}

pub(super) fn remove_interrupted_snapshots(root: &Path) {
    let Ok(entries) = fs::read_dir(layout::cache_dir(root)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_snapshot = name
            .to_str()
            .and_then(|name| name.strip_prefix(SNAPSHOT_PREFIX))
            .and_then(|name| name.strip_suffix(SNAPSHOT_SUFFIX))
            .is_some_and(|id| Uuid::try_parse(id).is_ok());
        if is_snapshot && !name.to_str().is_some_and(export_lifetime::is_underway) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn drop_trashed_records(snapshot: &Path) -> Result<(), LibraryError> {
    let mut connection = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    let transaction = connection.transaction()?;
    transaction.execute(
        "DELETE FROM assets WHERE trashed_at_unix_ms IS NOT NULL",
        [],
    )?;
    transaction.execute(
        "DELETE FROM collections WHERE trashed_at_unix_ms IS NOT NULL",
        [],
    )?;
    ignored_duplicates::forget_dead_actions(&transaction)?;
    transaction.commit()?;
    connection.execute_batch("VACUUM")?;
    Ok(())
}

impl BackupPlan {
    pub fn run(
        &self,
        archive: &Path,
        verify: bool,
        progress: impl FnMut(BackupProgress) -> ControlFlow<()>,
    ) -> Result<Option<BackupReport>, BackupError> {
        let _underway = self
            .snapshot
            .path
            .file_name()
            .map(|name| Underway::begin(&name.to_string_lossy()));
        if !self.include_trash {
            drop_trashed_records(&self.snapshot.path)?;
        }
        let inventory = self.inventory()?;
        let total = inventory.entries.iter().map(|entry| entry.size).sum();
        let (archive, partial, file) = create_partial_archive(archive)?;
        let mut meter = Meter::new(BackupPhase::Writing, total, progress);
        let outcome = Self::write_archive(file, &inventory, &mut meter);
        let (written, skipped) = match outcome {
            Ok(Some(done)) => done,
            Ok(None) => {
                let _ = fs::remove_file(&partial);
                return Ok(None);
            }
            Err(error) => {
                let _ = fs::remove_file(&partial);
                return Err(error);
            }
        };
        if verify {
            let progress = meter.into_progress();
            match self.verify_archive(&partial, &written, progress) {
                Ok(true) => {}
                Ok(false) => {
                    let _ = fs::remove_file(&partial);
                    return Ok(None);
                }
                Err(error) => {
                    let _ = fs::remove_file(&partial);
                    return Err(error);
                }
            }
        }
        let archive = publish(&partial, archive).inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })?;
        Ok(Some(BackupReport {
            archive,
            files: written.len(),
            bytes: total,
            unavailable: inventory.unavailable + skipped,
            verified: verify,
        }))
    }

    fn inventory(&self) -> Result<Inventory, BackupError> {
        let database_size = fs::metadata(&self.snapshot.path)?.len();
        let mut entries = vec![Entry {
            kind: EntryKind::Database,
            name: format!("{}/{}", self.folder_name, layout::DATABASE_FILE_NAME),
            source: self.snapshot.path.clone(),
            size: database_size,
        }];
        let mut unavailable = 0;
        for (asset, stored_path) in &self.assets {
            if !self.list_asset_files(*asset, stored_path, &mut entries) {
                unavailable += 1;
            }
        }
        Ok(Inventory {
            entries,
            unavailable,
        })
    }

    fn list_asset_files(
        &self,
        asset: AssetId,
        stored_path: &Path,
        entries: &mut Vec<Entry>,
    ) -> bool {
        let folder = layout::asset_dir(&self.root, asset);
        if fs::symlink_metadata(&folder).is_ok_and(|metadata| metadata.is_symlink()) {
            return false;
        }
        let Ok(listing) = fs::read_dir(&folder) else {
            return false;
        };
        let mut has_original = false;
        let mut found: Vec<_> = listing.filter_map(Result::ok).collect();
        found.sort_by_key(fs::DirEntry::file_name);
        for item in found {
            let Ok(metadata) = fs::symlink_metadata(item.path()) else {
                continue;
            };
            let Some(file_name) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            has_original |=
                !layout::is_companion_name(&file_name) || stored_path.ends_with(&file_name);
            entries.push(Entry {
                kind: EntryKind::AssetFile,
                name: format!(
                    "{}/{}/{}/{}/{}",
                    self.folder_name,
                    layout::FILES_DIR_NAME,
                    layout::bucket_name(asset),
                    asset,
                    file_name
                ),
                source: item.path(),
                size: metadata.len(),
            });
        }
        has_original
    }

    fn write_archive<F: FnMut(BackupProgress) -> ControlFlow<()>>(
        file: File,
        inventory: &Inventory,
        meter: &mut Meter<F>,
    ) -> Result<Option<WrittenFiles>, BackupError> {
        let mut writer = ZipWriter::new(file);
        let mut written = Vec::with_capacity(inventory.entries.len());
        let mut skipped = 0;
        for entry in &inventory.entries {
            let mut source = match File::open(&entry.source) {
                Ok(file) => WatchedSource::new(file),
                Err(_) if entry.kind == EntryKind::AssetFile => {
                    skipped += 1;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .unix_permissions(FILE_MODE)
                .large_file(entry.size >= ZIP_LIMIT);
            writer.start_file(entry.name.clone(), options)?;
            match meter.copy(&mut source, &mut writer) {
                Ok(ControlFlow::Continue(size)) => written.push((entry.name.clone(), size)),
                Ok(ControlFlow::Break(())) => return Ok(None),
                Err(_) if source.has_failed && entry.kind == EntryKind::AssetFile => {
                    writer.abort_file()?;
                    skipped += 1;
                }
                Err(error) => return Err(error.into()),
            }
        }
        writer.finish()?.sync_all()?;
        Ok(Some((written, skipped)))
    }

    fn verify_archive<F: FnMut(BackupProgress) -> ControlFlow<()>>(
        &self,
        archive: &Path,
        written: &[(String, u64)],
        progress: F,
    ) -> Result<bool, BackupError> {
        schema::ensure_is_intact(&Connection::open_with_flags(
            &self.snapshot.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?)?;
        let mut reader = ZipArchive::new(File::open(archive)?)?;
        if reader.len() != written.len() {
            return Err(BackupError::Damaged("entry count".to_owned()));
        }
        let total = written.iter().map(|(_, size)| size).sum();
        let mut meter = Meter::new(BackupPhase::Verifying, total, progress);
        for (index, (name, size)) in written.iter().enumerate() {
            let mut entry = reader.by_index(index)?;
            if !entry.name().is_ok_and(|found| found == name.as_str()) || entry.size() != *size {
                return Err(BackupError::Damaged(name.clone()));
            }
            match meter.copy(&mut entry, &mut io::sink()) {
                Ok(ControlFlow::Continue(_)) => {}
                Ok(ControlFlow::Break(())) => return Ok(false),
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    return Err(BackupError::Damaged(name.clone()));
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(true)
    }
}

fn create_partial_archive(archive: &Path) -> Result<(PathBuf, PathBuf, File), BackupError> {
    let stem = archive
        .file_stem()
        .ok_or_else(|| LibraryError::NotFound(archive.to_path_buf()))?
        .to_string_lossy();
    let parent = archive.parent().unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(LibraryError::NotFound(parent.to_path_buf()).into());
    }
    let created = with_accepted_name(&stem, |name| {
        let shortened: String = name.chars().take(80).collect();
        let partial = parent.join(format!(".{shortened}.{}.partial", Uuid::now_v7()));
        let file = File::create_new(&partial)?;
        let archive = if name == stem {
            archive.to_path_buf()
        } else {
            free_backup_path(parent, name)
        };
        Ok((archive, partial, file))
    })?;
    Ok(created)
}

fn publish(partial: &Path, wanted: PathBuf) -> io::Result<PathBuf> {
    let mut archive = wanted;
    while let Err(error) = File::create_new(&archive) {
        let (Some(folder), Some(stem)) = (archive.parent(), archive.file_stem()) else {
            return Err(error);
        };
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        archive = free_backup_path(folder, &stem.to_string_lossy());
    }
    fs::rename(partial, &archive).inspect_err(|_| {
        let _ = fs::remove_file(&archive);
    })?;
    if let Some(folder) = archive.parent() {
        delivery::settle_folder(folder);
    }
    Ok(archive)
}

#[must_use]
pub fn free_backup_path(folder: &Path, stem: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.{BACKUP_EXTENSION}"));
    if first.symlink_metadata().is_err() {
        return first;
    }
    (2..=u32::MAX)
        .map(|number| folder.join(format!("{stem} ({number}).{BACKUP_EXTENSION}")))
        .find(|candidate| candidate.symlink_metadata().is_err())
        .unwrap_or(first)
}
