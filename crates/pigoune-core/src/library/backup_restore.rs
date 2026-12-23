use std::fs::{self, File};
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;
use zip::ZipArchive;

use super::backup::BackupError;
use super::backup_io::{BackupPhase, BackupProgress, Meter};
use super::staging::StagingDir;
use super::{LibraryError, layout, schema};

struct Item {
    index: usize,
    relative: PathBuf,
    size: u64,
}

struct Contents {
    folder_name: String,
    items: Vec<Item>,
}

pub fn restore_backup(
    archive: &Path,
    parent: &Path,
    progress: impl FnMut(BackupProgress) -> ControlFlow<()>,
) -> Result<Option<PathBuf>, BackupError> {
    if !parent.is_dir() {
        return Err(LibraryError::NotFound(parent.to_path_buf()).into());
    }
    let mut reader = ZipArchive::new(File::open(archive)?)?;
    let contents = read_contents(&mut reader)?;
    let total = contents.items.iter().map(|item| item.size).sum();
    let destination = free_destination(parent, &contents.folder_name);
    let shortened: String = contents.folder_name.chars().take(80).collect();
    let staging =
        StagingDir::create(parent.join(format!(".{shortened}.{}.partial", Uuid::now_v7())))?;
    let mut meter = Meter::new(BackupPhase::Restoring, total, progress);
    for item in &contents.items {
        let target = staging.path().join(&item.relative);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        if extract_item(&mut reader, item, &target, &mut meter)?.is_break() {
            return Ok(None);
        }
        if item.relative == Path::new(layout::DATABASE_FILE_NAME) {
            check_database(&target)?;
        }
    }
    fs::create_dir_all(layout::files_dir(staging.path()))?;
    staging.promote_to(&destination)?;
    Ok(Some(destination))
}

fn read_contents(reader: &mut ZipArchive<File>) -> Result<Contents, BackupError> {
    let mut folder_name: Option<String> = None;
    let mut items = Vec::new();
    for index in 0..reader.len() {
        let entry = reader.by_index(index)?;
        let name = entry.name().map_err(|_| BackupError::NotABackup)?;
        if name.ends_with('/') {
            continue;
        }
        if !name.split('/').all(is_plain_name) {
            return Err(BackupError::NotABackup);
        }
        let (top, inside) = name.split_once('/').unwrap_or((&name, ""));
        if folder_name.get_or_insert_with(|| top.to_owned()) != top {
            return Err(BackupError::NotABackup);
        }
        let relative = PathBuf::from(inside);
        if is_restored(&relative) {
            items.push(Item {
                index,
                relative,
                size: entry.size(),
            });
        }
    }
    let folder_name = folder_name.ok_or(BackupError::NotABackup)?;
    let has_database = items
        .iter()
        .any(|item| item.relative == Path::new(layout::DATABASE_FILE_NAME));
    if !has_database || layout::library_folder_name(&folder_name).is_err() {
        return Err(BackupError::NotABackup);
    }
    items.sort_by_key(|item| item.relative != Path::new(layout::DATABASE_FILE_NAME));
    Ok(Contents { folder_name, items })
}

fn is_plain_name(part: &str) -> bool {
    !matches!(part, "" | "." | "..") && !part.contains('\0')
}

fn is_restored(relative: &Path) -> bool {
    relative == Path::new(layout::DATABASE_FILE_NAME)
        || relative.starts_with(layout::FILES_DIR_NAME) && relative.components().count() > 1
}

fn extract_item<F: FnMut(BackupProgress) -> ControlFlow<()>>(
    reader: &mut ZipArchive<File>,
    item: &Item,
    target: &Path,
    meter: &mut Meter<F>,
) -> Result<ControlFlow<()>, BackupError> {
    let mut entry = reader.by_index(item.index)?;
    let mut file = File::create_new(target)?;
    match meter.copy(&mut entry, &mut file) {
        Ok(ControlFlow::Continue(_)) => Ok(ControlFlow::Continue(())),
        Ok(ControlFlow::Break(())) => Ok(ControlFlow::Break(())),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => Err(BackupError::Damaged(
            item.relative.to_string_lossy().into_owned(),
        )),
        Err(error) => Err(error.into()),
    }
}

fn check_database(database: &Path) -> Result<(), BackupError> {
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if !schema::ensure_is_pigoune_database(&connection)? {
        return Err(BackupError::NotABackup);
    }
    let found = schema::read_format_version(&connection)?;
    if found > schema::CURRENT_FORMAT_VERSION {
        return Err(BackupError::NewerFormat {
            found,
            supported: schema::CURRENT_FORMAT_VERSION,
        });
    }
    schema::ensure_is_intact(&connection)?;
    Ok(())
}

fn free_destination(parent: &Path, folder_name: &str) -> PathBuf {
    let first = parent.join(folder_name);
    if first.symlink_metadata().is_err() {
        return first;
    }
    let base = folder_name
        .strip_suffix(&format!(".{}", layout::LIBRARY_EXTENSION))
        .unwrap_or(folder_name);
    (2..=u32::MAX)
        .map(|number| parent.join(format!("{base} ({number}).{}", layout::LIBRARY_EXTENSION)))
        .find(|candidate| candidate.symlink_metadata().is_err())
        .unwrap_or(first)
}
