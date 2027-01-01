mod adopt;
mod animation_recheck;
mod annotated;
mod asset;
mod asset_command;
mod asset_order;
mod backup;
mod backup_io;
mod backup_restore;
mod batch_import;
mod buckets;
mod cache_guard;
mod clock;
mod collection;
mod collection_command;
mod companions;
mod content;
mod credits_table;
mod deletion;
mod delivery;
mod details_store;
mod dimension_recheck;
mod drag_out;
mod duplicate_removal;
mod duplicate_skipping;
mod duplicates;
mod error;
mod export;
mod export_lifetime;
mod file_dates;
mod health;
mod history;
mod id;
mod ignored_duplicates;
mod image_text;
mod import;
mod import_batch;
mod import_plan;
mod interrupted_write;
mod known_backlog;
mod layout;
mod library_export;
mod live_transfer;
mod overview;
mod portable_name;
mod query_cache;
mod query_terms;
mod records;
mod relations;
mod remove_record;
mod replace;
mod schema;
mod search;
mod smart_collection;
mod smart_collection_command;
mod smart_criteria;
mod staging;
mod storage;
mod storage_guard;
mod tag;
mod tag_command;
mod thumbnail_cache;
mod trash;
mod typed_text_merging;
mod version;
mod view;

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use uuid::Uuid;

use crate::media::Dimensions;
use history::History;
use staging::StagingDir;

pub use annotated::{AnnotationRender, Annotations, RENDER_VERSION};
pub use asset::Asset;
pub use asset_command::{AssetCommand, AssetError, TextField};
pub use asset_order::{Beside, placed_beside};
pub use backup::{BACKUP_EXTENSION, BackupError, BackupPlan, BackupReport, free_backup_path};
pub use backup_io::{BackupPhase, BackupProgress};
pub use backup_restore::{RestoreReport, restore_backup};
pub use batch_import::{
    ImportControl, ImportEnding, ImportProgress, ImportSummary, LARGE_FILE_BYTES,
};
pub use cache_guard::{
    CacheFile, cache_file, create_cache_folder, open_plain_file, write_render_file,
    write_thumbnail_file,
};
pub use collection::{Collection, CollectionLook, CollectionPath, is_the_same_collection_name};
pub use collection_command::{CollectionCommand, CollectionRemoval};
pub use companions::{CompanionPicture, companion_path};
pub use credits_table::CreditsTable;
pub use deletion::{deletions_are_underway, wait_for_deletions};
pub use delivery::write_new_file;
pub use drag_out::DragOutCheck;
pub use duplicate_removal::{ConfirmedRemoval, MOST_CHOSEN_AT_ONCE, RemovalError};
pub use duplicates::{
    ALMOST_IDENTICAL_DISTANCE, DUPLICATE_DISTANCE, DuplicateGroup, DuplicateKind, DuplicatePlan,
    DuplicateProgress, GroupMember, IDENTICAL_DETAIL_GAP, MOST_IN_A_GROUP, PROBABLE_DETAIL_GAP,
    SIMILAR_DISTANCE, SimilarAsset, SimilarSearch, VERY_CLOSE_DISTANCE,
};
pub use error::{
    AdoptError, AnnotatedError, CollectionError, ImportError, LibraryError, RemoveRecordError,
    ReplaceError, cache_entry_label, storage_entry_label,
};
pub use export::{
    CopyFailure, CopyReport, FlatFiles, SelectionExportPlan, TransferPlan, annotated_file_name,
    discard_exports, forget_exports, private_copies,
};
pub use export_lifetime::{SpaceProbe, VolumeSpace};
pub use health::{HealthIssue, HealthPlan, HealthProgress, HealthReport, HealthTarget};
pub use history::{Change, ChangeStamp, HISTORY_LIMIT, UndoError};
pub use id::{AssetId, CollectionId, IgnoreId, SmartCollectionId, TagId};
pub use ignored_duplicates::{
    DuplicateCommand, DuplicateError, IgnoreAction, IgnoreKind, IgnoreOutcome, IgnoredEntry,
};
pub use image_text::line_with_query;
pub use import::ImportOutcome;
pub use interrupted_write::InterruptedWrite;
use interrupted_write::Repair;
pub use layout::{
    CACHE_DIR_NAME, DATABASE_FILE_NAME, FILES_DIR_NAME, LIBRARY_EXTENSION, library_display_name,
};
pub use library_export::{
    ExportFailure, ExportOutline, ExportProgress, LibraryExportPlan, LibraryExportReport,
    OutlineFolder,
};
pub use live_transfer::ClipboardInstall;
pub use overview::LibraryOverview;
pub use query_terms::QueryWord;
pub use records::LibraryRecords;
pub use relations::AssetRelations;
#[cfg(feature = "migration-stops")]
pub use schema::MigrationStop;
pub use schema::{CURRENT_FORMAT_VERSION, oldest_compatible_version};
pub use search::{
    AddedPeriod, AssetFilter, AssetState, MAX_QUERY_WORDS, comparable, query_groups, query_text,
    query_word_count,
};
pub use smart_collection::{SmartCollection, SmartObstacle};
pub use smart_collection_command::{SmartCollectionCommand, SmartCollectionError};
pub use storage::{ColorShare, FormatShare, StorageUse};
pub use storage_guard::OriginalFile;
pub use tag::{Tag, same_tag_name};
pub use tag_command::{LONGEST_TAG_NAME, TagCommand, TagError};
pub use thumbnail_cache::thumbnail_cache_bytes_in;
pub use trash::{DiscardedFiles, TRASH_RETENTION, TrashEmptied};
pub use typed_text_merging::with_typed_texts;
pub use view::{AssetView, ViewCounts};

