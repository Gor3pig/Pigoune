use std::ffi::OsString;
use std::fs::{self, File};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::{Connection, Error, OpenFlags, ffi};

use super::{LibraryError, layout, schema};

const EXCLUSIVE_VFS: &str = "unix-excl";
const JOURNAL_SUFFIX: &str = "-journal";
const HEADER_BYTES: usize = 72;
const HEADER_START: &[u8] = b"SQLite format 3\0";
const APPLICATION_ID_POSITION: usize = 68;
const STILL_FOR: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Trace {
    inode: u64,
    length: u64,
    modified: (i64, i64),
}

type Traces = [Option<Trace>; 2];

#[derive(Debug, Clone)]
pub struct InterruptedWrite {
    root: PathBuf,
    seen_at: Instant,
    library: Traces,
    details: Traces,
}

#[derive(Debug, Clone, Copy)]
pub enum Repair<'a> {
    NotAskedYet,
    LeftForLater,
    Accepted(&'a InterruptedWrite),
}

impl InterruptedWrite {
    #[must_use]
    pub fn seen_in(root: &Path) -> Self {
        let library = traces_of(&layout::database_path(root));
        let details = traces_of(&layout::details_path(root));
        Self {
            root: root.to_path_buf(),
            seen_at: Instant::now(),
            library,
            details,
        }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn time_before_repair(&self) -> Duration {
        STILL_FOR.saturating_sub(self.seen_at.elapsed())
    }

    pub(super) fn undo_in_library(&self) -> Result<(), LibraryError> {
        let database = layout::database_path(&self.root);
        self.ensure_nothing_moved(&database, &self.library)?;
        self.ensure_nothing_moved(&layout::details_path(&self.root), &self.details)?;
        if !journal_of(&database).exists() {
            return Ok(());
        }
        if belongs_to_another_application(&database) {
            return Err(LibraryError::NotALibrary(self.root.clone()));
        }
        let connection = open_alone(&database)?;
        if !schema::ensure_is_pigoune_database(&connection)? {
            return Err(LibraryError::NotALibrary(self.root.clone()));
        }
        Ok(replace_what_the_journal_holds(&connection)?)
    }

    pub(super) fn undo_in_details(&self) -> Result<(), LibraryError> {
        let database = layout::details_path(&self.root);
        self.ensure_nothing_moved(&database, &self.details)?;
        Ok(replace_what_the_journal_holds(&open_alone(&database)?)?)
    }

    fn ensure_nothing_moved(&self, database: &Path, seen: &Traces) -> Result<(), LibraryError> {
        let is_settled = self.time_before_repair().is_zero();
        if is_settled && *seen == traces_of(database) {
            Ok(())
        } else {
            Err(LibraryError::InUse)
        }
    }
}

fn journal_of(database: &Path) -> PathBuf {
    let mut journal = OsString::from(database);
    journal.push(JOURNAL_SUFFIX);
    PathBuf::from(journal)
}

fn traces_of(database: &Path) -> Traces {
    [trace_of(database), trace_of(&journal_of(database))]
}

fn trace_of(file: &Path) -> Option<Trace> {
    let metadata = fs::symlink_metadata(file).ok()?;
    Some(Trace {
        inode: metadata.ino(),
        length: metadata.len(),
        modified: (metadata.mtime(), metadata.mtime_nsec()),
    })
}

pub fn reported(error: LibraryError, root: &Path) -> LibraryError {
    match error {
        LibraryError::Database(error) if cannot_tell_who_writes(&error) => {
            if belongs_to_another_application(&layout::database_path(root)) {
                LibraryError::NotALibrary(root.to_path_buf())
            } else {
                LibraryError::InterruptedWrite
            }
        }
        error => error,
    }
}

fn belongs_to_another_application(database: &Path) -> bool {
    let mut header = [0; HEADER_BYTES];
    let is_read = File::open(database).and_then(|file| file.read_exact_at(&mut header, 0));
    is_read.is_ok()
        && header.starts_with(HEADER_START)
        && header[APPLICATION_ID_POSITION..] != schema::PIGOUNE_APPLICATION_ID.to_be_bytes()
}

pub fn cannot_tell_who_writes(error: &Error) -> bool {
    matches!(
        error,
        Error::SqliteFailure(failure, _)
            if failure.extended_code.get() == ffi::SQLITE_IOERR_CHECKRESERVEDLOCK
    )
}

fn open_alone(database: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags_and_vfs(database, OpenFlags::SQLITE_OPEN_READ_WRITE, EXCLUSIVE_VFS)
}

fn replace_what_the_journal_holds(connection: &Connection) -> rusqlite::Result<()> {
    let same: i32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    connection.pragma_update(None, "user_version", same)
}

#[cfg(test)]
mod tests {
    use std::io::{self, BufRead};
    use std::process::{Command, Stdio};

