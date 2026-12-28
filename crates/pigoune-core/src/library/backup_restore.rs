use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;
use zip::ZipArchive;

use super::backup::BackupError;
use super::backup_io::{BackupPhase, BackupProgress, Meter};
use super::delivery::{self, Delivery};
use super::portable_name::with_accepted_name;
use super::staging::StagingDir;
use super::{LibraryError, layout, schema};

const NAME_LENGTH_OFFSET: u64 = 26;
const NAME_OFFSET: u64 = 30;

struct Item {
    index: usize,
    relative: PathBuf,
    size: u64,
}

struct Contents {
    folder_name: String,
    items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReport {
    pub library: PathBuf,
    pub missing: usize,
}

struct Extracted {
    renamed: Vec<(PathBuf, PathBuf)>,
    missing: usize,
}

pub fn restore_backup(
    archive: &Path,
    parent: &Path,
    progress: impl FnMut(BackupProgress) -> ControlFlow<()>,
) -> Result<Option<RestoreReport>, BackupError> {
    if !parent.is_dir() {
        return Err(LibraryError::NotFound(parent.to_path_buf()).into());
    }
    let mut reader = ZipArchive::new(File::open(archive)?)?;
    let contents = read_contents(&mut reader)?;
    let total = contents.items.iter().map(|item| item.size).sum();
    let (folder_name, staging) = with_accepted_name(&contents.folder_name, |name| {
        check_that_the_drive_accepts(&free_destination(parent, name))?;
        let shortened: String = name.chars().take(80).collect();
        let path = parent.join(format!(".{shortened}.{}.partial", Uuid::now_v7()));
        StagingDir::create(path).map(|staging| (name.to_owned(), staging))
    })?;
    let destination = free_destination(parent, &folder_name);
    let mut meter = Meter::new(BackupPhase::Restoring, total, progress);
    let (extracted, refused) = delivery::delivering(contents.items.len(), |deliver| {
        extract_items(
            archive,
            &mut reader,
            &contents.items,
            staging.path(),
            &mut meter,
            deliver,
        )
    });
    let ControlFlow::Continue(Extracted { renamed, missing }) = extracted? else {
        return Ok(None);
    };
    if let Some(refused) = refused.into_iter().next() {
        return Err(refused.error.into());
    }
    if !renamed.is_empty() {
        record_new_names(&staging.path().join(layout::DATABASE_FILE_NAME), &renamed)?;
    }
    fs::create_dir_all(layout::files_dir(staging.path()))?;
    staging.promote_to(&destination)?;
    delivery::settle_folder(parent);
    Ok(Some(RestoreReport {
        library: destination,
        missing,
    }))
}

fn extract_items<F: FnMut(BackupProgress) -> ControlFlow<()>>(
    archive: &Path,
    reader: &mut ZipArchive<File>,
    items: &[Item],
    root: &Path,
    meter: &mut Meter<F>,
    deliver: &dyn Fn(Delivery<()>),
) -> Result<ControlFlow<(), Extracted>, BackupError> {
    let mut renamed = Vec::new();
    let mut missing = 0;
    for item in items {
        if let Some(folder) = root.join(&item.relative).parent() {
            fs::create_dir_all(folder)?;
        }
        let (relative, mut file) = create_accepted_file(root, &item.relative)?;
        let ControlFlow::Continue(bytes) = extract_item(reader, item, &mut file, meter)? else {
            return Ok(ControlFlow::Break(()));
        };
        let path = root.join(&relative);
        if item.relative == Path::new(layout::DATABASE_FILE_NAME) {
            check_database(&path)?;
            let absent = missing_files(&path, items)?;
            missing = absent.len();
            if let Some(first) = absent.into_iter().next()
                && has_an_altered_name(reader, &mut File::open(archive)?)?
            {
                return Err(BackupError::Damaged(first));
            }
        }
        deliver(Delivery {
            file,
            path,
            bytes,
            tag: (),
        });
        if relative != item.relative {
            renamed.push((item.relative.clone(), relative));
        }
    }
    Ok(ControlFlow::Continue(Extracted { renamed, missing }))
}

fn check_that_the_drive_accepts(folder: &Path) -> io::Result<()> {
    fs::create_dir(folder)?;
    fs::remove_dir(folder)
}

fn read_contents(reader: &mut ZipArchive<File>) -> Result<Contents, BackupError> {
    let mut folder_name: Option<String> = None;
    let mut items = Vec::new();
    let mut names = Vec::with_capacity(reader.len());
    for index in 0..reader.len() {
        let entry = reader.by_index(index)?;
        let name = entry.name().map_err(|_| BackupError::NotABackup)?;
        names.push((name.into_owned(), entry.size()));
    }
    let repacked_on_windows = names.iter().all(|(name, _)| !name.contains('/'));
    for (index, (name, size)) in names.into_iter().enumerate() {
        let name = if repacked_on_windows {
            name.replace('\\', "/")
        } else {
            name
        };
        if name.ends_with('/') {
            continue;
        }
        let name = name.strip_prefix("./").unwrap_or(&name);
        if !name.split('/').all(is_plain_name) {
            return Err(BackupError::NotABackup);
        }
        let (top, inside) = name.split_once('/').unwrap_or((name, ""));
        if folder_name.get_or_insert_with(|| top.to_owned()) != top {
            return Err(BackupError::NotABackup);
        }
        let relative = PathBuf::from(inside);
        if is_restored(&relative) {
            items.push(Item {
                index,
                relative,
                size,
            });
        }
    }
    let folder_name = folder_name.ok_or(BackupError::NotABackup)?;
    let has_database = items
        .iter()
        .any(|item| item.relative == Path::new(layout::DATABASE_FILE_NAME));
    if !has_database {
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

fn create_accepted_file(root: &Path, relative: &Path) -> io::Result<(PathBuf, File)> {
    let name = relative.file_name().unwrap_or_default().to_string_lossy();
    with_accepted_name(&name, |name| {
        let relative = relative.with_file_name(name);
        File::create_new(root.join(&relative)).map(|file| (relative, file))
    })
}

fn record_new_names(database: &Path, renamed: &[(PathBuf, PathBuf)]) -> Result<(), BackupError> {
    let mut connection = Connection::open(database)?;
    let transaction = connection.transaction()?;
    for (archived, restored) in renamed {
        transaction.execute(
            "UPDATE assets SET stored_path = ?2 WHERE stored_path = ?1",
            (archived.to_string_lossy(), restored.to_string_lossy()),
        )?;
    }
    transaction.commit()?;
    Ok(())
}

fn extract_item<F: FnMut(BackupProgress) -> ControlFlow<()>>(
    reader: &mut ZipArchive<File>,
    item: &Item,
    file: &mut File,
    meter: &mut Meter<F>,
) -> Result<ControlFlow<(), u64>, BackupError> {
    let mut entry = reader.by_index(item.index)?;
    match meter.copy(&mut entry, file) {
        Ok(copied) => Ok(copied),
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

fn missing_files(database: &Path, items: &[Item]) -> Result<Vec<String>, BackupError> {
    let archived: HashSet<&Path> = items.iter().map(|item| item.relative.as_path()).collect();
    let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = connection.prepare("SELECT stored_path FROM assets")?;
    let mut missing = Vec::new();
    for path in statement.query_map([], |row| row.get::<_, String>(0))? {
        let path = path?;
        if !archived.contains(Path::new(&path)) {
            missing.push(path);
        }
    }
    Ok(missing)
}

fn has_an_altered_name(
    reader: &mut ZipArchive<File>,
    archive: &mut File,
) -> Result<bool, BackupError> {
    for index in 0..reader.len() {
        let entry = reader.by_index_raw(index)?;
        if name_beside_the_content(archive, entry.header_start())? != entry.name_raw() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn name_beside_the_content(archive: &mut File, header: u64) -> io::Result<Vec<u8>> {
    let mut length = [0_u8; 2];
    archive.seek(SeekFrom::Start(header + NAME_LENGTH_OFFSET))?;
    archive.read_exact(&mut length)?;
    let mut name = vec![0_u8; usize::from(u16::from_le_bytes(length))];
    archive.seek(SeekFrom::Start(header + NAME_OFFSET))?;
    archive.read_exact(&mut name)?;
    Ok(name)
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::ops::ControlFlow;
    use std::path::PathBuf;

    use super::{layout, record_new_names};
    use crate::{AssetView, Library};

    #[test]
    fn a_file_restored_under_an_accepted_name_is_still_found() {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let source = workspace.path().join("shot 12:30.png");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png");
        fs::copy(fixture, &source).expect("copied");
        let mut library = Library::create(workspace.path(), "Essai").expect("library");
        library.import_file(&source, None).expect("imported");
        let assets = library.visible_assets_in(AssetView::All).expect("assets");
        let archived = PathBuf::from(&assets[0].stored_path);
        let restored = archived.with_file_name("shot 12-30.png");
        let root = library.root().to_path_buf();
        drop(library);
        fs::rename(root.join(&archived), root.join(&restored)).expect("renamed");

        record_new_names(
            &root.join(layout::DATABASE_FILE_NAME),
            &[(archived, restored)],
        )
        .expect("recorded");

        let report = Library::open(&root)
            .expect("the library opens")
            .health_plan()
            .expect("plan")
            .run(|_| ControlFlow::Continue(()))
            .expect("not cancelled");
        assert_eq!((report.checked, report.problems()), (1, 0));
    }
}