const LOCK_RETRIES: u32 = 10;
const BETWEEN_LOCK_RETRIES: Duration = Duration::from_millis(20);

#[derive(Debug)]
pub struct Library {
    root: PathBuf,
    connection: Connection,
    history: History,
    screen: Option<Dimensions>,
    searches_image_text: bool,
    query_cache: query_cache::SharedQueryCache,
    known_backlog: known_backlog::KnownBacklog,
    exclusive_access: Option<Arc<File>>,
}

impl Library {
    pub fn create(parent_dir: &Path, requested_name: &str) -> Result<Self, LibraryError> {
        let folder_name = layout::library_folder_name(requested_name)?;

        if !parent_dir.is_dir() {
            return Err(LibraryError::NotFound(parent_dir.to_path_buf()));
        }

        let root = parent_dir.join(&folder_name);
        if root.symlink_metadata().is_ok() {
            return Err(LibraryError::AlreadyExists(root));
        }

        let staging = StagingDir::create(
            parent_dir.join(format!(".{folder_name}.{}.partial", Uuid::now_v7())),
        )?;
        build_new_library(staging.path())?;
        staging.promote_to(&root)?;

        Self::open(&root)
    }

    pub fn open(root: &Path) -> Result<Self, LibraryError> {
        Self::open_with(
            root,
            Repair::NotAskedYet,
            schema::migrate_to_current_version,
        )
    }

    pub fn open_after_repair(interrupted: &InterruptedWrite) -> Result<Self, LibraryError> {
        Self::open_with(
            interrupted.root(),
            Repair::Accepted(interrupted),
            schema::migrate_to_current_version,
        )
    }

    pub fn open_without_repair(root: &Path) -> Result<Self, LibraryError> {
        Self::open_with(
            root,
            Repair::LeftForLater,
            schema::migrate_to_current_version,
        )
    }

    #[cfg(feature = "migration-stops")]
    pub fn open_halting_during_migration(
        root: &Path,
        stop: schema::MigrationStop,
    ) -> Result<Self, LibraryError> {
        Self::open_with(root, Repair::NotAskedYet, |connection, root| {
            schema::migrate_halting_at(connection, root, stop)
        })
    }