    use super::super::Library;
    use super::*;

    const ROWS: i64 = 2_000;
    const NAME: &str = "Living";
    const WRITING: &str = "writing";
    const REACHING_THE_DATABASE: u32 = 1;
    const ONLY_IN_THE_JOURNAL: u32 = 4_000;

    fn living(folder: &Path) -> PathBuf {
        folder.join("Living.pigoune")
    }

    fn write_without_finishing(folder: &Path, pages_in_memory: u32) -> Connection {
        drop(Library::create(folder, NAME).expect("library"));
        let connection =
            Connection::open(layout::database_path(&living(folder))).expect("database opens");
        connection
            .execute_batch(&format!(
                "PRAGMA cache_size = {pages_in_memory}; CREATE TABLE notes (text TEXT NOT NULL);"
            ))
            .expect("prepared");
        connection
            .execute(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
                 INSERT INTO notes SELECT 'kept' || printf('%0200d', i) FROM n",
                [ROWS],
            )
            .expect("filled");
        connection
            .execute_batch("BEGIN; UPDATE notes SET text = 'lost' || substr(text, 5);")
            .expect("writing");
        connection
    }

    fn cut_in_the_middle_of_a_write(folder: &Path, pages_in_memory: u32) -> PathBuf {
        let _writing = write_without_finishing(folder, pages_in_memory);
        copied_with_its_journal(folder)
    }

    fn copied_with_its_journal(folder: &Path) -> PathBuf {
        let living = layout::database_path(&living(folder));
        let cut = folder.join("Cut.pigoune");
        fs::create_dir_all(cut.join(layout::FILES_DIR_NAME)).expect("files");
        fs::create_dir_all(cut.join(layout::CACHE_DIR_NAME)).expect("cache");
        let database = layout::database_path(&cut);
        fs::copy(&living, &database).expect("copied");
        fs::copy(journal_of(&living), journal_of(&database)).expect("journal copied");
        cut
    }

    fn seen_long_ago(root: &Path) -> InterruptedWrite {
        InterruptedWrite {
            seen_at: Instant::now().checked_sub(STILL_FOR).expect("earlier"),
            ..InterruptedWrite::seen_in(root)
        }
    }

    fn contents(root: &Path) -> [Vec<u8>; 2] {
        let database = layout::database_path(root);
        [&database, &journal_of(&database)].map(|file| fs::read(file).expect("read"))
    }

    fn kept_rows(root: &Path) -> i64 {
        Connection::open(layout::database_path(root))
            .expect("opens")
            .query_row(
                "SELECT count(*) FROM notes WHERE text LIKE 'kept%'",
                [],
                |row| row.get(0),
            )
            .expect("counted")
    }

    #[test]
    fn an_interrupted_write_is_undone_once_it_is_asked_for() {
        for (pages_in_memory, journal_is_ready) in
            [(REACHING_THE_DATABASE, true), (ONLY_IN_THE_JOURNAL, false)]
        {
            let folder = tempfile::tempdir().expect("folder");
            let root = cut_in_the_middle_of_a_write(folder.path(), pages_in_memory);
            assert_eq!(contents(&root)[1][0] != 0, journal_is_ready);

            seen_long_ago(&root).undo_in_library().expect("undone");

            assert!(!journal_of(&layout::database_path(&root)).exists());
            assert_eq!(kept_rows(&root), ROWS);
            let library = Library::open(&root).expect("opens");
            assert_eq!(
                library.format_version().expect("version"),
                schema::CURRENT_FORMAT_VERSION
            );
        }
    }

