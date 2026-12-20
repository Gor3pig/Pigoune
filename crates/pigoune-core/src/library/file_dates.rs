use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileDates {
    pub created_unix_ms: Option<i64>,
    pub modified_unix_ms: Option<i64>,
}

pub fn dates_of(path: &Path) -> FileDates {
    let Ok(metadata) = fs::metadata(path) else {
        return FileDates::default();
    };
    FileDates {
        created_unix_ms: metadata.created().ok().map(unix_ms),
        modified_unix_ms: metadata.modified().ok().map(unix_ms),
    }
}

fn unix_ms(moment: SystemTime) -> i64 {
    match moment.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_millis()).map_or(i64::MIN, |ms| -ms),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, UNIX_EPOCH};

    use super::{dates_of, unix_ms};

    #[test]
    fn a_moment_after_the_epoch_counts_milliseconds_from_it() {
        assert_eq!(unix_ms(UNIX_EPOCH + Duration::from_millis(1_500)), 1_500);
    }

    #[test]
    fn a_moment_before_the_epoch_is_negative() {
        assert_eq!(unix_ms(UNIX_EPOCH - Duration::from_millis(2_000)), -2_000);
    }

    #[test]
    fn the_modification_date_of_a_file_is_the_one_that_was_set() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("a.png");
        let file = File::create(&path).expect("file");
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
            .expect("date set");
        drop(file);
        assert_eq!(dates_of(&path).modified_unix_ms, Some(1_000_000_000_000));
    }

    #[test]
    fn a_file_that_cannot_be_read_has_no_dates() {
        let folder = tempfile::tempdir().expect("folder");
        let dates = dates_of(&folder.path().join("missing.png"));
        assert_eq!(dates.created_unix_ms, None);
        assert_eq!(dates.modified_unix_ms, None);
        assert!(fs::metadata(folder.path()).is_ok());
    }
}
