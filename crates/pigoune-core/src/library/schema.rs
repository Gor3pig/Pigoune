use std::path::Path;

use rusqlite::{Connection, ErrorCode};

use super::{LibraryError, animation_recheck, buckets, details_store, dimension_recheck};

pub const CURRENT_FORMAT_VERSION: u32 = 19;
pub const FORMAT_MOVING_VISUAL_DETAILS: u32 = 12;
pub const PIGOUNE_APPLICATION_ID: i32 = 0x5049_4755;
const PAGE_CACHE_KIB: i64 = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStop {
    BeforeCommit,
    AfterCommit,
}

enum Migration {
    Statements(&'static str),
    RecheckAnimations,
    RecordBucketedPaths,
    MoveVisualDetails,
    AnnotationsAndOrientation,
    AddDuplicateSkipping,
    AddFileDates,
    AddOrdersAndCriteria,
    AcceptPhotoshop,
    AcceptLayeredFormats,
    AcceptGimpAndPageFormats,
}

const FIRST_READING_VERSIONS: [&str; CURRENT_FORMAT_VERSION as usize] = [
    "1.0", "1.4", "1.5", "1.6", "2.0", "2.0", "2.0", "2.2", "2.5", "2.10", "2.11", "2.12", "3.0",
    "3.1", "3.4", "3.5", "3.6", "4.0", "4.5",
];

#[must_use]
pub fn oldest_compatible_version(format_version: u32) -> Option<&'static str> {
    let index = usize::try_from(format_version.checked_sub(1)?).ok()?;
    FIRST_READING_VERSIONS.get(index).copied()
}

const MIGRATIONS: [Migration; CURRENT_FORMAT_VERSION as usize] = [
    Migration::Statements(include_str!("migrations/v1.sql")),
    Migration::RecheckAnimations,
    Migration::RecordBucketedPaths,
    Migration::Statements(include_str!("migrations/v4.sql")),
    Migration::Statements(include_str!("migrations/v5.sql")),
    Migration::Statements(include_str!("migrations/v6.sql")),
    Migration::Statements(include_str!("migrations/v7.sql")),
    Migration::Statements(include_str!("migrations/v8.sql")),
    Migration::Statements(include_str!("migrations/v9.sql")),
    Migration::Statements(include_str!("migrations/v10.sql")),
    Migration::Statements(include_str!("migrations/v11.sql")),
    Migration::MoveVisualDetails,
    Migration::AnnotationsAndOrientation,
    Migration::AddDuplicateSkipping,
    Migration::AcceptPhotoshop,
    Migration::AcceptLayeredFormats,
    Migration::AcceptGimpAndPageFormats,
    Migration::AddFileDates,
    Migration::AddOrdersAndCriteria,
];

pub fn configure_connection(connection: &Connection) -> Result<(), LibraryError> {
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "journal_mode", "DELETE")?;
    connection.pragma_update(None, "synchronous", "FULL")?;
    connection.pragma_update(None, "secure_delete", true)?;
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.pragma_update(None, "cache_size", -PAGE_CACHE_KIB)?;
    Ok(())
}

pub fn initialize_new_database(
    connection: &mut Connection,
    root: &Path,
) -> Result<(), LibraryError> {
    connection.pragma_update(None, "application_id", PIGOUNE_APPLICATION_ID)?;
    migrate_to_current_version(connection, root)
}

