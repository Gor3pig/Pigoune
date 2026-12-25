use std::fs;
use std::path::Path;
use std::time::Duration;

use rusqlite::params;

use super::{
    AssetId, Library, LibraryError, cache_guard, clock, details_store, ignored_duplicates, layout,
};

pub const TRASH_RETENTION: Duration = Duration::from_hours(30 * 24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrashEmptied {
    pub removed: usize,
    pub left_behind: usize,
}

impl Library {
    pub fn empty_trash(&mut self) -> Result<TrashEmptied, LibraryError> {
        self.empty_trash_before(i64::MAX)
    }

    pub fn empty_expired_trash(&mut self) -> Result<TrashEmptied, LibraryError> {
        let retention = i64::try_from(TRASH_RETENTION.as_millis()).unwrap_or(i64::MAX);
        let now = clock::now_unix_ms();
        self.restart_impossible_trash_dates(now)?;
        self.empty_trash_before(now.saturating_sub(retention))
    }

    fn restart_impossible_trash_dates(&mut self, now_unix_ms: i64) -> Result<(), LibraryError> {
        let transaction = self.connection.transaction()?;
        for (table, start) in [
            ("assets", "added_at_unix_ms"),
            ("collections", "created_at_unix_ms"),
        ] {
            transaction.execute(
                &format!(
                    "UPDATE {table} SET trashed_at_unix_ms = ?1 WHERE trashed_at_unix_ms < {start}"
                ),
                params![now_unix_ms],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    fn empty_trash_before(&mut self, limit_unix_ms: i64) -> Result<TrashEmptied, LibraryError> {
        let transaction = self.connection.transaction()?;
        let removed: Vec<AssetId> = {
            let mut statement = transaction.prepare(
                "SELECT id FROM assets WHERE trashed_at_unix_ms IS NOT NULL
                 AND trashed_at_unix_ms <= ?1",
            )?;
            statement
                .query_map([limit_unix_ms], |row| row.get(0))?
                .collect::<Result<_, _>>()?
        };
        transaction.execute(
            "DELETE FROM assets WHERE trashed_at_unix_ms IS NOT NULL AND trashed_at_unix_ms <= ?1",
            params![limit_unix_ms],
        )?;
        let removed_collections = transaction.execute(
            "DELETE FROM collections
             WHERE trashed_at_unix_ms IS NOT NULL AND trashed_at_unix_ms <= ?1",
            params![limit_unix_ms],
        )?;
        ignored_duplicates::forget_dead_actions(&transaction)?;
        transaction.commit()?;
        details_store::forget(&mut self.connection, &removed);
        if !removed.is_empty() || removed_collections > 0 {
            self.history.clear();
        }
        let left_behind = removed
            .iter()
            .filter(|asset| !forget_files(&self.root, **asset))
            .count();
        Ok(TrashEmptied {
            removed: removed.len(),
            left_behind,
        })
    }
}

fn forget_files(root: &Path, asset: AssetId) -> bool {
    let removed = super::storage_guard::remove_asset_folder(root, asset).is_ok();
    forget_thumbnails(root, asset);
    removed
}

pub(super) fn forget_thumbnails(root: &Path, asset: AssetId) {
    forget_annotated_renders(root, asset);
    let thumbnails = layout::thumbnails_dir(root);
    if cache_guard::check_folder(root, &thumbnails).is_err() {
        return;
    }
    let Ok(sizes) = fs::read_dir(thumbnails) else {
        return;
    };
    for size in sizes.flatten() {
        if !size.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let bucket = size.path().join(Path::new(&layout::bucket_name(asset)));
        if fs::symlink_metadata(&bucket).is_ok_and(|metadata| metadata.is_dir()) {
            cache_guard::remove_plain_file(&size.path().join(layout::thumbnail_in_size_dir(asset)));
            if size.file_name().to_string_lossy().ends_with("-drawn") {
                forget_drawings_in(&bucket, asset);
            }
        }
    }
}

fn forget_drawings_in(bucket: &Path, asset: AssetId) {
    let Ok(entries) = fs::read_dir(bucket) else {
        return;
    };
    for entry in entries.flatten() {
        let is_drawn = entry
            .file_name()
            .to_str()
            .is_some_and(|name| layout::is_annotated_render_of(asset, name));
        if is_drawn {
            cache_guard::remove_plain_file(&entry.path());
        }
    }
}

pub(super) fn forget_annotated_renders(root: &Path, asset: AssetId) {
    let annotated = layout::annotated_dir(root);
    if cache_guard::check_folder(root, &annotated).is_err() {
        return;
    }
    let Ok(entries) = fs::read_dir(annotated) else {
        return;
    };
    for entry in entries.flatten() {
        let named = entry
            .file_name()
            .to_str()
            .is_some_and(|name| layout::is_annotated_render_of(asset, name));
        if named && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::TRASH_RETENTION;

    #[test]
    fn the_retention_matches_the_thirty_days_the_interface_announces() {
        assert_eq!(
            TRASH_RETENTION,
            Duration::from_hours(30 * 24),
            "update \"After 30 days\" in preferences-dialog.blp and the trash text in window.rs"
        );
    }
}
