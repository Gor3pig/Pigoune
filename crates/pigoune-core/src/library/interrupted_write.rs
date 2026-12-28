use std::path::Path;

use rusqlite::{Connection, Error, OpenFlags, ffi};

const EXCLUSIVE_VFS: &str = "unix-excl";

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    open_checked_by(path, first_read)
}

fn open_checked_by(
    path: &Path,
    read: impl FnOnce(&Connection) -> rusqlite::Result<()>,
) -> rusqlite::Result<Connection> {
    let connection = open_normally(path)?;
    match read(&connection) {
        Err(error) if cannot_tell_who_writes(&error) => {
            drop(connection);
            undo(path)?;
            open_normally(path)
        }
        _ => Ok(connection),
    }
}

pub fn cannot_tell_who_writes(error: &Error) -> bool {
    matches!(
        error,
        Error::SqliteFailure(failure, _)
            if failure.extended_code.get() == ffi::SQLITE_IOERR_CHECKRESERVEDLOCK
    )
}

pub fn undo(path: &Path) -> rusqlite::Result<()> {
    let connection = Connection::open_with_flags_and_vfs(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE,
        EXCLUSIVE_VFS,
    )?;
    first_read(&connection)?;
    replace_what_the_journal_holds(&connection)
}

fn replace_what_the_journal_holds(connection: &Connection) -> rusqlite::Result<()> {
    let same: i32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    connection.pragma_update(None, "user_version", same)
}

fn open_normally(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
}

fn first_read(connection: &Connection) -> rusqlite::Result<()> {
    connection.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::io::{self, BufRead};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use super::*;

    const ROWS: i64 = 2_000;
    const LIVING: &str = "living.db";
    const WRITING: &str = "writing";

    fn journal_of(database: &Path) -> PathBuf {
        let mut journal = database.as_os_str().to_owned();
        journal.push("-journal");
        PathBuf::from(journal)
    }

    const REACHING_THE_DATABASE: u32 = 1;
    const ONLY_IN_THE_JOURNAL: u32 = 4_000;

    fn write_without_finishing(folder: &Path, pages_in_memory: u32) -> Connection {
        let living = folder.join(LIVING);
        let connection = Connection::open(&living).expect("opens");
        connection
            .execute_batch(&format!(
                "PRAGMA cache_size = {pages_in_memory}; PRAGMA user_version = 18;
                 CREATE TABLE notes (text TEXT NOT NULL);"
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
        let living = folder.join(LIVING);
        let cut = folder.join("cut.db");
        fs::copy(&living, &cut).expect("copied");
        fs::copy(journal_of(&living), journal_of(&cut)).expect("journal copied");
        cut
    }

    fn kept_rows(connection: &Connection) -> i64 {
        connection
            .query_row(
                "SELECT count(*) FROM notes WHERE text LIKE 'kept%'",
                [],
                |row| row.get(0),
            )
            .expect("counted")
    }

    fn unanswered_question() -> Error {
        Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_IOERR_CHECKRESERVEDLOCK), None)
    }

    #[test]
    fn an_interrupted_write_is_undone_when_the_system_cannot_tell_who_writes() {
        for (pages_in_memory, journal_is_ready) in
            [(REACHING_THE_DATABASE, true), (ONLY_IN_THE_JOURNAL, false)]
        {
            let folder = tempfile::tempdir().expect("folder");
            let database = cut_in_the_middle_of_a_write(folder.path(), pages_in_memory);
            let journal = fs::read(journal_of(&database)).expect("journal");
            assert_eq!(journal[0] != 0, journal_is_ready);

            let connection =
                open_checked_by(&database, |_| Err(unanswered_question())).expect("opens again");

            assert!(!journal_of(&database).exists(), "gone before reopening");
            assert_eq!(kept_rows(&connection), ROWS);
            let others = Connection::open(&database).expect("not kept for ourselves");
            assert_eq!(kept_rows(&others), ROWS);
            let version: i32 = others
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .expect("version");
            assert_eq!(version, 18);
        }
    }

    #[test]
    fn a_database_that_reads_well_or_fails_otherwise_is_left_to_the_usual_path() {
        let folder = tempfile::tempdir().expect("folder");
        let database = cut_in_the_middle_of_a_write(folder.path(), REACHING_THE_DATABASE);
        let reads = Cell::new(0);

        for answer in [
            Ok(()),
            Err(Error::SqliteFailure(
                ffi::Error::new(ffi::SQLITE_IOERR_READ),
                None,
            )),
        ] {
            let opened = open_checked_by(&database, |_| {
                reads.set(reads.get() + 1);
                answer
            });
            assert!(opened.is_ok());
            assert!(journal_of(&database).exists(), "nothing was touched");
        }
        assert_eq!(reads.get(), 2);
    }

    #[test]
    fn a_write_in_progress_in_another_program_is_never_undone() {
        const WRITER: &str = "PIGOUNE_TEST_WRITER_FOLDER";
        const THIS_TEST: &str = concat!(
            "library::interrupted_write::tests::",
            "a_write_in_progress_in_another_program_is_never_undone"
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
        let database = folder.path().join(LIVING);

        let refused = undo(&database);

        assert!(refused.is_err());
        assert!(journal_of(&database).exists());
        drop(writer.stdin.take());
        assert!(writer.wait().expect("ends").success());
        let connection = open(&database).expect("opens");
        assert_eq!(kept_rows(&connection), 0, "the other program finished");
    }
}
