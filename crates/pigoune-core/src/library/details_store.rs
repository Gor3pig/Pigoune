use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use rusqlite::{Connection, ErrorCode};

use super::interrupted_write::{self, Repair};
use super::{AssetId, LibraryError, layout};

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS details.asset_details (
    asset_id TEXT PRIMARY KEY NOT NULL,
    detail BLOB NOT NULL
);
DROP TABLE IF EXISTS details.asset_texts;
CREATE TABLE IF NOT EXISTS details.image_texts (
    asset_id TEXT PRIMARY KEY NOT NULL,
    recipe TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    text TEXT NOT NULL,
    words TEXT NOT NULL
);";
const EMPTY_IMAGES_LOOKED_AT: i64 = 1;
const DETAILS_CACHE_KIB: i64 = 65_536;
const FILE_SETTINGS: &str = "PRAGMA details.journal_mode = DELETE;
    PRAGMA details.synchronous = NORMAL;
    PRAGMA details.secure_delete = ON;";

pub fn attach(
    connection: &Connection,
    root: &Path,
    repair: Repair<'_>,
) -> Result<(), LibraryError> {
    let path = layout::details_path(root);
    let mut opened = open_attached(connection, &path);
    if opened
        .as_ref()
        .is_err_and(interrupted_write::cannot_tell_who_writes)
    {
        let interrupted = match repair {
            Repair::NotAskedYet => return Err(LibraryError::InterruptedWrite),
            Repair::LeftForLater => return keep_in_memory(connection),
            Repair::Accepted(interrupted) => interrupted,
        };
        let _ = connection.execute_batch("DETACH DATABASE details");
        opened = match interrupted.undo_in_details() {
            Ok(()) => open_attached(connection, &path),
            Err(LibraryError::Database(error)) => Err(error),
            Err(LibraryError::Damaged) => Err(damaged()),
            Err(_) => return keep_in_memory(connection),
        };
    }
    match opened.and_then(|()| check_intact(connection)) {
        Ok(()) => {
            forget_orphans(connection);
            analyse_empty_images_once_more(connection);
            return Ok(());
        }
        Err(error) if is_damage(&error) => {}
        Err(_) => return keep_in_memory(connection),
    }
    let _ = connection.execute_batch("DETACH DATABASE details");
    let _ = fs::remove_file(&path);
    let mut journal = path.clone().into_os_string();
    journal.push("-journal");
    let _ = fs::remove_file(journal);
    if open_attached(connection, &path).is_err() {
        return keep_in_memory(connection);
    }
    analyse_empty_images_once_more(connection);
    Ok(())
}

fn keep_in_memory(connection: &Connection) -> Result<(), LibraryError> {
    let _ = connection.execute_batch("DETACH DATABASE details");
    connection.execute("ATTACH DATABASE ':memory:' AS details", [])?;
    connection.execute_batch(SCHEMA)?;
    Ok(())
}

fn open_attached(connection: &Connection, path: &Path) -> rusqlite::Result<()> {
    if !path.exists() {
        fs::File::create(path).map_err(io_error)?;
    }
    connection.execute(
        "ATTACH DATABASE ?1 AS details",
        [path.as_os_str().as_bytes()],
    )?;
    connection.execute_batch(FILE_SETTINGS)?;
    connection.pragma_update(Some("details"), "cache_size", -DETAILS_CACHE_KIB)?;
    connection.execute_batch(SCHEMA)
}

fn is_damage(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(failure.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

pub fn forget(connection: &mut Connection, assets: &[AssetId]) {
    let _ = forget_in_one_transaction(connection, assets);
}

fn forget_in_one_transaction(
    connection: &mut Connection,
    assets: &[AssetId],
) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    {
        let mut details =
            transaction.prepare_cached("DELETE FROM details.asset_details WHERE asset_id = ?1")?;
        let mut texts =
            transaction.prepare_cached("DELETE FROM details.image_texts WHERE asset_id = ?1")?;
        for asset in assets {
            details.execute([asset])?;
            texts.execute([asset])?;
        }
    }
    transaction.commit()
}

fn check_intact(connection: &Connection) -> rusqlite::Result<()> {
    let verdict: String =
        connection.pragma_query_value(Some("details"), "quick_check", |row| row.get(0))?;
    if verdict == "ok" {
        Ok(())
    } else {
        Err(damaged())
    }
}

fn damaged() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
        None,
    )
}

fn forget_orphans(connection: &Connection) {
    let _ = connection.execute_batch(
        "DELETE FROM details.asset_details
         WHERE asset_id NOT IN (SELECT id FROM main.assets);
         DELETE FROM details.image_texts
         WHERE asset_id NOT IN (SELECT id FROM main.assets);",
    );
}

fn analyse_empty_images_once_more(connection: &Connection) {
    let is_done = connection
        .pragma_query_value(Some("details"), "user_version", |row| row.get::<_, i64>(0))
        .is_ok_and(|version| version >= EMPTY_IMAGES_LOOKED_AT);
    if is_done {
        return;
    }
    let is_noted =
        connection.pragma_update(Some("details"), "user_version", EMPTY_IMAGES_LOOKED_AT);
    if is_noted.is_ok() {
        let _ = connection.execute(
            "UPDATE main.assets SET colors = NULL, visual_hash = NULL
             WHERE colors = '' AND length(visual_hash) = 0",
            [],
        );
    }
}

pub fn move_out_of_assets(connection: &Connection, root: &Path) -> Result<(), LibraryError> {
    let has_column: bool = connection.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info('assets') WHERE name = 'visual_detail'",
        [],
        |row| row.get(0),
    )?;
    if !has_column {
        return Ok(());
    }
    if copy_to_details_file(connection, root).is_err() {
        return Ok(());
    }
    connection.execute_batch("ALTER TABLE assets DROP COLUMN visual_detail")?;
    Ok(())
}

fn copy_to_details_file(connection: &Connection, root: &Path) -> rusqlite::Result<()> {
    super::cache_guard::ensure_cache_folder(root)
        .map_err(|error| io_error(std::io::Error::other(error.to_string())))?;
    let mut target = Connection::open(layout::details_path(root))?;
    target.execute_batch(&SCHEMA.replace("details.", ""))?;
    let transaction = target.transaction()?;
    {
        let mut insert = transaction
            .prepare("INSERT OR REPLACE INTO asset_details (asset_id, detail) VALUES (?1, ?2)")?;
        let mut statement = connection
            .prepare("SELECT id, visual_detail FROM assets WHERE visual_detail IS NOT NULL")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            insert.execute((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))?;
        }
    }
    transaction.commit()
}

fn io_error(error: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}
