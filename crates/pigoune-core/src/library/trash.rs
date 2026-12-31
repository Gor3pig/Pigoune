use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::params;

use super::deletion::Deletion;
use super::{
    AssetId, Library, LibraryError, cache_guard, clock, details_store, ignored_duplicates, layout,
};

pub const TRASH_RETENTION: Duration = Duration::from_hours(30 * 24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrashEmptied {
    pub removed: usize,
    pub left_behind: usize,
}

#[must_use]
pub struct DiscardedFiles {
    root: PathBuf,
    assets: Vec<AssetId>,
    deletion: Deletion,
}

impl DiscardedFiles {
    #[must_use]
    pub fn assets(&self) -> usize {
        self.assets.len()
    }

    #[must_use]
    pub fn library_name(&self) -> String {
        layout::library_display_name(&self.root)
    }

    #[must_use]
    pub fn delete(self) -> TrashEmptied {
        let renders = AnnotatedRenders::listed_in(&self.root);
        let left_behind = self
            .assets
            .iter()
            .filter(|asset| {
                let is_gone = self.deletion.still_concerns(&self.root)
                    && forget_files(&self.root, **asset, &renders);
                Deletion::advance();
                !is_gone
            })
            .count();
        TrashEmptied {
            removed: self.assets.len(),
            left_behind,
        }
    }
}

impl Library {
    pub fn empty_trash(&mut self) -> Result<TrashEmptied, LibraryError> {
        Ok(self.take_trash_out()?.delete())
    }

    pub fn empty_expired_trash(&mut self) -> Result<TrashEmptied, LibraryError> {
        Ok(self.take_expired_trash_out()?.delete())
    }

    pub fn take_trash_out(&mut self) -> Result<DiscardedFiles, LibraryError> {
        self.take_out_trash_before(i64::MAX)
    }

    pub fn take_expired_trash_out(&mut self) -> Result<DiscardedFiles, LibraryError> {
        let retention = i64::try_from(TRASH_RETENTION.as_millis()).unwrap_or(i64::MAX);
        let now = clock::now_unix_ms();
        self.restart_impossible_trash_dates(now)?;
        self.take_out_trash_before(now.saturating_sub(retention))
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

    fn take_out_trash_before(
        &mut self,
        limit_unix_ms: i64,
    ) -> Result<DiscardedFiles, LibraryError> {
        let deletion = Deletion::begin(&self.root, self.exclusive_access.as_ref())?;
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
            let _ = self.connection.execute_batch("VACUUM main");
        }
        Ok(DiscardedFiles {
            root: self.root.clone(),
            assets: removed,
            deletion,
        })
    }
}

fn forget_files(root: &Path, asset: AssetId, renders: &AnnotatedRenders) -> bool {
    let removed = super::storage_guard::remove_asset_folder(root, asset).is_ok();
    renders.forget(asset);
    forget_plain_thumbnails(root, asset);
    removed
}

pub(super) fn forget_thumbnails(root: &Path, asset: AssetId) {
    forget_annotated_renders(root, asset);
    forget_plain_thumbnails(root, asset);
}

fn forget_plain_thumbnails(root: &Path, asset: AssetId) {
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
    AnnotatedRenders::listed_in(root).forget(asset);
}

#[derive(Default)]
struct AnnotatedRenders(HashMap<AssetId, Vec<PathBuf>>);

impl AnnotatedRenders {
    fn listed_in(root: &Path) -> Self {
        let annotated = layout::annotated_dir(root);
        if cache_guard::check_folder(root, &annotated).is_err() {
            return Self::default();
        }
        let Ok(entries) = fs::read_dir(annotated) else {
            return Self::default();
        };
        let mut renders: HashMap<AssetId, Vec<PathBuf>> = HashMap::new();
        for entry in entries.flatten() {
            let asset = entry
                .file_name()
                .to_str()
                .and_then(layout::asset_of_annotated_render);
            if let Some(asset) = asset
                && entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                renders.entry(asset).or_default().push(entry.path());
            }
        }
        Self(renders)
    }

    fn forget(&self, asset: AssetId) {
        for render in self.0.get(&asset).into_iter().flatten() {
            let _ = fs::remove_file(render);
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