    #[test]
    fn repairing_opens_the_library_and_its_details() {
        let folder = tempfile::tempdir().expect("folder");
        let root = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);

        let library = Library::open_after_repair(&seen_long_ago(&root)).expect("opens");

        assert_eq!(library.root(), root);
        assert_eq!(kept_rows(&root), ROWS);
    }

    #[test]
    fn nothing_is_touched_before_the_files_stayed_still_long_enough() {
        let folder = tempfile::tempdir().expect("folder");
        let root = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);
        let before = contents(&root);
        let interrupted = InterruptedWrite::seen_in(&root);
        assert!(interrupted.time_before_repair() > Duration::from_secs(1));

        assert!(matches!(
            Library::open_after_repair(&interrupted),
            Err(LibraryError::InUse)
        ));

        assert_eq!(contents(&root), before);
    }

    #[test]
    fn nothing_is_touched_when_a_file_moved_since_the_question() {
        for changed in [0, 1] {
            let folder = tempfile::tempdir().expect("folder");
            let root = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);
            let interrupted = seen_long_ago(&root);
            let database = layout::database_path(&root);
            let file = [database.clone(), journal_of(&database)][changed].clone();
            let same = fs::read(&file).expect("read");
            fs::write(&file, same).expect("written again");
            let before = contents(&root);

            assert!(matches!(
                Library::open_after_repair(&interrupted),
                Err(LibraryError::InUse)
            ));

            assert_eq!(contents(&root), before);
        }
    }

    #[test]
    fn the_database_of_another_application_is_refused() {
        let folder = tempfile::tempdir().expect("folder");
        let root = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);
        let database = layout::database_path(&root);
        fs::remove_file(journal_of(&database)).expect("removed");
        fs::write(&database, b"").expect("emptied");
        fs::write(journal_of(&database), b"").expect("emptied");

        assert!(matches!(
            seen_long_ago(&root).undo_in_library(),
            Err(LibraryError::NotALibrary(_))
        ));

        assert_eq!(fs::read(&database).expect("read"), b"");
    }

    #[test]
    fn a_write_interrupted_in_another_application_is_left_as_it_is() {
        const ANOTHER_APPLICATION: i32 = 1_234;
        let folder = tempfile::tempdir().expect("folder");
        let writing = write_without_finishing(folder.path(), REACHING_THE_DATABASE);
        writing.execute_batch("ROLLBACK").expect("given up");
        writing
            .pragma_update(None, "application_id", ANOTHER_APPLICATION)
            .expect("renamed");
        writing
            .execute_batch("BEGIN; UPDATE notes SET text = 'lost' || substr(text, 5);")
            .expect("writing");
        let root = copied_with_its_journal(folder.path());
        let before = contents(&root);

        assert!(matches!(
            seen_long_ago(&root).undo_in_library(),
            Err(LibraryError::NotALibrary(_))
        ));

        assert_eq!(contents(&root), before);
        let unanswered = LibraryError::Database(failure(ffi::SQLITE_IOERR_CHECKRESERVEDLOCK));
        assert!(matches!(
            reported(unanswered, &root),
            LibraryError::NotALibrary(_)
        ));
    }

    #[test]
    fn a_library_whose_first_page_was_being_written_is_repaired() {
        for torn in [vec![0; 4_096], vec![0xa5; 512]] {
            let folder = tempfile::tempdir().expect("folder");
            let writing = write_without_finishing(folder.path(), REACHING_THE_DATABASE);
            writing.execute_batch("ROLLBACK").expect("given up");
            writing
                .execute_batch(
                    "BEGIN; CREATE TABLE more (text TEXT);
                     UPDATE notes SET text = 'lost' || substr(text, 5);",
                )
                .expect("writing");
            let root = copied_with_its_journal(folder.path());
            let database = File::options()
                .write(true)
                .open(layout::database_path(&root))
                .expect("opens");
            database.write_all_at(&torn, 0).expect("torn");
            drop(database);
            let unanswered = LibraryError::Database(failure(ffi::SQLITE_IOERR_CHECKRESERVEDLOCK));
            assert!(matches!(
                reported(unanswered, &root),
                LibraryError::InterruptedWrite
            ));

            seen_long_ago(&root).undo_in_library().expect("undone");

            assert_eq!(kept_rows(&root), ROWS);
        }
    }

    #[test]
    fn the_library_is_not_repaired_when_only_its_details_moved() {
        let folder = tempfile::tempdir().expect("folder");
        let root = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);
        let interrupted = seen_long_ago(&root);
        fs::write(journal_of(&layout::details_path(&root)), b"moving").expect("written");
        let before = contents(&root);

        assert!(matches!(
            Library::open_after_repair(&interrupted),
            Err(LibraryError::InUse)
        ));

        assert_eq!(contents(&root), before);
    }

    #[test]
    fn details_too_damaged_to_be_repaired_are_said_to_be_damaged() {
        let folder = tempfile::tempdir().expect("folder");
        drop(Library::create(folder.path(), NAME).expect("library"));
        let root = living(folder.path());
        let details = layout::details_path(&root);
        fs::write(&details, [0xa5; 8_192]).expect("damaged");
        fs::write(journal_of(&details), [0; 4_096]).expect("journal");

        let refused = seen_long_ago(&root).undo_in_details();

        assert!(matches!(
            refused,
            Err(LibraryError::Database(Error::SqliteFailure(failure, _)))
                if failure.code == rusqlite::ErrorCode::NotADatabase
        ));
    }

    fn failure(code: i32) -> Error {
        Error::SqliteFailure(ffi::Error::new(code), None)
    }

    #[test]
    fn only_the_question_left_unanswered_is_reported_as_an_interrupted_write() {
        let folder = tempfile::tempdir().expect("folder");
        drop(Library::create(folder.path(), NAME).expect("library"));
        let root = living(folder.path());
        let failure = |code| reported(LibraryError::Database(failure(code)), &root);

        assert!(matches!(
            failure(ffi::SQLITE_IOERR_CHECKRESERVEDLOCK),
            LibraryError::InterruptedWrite
        ));
        for other in [ffi::SQLITE_IOERR_READ, ffi::SQLITE_IOERR, ffi::SQLITE_BUSY] {
            assert!(matches!(failure(other), LibraryError::Database(_)));
        }
        assert!(matches!(
            reported(LibraryError::Damaged, &root),
            LibraryError::Damaged
        ));
    }

    #[test]
    fn a_write_that_the_system_knows_about_is_never_undone() {
        const WRITER: &str = "PIGOUNE_TEST_WRITER_FOLDER";
        const THIS_TEST: &str = concat!(
            "library::interrupted_write::tests::",
            "a_write_that_the_system_knows_about_is_never_undone"
        );
        if let Some(folder) = std::env::var_os(WRITER) {
            let connection = write_without_finishing(Path::new(&folder), REACHING_THE_DATABASE);
            eprintln!("{WRITING}");
            io::stdin().read_line(&mut String::new()).expect("told");
            connection.execute_batch("COMMIT").expect("committed");
            return;
        }
        let folder = tempfile::tempdir().expect("folder");
        let mut writer = Command::new(std::env::current_exe().expect("this program"))
            .args([THIS_TEST, "--exact", "--nocapture"])
            .env(WRITER, folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the other program starts");
        let said = io::BufReader::new(writer.stderr.take().expect("messages"));
        assert!(
            said.lines()
                .map_while(Result::ok)
                .any(|line| line == WRITING)
        );
        let root = living(folder.path());

        let refused = seen_long_ago(&root).undo_in_library();

        assert!(refused.is_err());
        assert!(journal_of(&layout::database_path(&root)).exists());
        drop(writer.stdin.take());
        assert!(writer.wait().expect("ends").success());
        assert_eq!(kept_rows(&root), 0, "the other program finished");
    }
}