    fn open_with(
        root: &Path,
        repair: Repair<'_>,
        migrate: impl FnOnce(&mut Connection, &Path) -> Result<(), LibraryError>,
    ) -> Result<Self, LibraryError> {
        if !root.is_dir() {
            return Err(LibraryError::NotFound(root.to_path_buf()));
        }

        storage_guard::verify_storage(root)?;
        let database_path = layout::database_path(root);

        let exclusive_access = acquire_exclusive_access(root)?;

        if let Repair::Accepted(interrupted) = repair {
            interrupted.undo_in_library()?;
        }
        let mut connection =
            Connection::open_with_flags(&database_path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        if !schema::ensure_is_pigoune_database(&connection)
            .map_err(|error| interrupted_write::reported(error, root))?
        {
            return Err(LibraryError::NotALibrary(root.to_path_buf()));
        }
        schema::ensure_is_writable(&connection)?;
        schema::configure_connection(&connection)?;
        schema::ensure_is_intact(&connection)?;
        let found_version = schema::read_format_version(&connection)?;
        cache_guard::verify_cache(root)?;
        backup::remove_interrupted_snapshots(root);
        migrate(&mut connection, root)?;

        fs::create_dir_all(root.join(FILES_DIR_NAME))?;
        cache_guard::ensure_cache_folder(root)?;
        details_store::attach(&connection, root, repair)?;
        if found_version < schema::FORMAT_MOVING_VISUAL_DETAILS {
            let _ = connection.execute_batch("VACUUM");
        }
        buckets::move_into_buckets(root);
        settle_unfinished_imports(&connection, root);
        export::forget_exports(root);

        let library = Self {
            root: root.to_path_buf(),
            connection,
            history: History::default(),
            screen: None,
            searches_image_text: false,
            query_cache: query_cache::SharedQueryCache::default(),
            known_backlog: known_backlog::KnownBacklog::default(),
            exclusive_access,
        };
        library.forget_stale_annotated_renders();
        Ok(library)
    }

    pub fn set_screen(&mut self, screen: Option<Dimensions>) {
        self.screen = screen;
    }

    pub fn set_image_text_search(&mut self, enabled: bool) {
        self.searches_image_text = enabled;
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn name(&self) -> String {
        layout::library_display_name(&self.root)
    }

    pub fn format_version(&self) -> Result<u32, LibraryError> {
        schema::read_format_version(&self.connection)
    }
}

fn build_new_library(staging_dir: &Path) -> Result<(), LibraryError> {
    fs::create_dir(staging_dir.join(FILES_DIR_NAME))?;
    fs::create_dir(staging_dir.join(CACHE_DIR_NAME))?;

    let mut connection = Connection::open(layout::database_path(staging_dir))?;
    schema::configure_connection(&connection)?;
    schema::initialize_new_database(&mut connection, staging_dir)?;
    connection.close().map_err(|(_, error)| error)?;
    Ok(())
}

fn settle_unfinished_imports(connection: &Connection, root: &Path) {
    let Ok(entries) = fs::read_dir(root.join(FILES_DIR_NAME)) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(id) = layout::unfinished_import_id(&entry.file_name().to_string_lossy()) else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        if is_recorded_without_its_folder(connection, root, id) {
            put_back_unfinished_import(root, id, &entry.path());
        } else {
            let _ = cache_guard::remove_tree_keeping_links(&entry.path());
        }
    }
}

fn is_recorded_without_its_folder(connection: &Connection, root: &Path, id: AssetId) -> bool {
    let missing = !layout::asset_dir(root, id).exists();
    missing
        && connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM assets WHERE id = ?1)",
                [id],
                |row| row.get(0),
            )
            .unwrap_or(true)
}

fn put_back_unfinished_import(root: &Path, id: AssetId, aside: &Path) {
    if storage_guard::prepare_bucket(&layout::bucket_dir(root, id)).is_ok() {
        let _ = fs::rename(aside, layout::asset_dir(root, id));
    }
}

fn acquire_exclusive_access(root: &Path) -> Result<Option<Arc<File>>, LibraryError> {
    let root_handle = File::open(root)?;
    for _ in 0..LOCK_RETRIES {
        match root_handle.try_lock() {
            Ok(()) => return Ok(Some(Arc::new(root_handle))),
            Err(TryLockError::WouldBlock) => {
                if let Some(access) = deletion::access_kept_by_a_deletion(&root_handle) {
                    return Ok(Some(access));
                }
                thread::sleep(BETWEEN_LOCK_RETRIES);
            }
            Err(TryLockError::Error(_)) => return Ok(None),
        }
    }
    Err(LibraryError::InUse)
}