pub fn ensure_is_pigoune_database(connection: &Connection) -> Result<bool, LibraryError> {
    match connection.pragma_query_value(None, "application_id", |row| row.get::<_, i32>(0)) {
        Ok(application_id) => Ok(application_id == PIGOUNE_APPLICATION_ID),
        Err(error) if is_not_a_database(&error) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub fn ensure_is_intact(connection: &Connection) -> Result<(), LibraryError> {
    let verdict: String = connection.pragma_query_value(None, "quick_check", |row| row.get(0))?;
    if verdict == "ok" {
        Ok(())
    } else {
        Err(LibraryError::Damaged)
    }
}

pub fn ensure_is_writable(connection: &Connection) -> Result<(), LibraryError> {
    if connection.is_readonly(rusqlite::MAIN_DB)? {
        Err(LibraryError::PermissionDenied)
    } else {
        Ok(())
    }
}

pub fn read_format_version(connection: &Connection) -> Result<u32, LibraryError> {
    Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

pub fn migrate_to_current_version(
    connection: &mut Connection,
    root: &Path,
) -> Result<(), LibraryError> {
    migrate_reaching(connection, root, &mut |_| {})
}

#[cfg(feature = "migration-stops")]
pub fn migrate_halting_at(
    connection: &mut Connection,
    root: &Path,
    stop: MigrationStop,
) -> Result<(), LibraryError> {
    migrate_reaching(connection, root, &mut |reached| {
        if reached == stop {
            std::process::abort();
        }
    })
}

fn migrate_reaching(
    connection: &mut Connection,
    root: &Path,
    reached: &mut dyn FnMut(MigrationStop),
) -> Result<(), LibraryError> {
    let found = read_format_version(connection)?;
    if found > CURRENT_FORMAT_VERSION {
        return Err(LibraryError::NewerFormat {
            found,
            supported: CURRENT_FORMAT_VERSION,
        });
    }
    if found == CURRENT_FORMAT_VERSION {
        return Ok(());
    }

    let transaction = connection.transaction()?;
    for (version, migration) in (1..=CURRENT_FORMAT_VERSION).zip(MIGRATIONS) {
        if version > found {
            apply(&transaction, &migration, root)?;
        }
    }
    transaction.pragma_update(None, "user_version", CURRENT_FORMAT_VERSION)?;
    reached(MigrationStop::BeforeCommit);
    transaction.commit()?;
    reached(MigrationStop::AfterCommit);
    Ok(())
}

fn apply(connection: &Connection, migration: &Migration, root: &Path) -> Result<(), LibraryError> {
    match migration {
        Migration::Statements(statements) => Ok(connection.execute_batch(statements)?),
        Migration::RecheckAnimations => animation_recheck::mark_animated_assets(connection, root),
        Migration::RecordBucketedPaths => buckets::record_bucketed_paths(connection),
        Migration::AnnotationsAndOrientation => {
            connection.execute_batch(include_str!("migrations/v13.sql"))?;
            dimension_recheck::correct_oriented_dimensions(connection, root)
        }
        Migration::AddDuplicateSkipping => add_duplicate_skipping(connection),
        Migration::AddFileDates => add_file_dates(connection),
        Migration::AddOrdersAndCriteria => add_orders_and_criteria(connection),
        Migration::AcceptPhotoshop
        | Migration::AcceptLayeredFormats
        | Migration::AcceptGimpAndPageFormats => Ok(()),
        Migration::MoveVisualDetails => {
            connection.execute_batch(include_str!("migrations/v12.sql"))?;
            details_store::move_out_of_assets(connection, root)
        }
    }
}

fn add_duplicate_skipping(connection: &Connection) -> Result<(), LibraryError> {
    let present: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('collections') WHERE name = 'skip_duplicates')",
        [],
        |row| row.get(0),
    )?;
    if present {
        return Ok(());
    }
    Ok(connection.execute_batch(include_str!("migrations/v14.sql"))?)
}

fn add_file_dates(connection: &Connection) -> Result<(), LibraryError> {
    let present: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('assets') WHERE name = 'file_created_at_unix_ms')",
        [],
        |row| row.get(0),
    )?;
    if present {
        return Ok(());
    }
    Ok(connection.execute_batch(include_str!("migrations/v18.sql"))?)
}

fn add_orders_and_criteria(connection: &Connection) -> Result<(), LibraryError> {
    connection.execute_batch(include_str!("migrations/v19.sql"))?;
    for (table, column, definition) in [
        (
            "collections",
            "hand_ordered",
            "INTEGER NOT NULL DEFAULT 0 CHECK (hand_ordered IN (0, 1))",
        ),
        ("smart_collections", "criteria", "TEXT NOT NULL DEFAULT ''"),
    ] {
        let present: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            [table, column],
            |row| row.get(0),
        )?;
        if !present {
            connection.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} {definition};"
            ))?;
        }
    }
    Ok(())
}

fn is_not_a_database(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::NotADatabase)
}

#[cfg(test)]
mod tests {
    use super::{
        CURRENT_FORMAT_VERSION, PAGE_CACHE_KIB, configure_connection, oldest_compatible_version,
    };

    #[test]
    fn a_connection_keeps_a_page_cache_large_enough_for_a_whole_library() {
        let connection = rusqlite::Connection::open_in_memory().expect("opens");

        configure_connection(&connection).expect("configured");

        let size: i64 = connection
            .pragma_query_value(None, "cache_size", |row| row.get(0))
            .expect("readable");
        assert_eq!(size, -PAGE_CACHE_KIB);
    }

    #[test]
    fn every_format_names_the_first_version_of_pigoune_able_to_read_it() {
        assert_eq!(oldest_compatible_version(1), Some("1.0"));
        assert_eq!(oldest_compatible_version(2), Some("1.4"));
        assert_eq!(oldest_compatible_version(3), Some("1.5"));
        assert_eq!(oldest_compatible_version(4), Some("1.6"));
        assert_eq!(oldest_compatible_version(5), Some("2.0"));
        assert_eq!(oldest_compatible_version(6), Some("2.0"));
        assert_eq!(oldest_compatible_version(7), Some("2.0"));
        assert_eq!(oldest_compatible_version(8), Some("2.2"));
        assert_eq!(oldest_compatible_version(9), Some("2.5"));
        assert_eq!(oldest_compatible_version(10), Some("2.10"));
        assert_eq!(oldest_compatible_version(11), Some("2.11"));
        assert_eq!(oldest_compatible_version(12), Some("2.12"));
        assert_eq!(oldest_compatible_version(13), Some("3.0"));
        assert_eq!(oldest_compatible_version(14), Some("3.1"));
        assert_eq!(oldest_compatible_version(15), Some("3.4"));
        assert_eq!(oldest_compatible_version(16), Some("3.5"));
        assert_eq!(oldest_compatible_version(18), Some("4.0"));
        assert_eq!(oldest_compatible_version(19), Some("4.5"));
        assert!(oldest_compatible_version(CURRENT_FORMAT_VERSION).is_some());
        assert_eq!(oldest_compatible_version(0), None);
        assert_eq!(oldest_compatible_version(CURRENT_FORMAT_VERSION + 1), None);
    }
}
