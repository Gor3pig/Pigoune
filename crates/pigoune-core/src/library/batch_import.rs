use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::import::{self, ImportOutcome, PreparedFile};
use super::import_batch::ImportBatch;
use super::import_plan::{ImportPlan, PlannedFile, comes_from_a_library};
use super::{AssetId, CollectionId, ImportError, Library, LibraryError, collection};

pub const LARGE_FILE_BYTES: u64 = 50_000_000;
pub const MOST_CHECKED_AT_ONCE: usize = 4;
const MOST_UNSUPPORTED_NAMED: usize = 100;
const MOST_PIXELS_AT_ONCE: u64 = 100_000_000;
const MOST_BYTES_AT_ONCE: u64 = 200_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportControl {
    Continue,
    Cancel,
}

#[derive(Debug, Default)]
pub enum ImportEnding {
    #[default]
    Completed,
    Cancelled,
    Interrupted(ImportError),
}

#[derive(Debug, Default)]
pub struct ImportSummary {
    pub imported: Vec<AssetId>,
    pub already_known: Vec<AssetId>,
    pub large_imported: usize,
    pub already_present: usize,
    pub added_to_collection: usize,
    pub restored_from_trash: usize,
    pub known_without_file: usize,
    pub unsupported: usize,
    pub unsupported_named: Vec<PathBuf>,
    pub unreadable: Vec<PathBuf>,
    pub unreadable_folders: usize,
    pub ignored_links: usize,
    pub ignored_libraries: usize,
    pub ignored_eagle_libraries: usize,
    pub from_other_libraries: usize,
    pub ending: ImportEnding,
}

#[derive(Clone, Copy)]
struct SavedSummary {
    imported: usize,
    already_known: usize,
    large_imported: usize,
    already_present: usize,
    added_to_collection: usize,
    restored_from_trash: usize,
    from_other_libraries: usize,
}

impl ImportSummary {
    fn saved(&self) -> SavedSummary {
        SavedSummary {
            imported: self.imported.len(),
            already_known: self.already_known.len(),
            large_imported: self.large_imported,
            already_present: self.already_present,
            added_to_collection: self.added_to_collection,
            restored_from_trash: self.restored_from_trash,
            from_other_libraries: self.from_other_libraries,
        }
    }

    fn return_to(&mut self, saved: SavedSummary) {
        self.imported.truncate(saved.imported);
        self.already_known.truncate(saved.already_known);
        self.large_imported = saved.large_imported;
        self.already_present = saved.already_present;
        self.added_to_collection = saved.added_to_collection;
        self.restored_from_trash = saved.restored_from_trash;
        self.from_other_libraries = saved.from_other_libraries;
    }

    fn record(&mut self, result: Result<(ImportOutcome, u64), ImportError>) -> Option<ImportError> {
        match result {
            Ok((ImportOutcome::Imported(id), byte_size)) => {
                self.imported.push(id);
                if byte_size > LARGE_FILE_BYTES {
                    self.large_imported += 1;
                }
            }
            Ok((ImportOutcome::AlreadyPresent(id), _)) => {
                self.already_present += 1;
                self.already_known.push(id);
            }
            Ok((ImportOutcome::AddedToCollection(id), _)) => {
                self.added_to_collection += 1;
                self.already_known.push(id);
            }
            Ok((ImportOutcome::RestoredFromTrash(id), _)) => {
                self.restored_from_trash += 1;
                self.already_known.push(id);
            }
            Err(ImportError::UnsupportedFormat(path)) => {
                self.unsupported += 1;
                if self.unsupported_named.len() < MOST_UNSUPPORTED_NAMED {
                    self.unsupported_named.push(path);
                }
            }
            Err(ImportError::Unreadable(path)) => self.unreadable.push(path),
            Err(serious) => return Some(serious),
        }
        None
    }
}

impl ImportSummary {
    fn leaves_cached_assets_complete(&self) -> bool {
        matches!(self.ending, ImportEnding::Completed) && self.restored_from_trash == 0
    }
}

impl Library {
    pub fn import_paths(
        &mut self,
        paths: &[PathBuf],
        target: Option<CollectionId>,
        mut is_intact: impl FnMut(&Path) -> bool,
        on_progress: impl FnMut(ImportProgress) -> ImportControl,
    ) -> Result<ImportSummary, ImportError> {
        self.import_paths_checking(
            paths,
            target,
            |files| files.iter().map(|file| is_intact(file)).collect(),
            on_progress,
        )
    }

    pub fn import_paths_checking(
        &mut self,
        paths: &[PathBuf],
        target: Option<CollectionId>,
        are_intact: impl FnMut(&[&Path]) -> Vec<bool>,
        on_progress: impl FnMut(ImportProgress) -> ImportControl,
    ) -> Result<ImportSummary, ImportError> {
        let outside_transaction = self.connection.is_autocommit();
        let before = self.connection.total_changes();
        let mut result = self.import_in_batches(paths, target, are_intact, on_progress);
        if let Ok(summary) = &mut result {
            summary.known_without_file = self.count_without_file(&summary.already_known);
        }
        if outside_transaction
            && let Ok(summary) = &result
            && summary.leaves_cached_assets_complete()
        {
            self.keep_queries_cached_after_import(before, &summary.imported);
        }
        result
    }

    fn count_without_file(&self, known: &[AssetId]) -> usize {
        if known.is_empty() {
            return 0;
        }
        self.assets_among(known).map_or(0, |found| {
            found
                .values()
                .filter_map(|asset| self.original_of(asset).ok())
                .filter(|original| matches!(original.path().try_exists(), Ok(false)))
                .count()
        })
    }

    fn keep_queries_cached_after_import(&self, before: u64, imported: &[AssetId]) {
        if !self.connection.is_autocommit() {
            return;
        }
        let Ok(mut found) = self.assets_among(imported) else {
            return;
        };
        let Some(created) = imported
            .iter()
            .map(|id| found.remove(id))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let (Ok(rows), Ok(links)) = (self.asset_rows(), self.link_rows()) else {
            return;
        };
        self.query_cache.adopt(
            before,
            self.connection.total_changes(),
            created,
            rows,
            links,
        );
    }

    fn import_in_batches(
        &mut self,
        paths: &[PathBuf],
        target: Option<CollectionId>,
        mut are_intact: impl FnMut(&[&Path]) -> Vec<bool>,
        mut on_progress: impl FnMut(ImportProgress) -> ImportControl,
    ) -> Result<ImportSummary, ImportError> {
        self.ensure_target_is_usable(target)?;
        let plan = ImportPlan::of(paths);
        let total = plan.files.len();
        let mut summary = ImportSummary {
            unreadable: plan.unreadable,
            unreadable_folders: plan.unreadable_folders,
            ignored_links: plan.ignored_links,
            ignored_libraries: plan.ignored_libraries,
            ignored_eagle_libraries: plan.ignored_eagle_libraries,
            ..ImportSummary::default()
        };
        let mut folders = FolderCollections::new(target);
        let mut batch = ImportBatch::begin(&self.connection)?;
        let mut saved = summary.saved();
        let mut upcoming = Upcoming::default();

        for (done, file) in plan.files.iter().enumerate() {
            if on_progress(ImportProgress { done, total }) == ImportControl::Cancel {
                summary.ending = ImportEnding::Cancelled;
                break;
            }
            let checked = upcoming.next(self, &plan.files[done..], &mut are_intact);
            let result = self.import_checked(file, checked, &mut folders, &mut batch);
            if matches!(result, Ok((ImportOutcome::Imported(_), _)))
                && comes_from_a_library(&file.source)
            {
                summary.from_other_libraries += 1;
            }
            if let Some(serious) = summary.record(result) {
                summary.ending = ImportEnding::Interrupted(serious);
                break;
            }
            if batch.is_due() {
                if let Err(failure) = self.commit_batch(batch) {
                    summary.return_to(saved);
                    summary.ending = ImportEnding::Interrupted(failure);
                    return Ok(summary);
                }
                saved = summary.saved();
                batch = ImportBatch::begin(&self.connection)?;
            }
        }
        if let Err(failure) = self.commit_batch(batch) {
            summary.return_to(saved);
            if !matches!(summary.ending, ImportEnding::Interrupted(_)) {
                summary.ending = ImportEnding::Interrupted(failure);
            }
        }
        Ok(summary)
    }

    fn import_checked(
        &mut self,
        file: &PlannedFile,
        checked: Result<Checked, ImportError>,
        folders: &mut FolderCollections,
        batch: &mut ImportBatch,
    ) -> Result<(ImportOutcome, u64), ImportError> {
        let Checked {
            prepared,
            is_intact,
        } = checked?;
        if !is_intact && !self.is_already_stored(&prepared)? {
            return Err(ImportError::Unreadable(file.source.clone()));
        }
        let outcome = self.store_prepared(
            &prepared,
            |connection| folders.resolve(connection, &file.folders),
            batch,
        )?;
        Ok((outcome, prepared.byte_size()))
    }
}

struct Checked {
    prepared: PreparedFile,
    is_intact: bool,
}

#[derive(Default)]
struct Upcoming {
    checked: VecDeque<Result<Checked, ImportError>>,
    waiting: Option<PreparedFile>,
}

impl Upcoming {
    fn next(
        &mut self,
        library: &Library,
        files: &[PlannedFile],
        are_intact: &mut impl FnMut(&[&Path]) -> Vec<bool>,
    ) -> Result<Checked, ImportError> {
        if self.checked.is_empty() {
            self.look_ahead(library, files, are_intact);
        }
        self.checked.pop_front().unwrap_or_else(|| {
            Err(ImportError::Unreadable(
                files
                    .first()
                    .map(|file| file.source.clone())
                    .unwrap_or_default(),
            ))
        })
    }

    fn look_ahead(
        &mut self,
        library: &Library,
        files: &[PlannedFile],
        are_intact: &mut impl FnMut(&[&Path]) -> Vec<bool>,
    ) {
        let mut group = Vec::new();
        let (mut pixels, mut bytes) = (0_u64, 0_u64);
        for file in files.iter().take(MOST_CHECKED_AT_ONCE) {
            let prepared = match self.waiting.take() {
                Some(prepared) => Ok(prepared),
                None => import::prepare(&file.source),
            };
            if let Ok(prepared) = &prepared {
                pixels = pixels.saturating_add(prepared.pixels());
                bytes = bytes.saturating_add(prepared.byte_size());
            }
            let is_too_much = pixels > MOST_PIXELS_AT_ONCE || bytes > MOST_BYTES_AT_ONCE;
            match prepared {
                Ok(prepared) if is_too_much && !group.is_empty() => {
                    self.waiting = Some(prepared);
                    break;
                }
                prepared => group.push(prepared.and_then(|prepared| {
                    let is_known = library.is_already_stored(&prepared)?;
                    Ok((prepared, is_known))
                })),
            }
        }
        let unknown: Vec<&Path> = group
            .iter()
            .zip(files)
            .filter(|(found, _)| matches!(found, Ok((_, false))))
            .map(|(_, file)| file.source.as_path())
            .collect();
        let mut verdicts = if unknown.is_empty() {
            Vec::new()
        } else {
            are_intact(&unknown)
        }
        .into_iter();
        self.checked.extend(group.into_iter().map(|found| {
            found.map(|(prepared, is_known)| Checked {
                prepared,
                is_intact: is_known || verdicts.next().unwrap_or(false),
            })
        }));
    }
}

struct FolderCollections {
    target: Option<CollectionId>,
    known: HashMap<Vec<String>, CollectionId>,
}

impl FolderCollections {
    fn new(target: Option<CollectionId>) -> Self {
        Self {
            target,
            known: HashMap::new(),
        }
    }

    fn resolve(
        &mut self,
        connection: &Connection,
        folders: &[String],
    ) -> Result<Option<CollectionId>, LibraryError> {
        let mut parent = self.target;
        let mut key = Vec::with_capacity(folders.len());
        for name in folders {
            key.push(collection::comparable_name(name));
            let id = if let Some(&known) = self.known.get(&key) {
                known
            } else {
                let found = find_or_create(connection, parent, name)?;
                self.known.insert(key.clone(), found);
                found
            };
            parent = Some(id);
        }
        Ok(parent)
    }
}

fn find_or_create(
    connection: &Connection,
    parent: Option<CollectionId>,
    name: &str,
) -> Result<CollectionId, LibraryError> {
    let name = name.trim();
    match collection::find_child_named(connection, parent, name)? {
        Some(existing) => Ok(existing),
        None => collection::insert_collection(connection, name, parent),
    }
}

#[cfg(test)]
mod cache_tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use super::{ImportControl, ImportEnding, ImportSummary};
    use crate::library::query_cache::AssetRows;
    use crate::library::{AssetCommand, AssetView, ImportOutcome, Library};

    struct Fixture {
        workspace: tempfile::TempDir,
        library: Library,
        made: usize,
    }

    fn fixture() -> Fixture {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library is created");
        for name in ["red-dot.png", "blue-photo.jpg"] {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name);
            library.import_file(&source, None).expect("import succeeds");
        }
        Fixture {
            workspace,
            library,
            made: 0,
        }
    }

    impl Fixture {
        fn variant(&mut self) -> PathBuf {
            self.made += 1;
            let mut bytes =
                fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png"))
                    .expect("sample is read");
            bytes.extend_from_slice(format!("#{}", self.made).as_bytes());
            let path = self
                .workspace
                .path()
                .join(format!("variant-{}.png", self.made));
            fs::write(&path, bytes).expect("variant is written");
            path
        }

        fn import(&mut self, paths: &[PathBuf]) -> ImportSummary {
            self.library
                .import_paths(paths, None, |_| true, |_| ImportControl::Continue)
                .expect("the import runs")
        }

        fn warm(
            &self,
        ) -> (
            Arc<Vec<crate::library::Asset>>,
            Arc<Vec<crate::library::Asset>>,
        ) {
            let all = self.library.shared_assets(AssetView::All).expect("listing");
            let trash = self.library.shared_assets(AssetView::Trash).expect("trash");
            self.library.tag_names_by_asset().expect("tag names");
            (all, trash)
        }

        fn cached(&self) -> (bool, bool, bool) {
            let cache = self
                .library
                .query_cache
                .lock(self.library.connection.total_changes());
            (
                cache.all.is_some(),
                cache.trash.is_some(),
                cache.tags.is_some(),
            )
        }
    }

    #[test]
    fn a_completed_import_keeps_the_warm_caches_and_completes_the_listing() {
        let mut fixture = fixture();
        let (_, trash) = fixture.warm();
        let tags = fixture.library.tag_names_by_asset().expect("tag names");
        let paths = [fixture.variant(), fixture.variant()];

        let summary = fixture.import(&paths);

        assert_eq!(summary.imported.len(), 2);
        let kept = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(kept.len(), 4);
        assert_eq!(
            *kept,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
        assert!(Arc::ptr_eq(
            &fixture
                .library
                .shared_assets(AssetView::Trash)
                .expect("trash"),
            &trash
        ));
        assert!(Arc::ptr_eq(
            &fixture.library.tag_names_by_asset().expect("tag names"),
            &tags
        ));
    }

    #[test]
    fn a_cache_that_was_never_filled_is_not_filled_by_an_import() {
        let mut fixture = fixture();
        let paths = [fixture.variant()];

        fixture.import(&paths);

        assert_eq!(fixture.cached(), (false, false, false));
    }

    #[test]
    fn only_the_caches_that_were_warm_survive_and_the_listing_is_not_invented() {
        let mut fixture = fixture();
        fixture.library.tag_names_by_asset().expect("tag names");
        let paths = [fixture.variant()];

        fixture.import(&paths);

        assert_eq!(fixture.cached(), (false, false, true));
    }

    #[test]
    fn a_cancelled_import_drops_every_cache() {
        let mut fixture = fixture();
        fixture.warm();
        let paths = [fixture.variant(), fixture.variant(), fixture.variant()];

        let summary = fixture
            .library
            .import_paths(
                &paths,
                None,
                |_| true,
                |progress| {
                    if progress.done == 1 {
                        ImportControl::Cancel
                    } else {
                        ImportControl::Continue
                    }
                },
            )
            .expect("the import runs");

        assert!(matches!(summary.ending, ImportEnding::Cancelled));
        assert_eq!(fixture.cached(), (false, false, false));
    }

    #[test]
    fn an_import_interrupted_before_any_write_leaves_the_caches_exact() {
        let mut fixture = fixture();
        let (all, _) = fixture.warm();
        let paths = [fixture.variant()];
        let files = fixture.library.root.join("files");
        let moved = fixture.workspace.path().join("files-away");
        fs::rename(&files, &moved).expect("the folder moves");
        symlink(&moved, &files).expect("a link takes its place");

        let summary = fixture.import(&paths);

        assert!(matches!(summary.ending, ImportEnding::Interrupted(_)));
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(*shown, *all);
        assert_eq!(
            *shown,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
    }

    #[test]
    fn an_import_interrupted_after_some_work_drops_every_cache() {
        let mut fixture = fixture();
        fixture.warm();
        let paths = [fixture.variant(), fixture.variant()];
        let files = fixture.library.root.join("files");
        let moved = fixture.workspace.path().join("files-away");

        let summary = fixture
            .library
            .import_paths(
                &paths,
                None,
                |_| true,
                |progress| {
                    if progress.done == 1 {
                        fs::rename(&files, &moved).expect("the folder moves");
                        symlink(&moved, &files).expect("a link takes its place");
                    }
                    ImportControl::Continue
                },
            )
            .expect("the import runs");

        assert!(matches!(summary.ending, ImportEnding::Interrupted(_)));
        assert_eq!(fixture.cached(), (false, false, false));
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(
            *shown,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
    }

    #[test]
    fn a_restoration_from_the_trash_drops_every_cache() {
        let mut fixture = fixture();
        let paths = [fixture.variant()];
        let id = fixture.import(&paths).imported[0];
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed: true,
            })
            .expect("trashed");
        fixture.warm();

        let summary = fixture.import(&paths);

        assert_eq!(summary.restored_from_trash, 1);
        assert_eq!(fixture.cached(), (false, false, false));
    }

    #[test]
    fn a_restoration_the_import_could_not_keep_leaves_the_history_alone() {
        let mut fixture = fixture();
        let trashed = fixture.variant();
        let id = fixture.import(std::slice::from_ref(&trashed)).imported[0];
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed: true,
            })
            .expect("trashed");
        let paths = [fixture.variant(), trashed, fixture.variant()];
        let files = fixture.library.root.join("files");
        let moved = fixture.workspace.path().join("files-away");

        let summary = fixture
            .library
            .import_paths(
                &paths,
                None,
                |_| true,
                |progress| {
                    if progress.done == 2 {
                        fs::rename(&files, &moved).expect("the folder moves");
                        symlink(&moved, &files).expect("a link takes its place");
                    }
                    ImportControl::Continue
                },
            )
            .expect("the import runs");

        assert!(matches!(summary.ending, ImportEnding::Interrupted(_)));
        let asset = fixture.library.asset(id).expect("read").expect("asset");
        assert!(asset.trashed_at_unix_ms.is_some());
        assert!(fixture.library.can_undo());
    }

    #[test]
    fn a_cache_already_stale_before_the_import_is_not_revived() {
        let mut fixture = fixture();
        fixture.warm();
        let first = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing")[0]
            .id;
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetFavorite {
                assets: vec![first],
                favorite: true,
            })
            .expect("favorite");
        let paths = [fixture.variant()];

        fixture.import(&paths);

        assert_eq!(fixture.cached(), (false, false, false));
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert!(
            shown
                .iter()
                .any(|asset| asset.id == first && asset.is_favorite)
        );
        assert_eq!(
            *shown,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
    }

    #[test]
    fn an_image_already_there_whose_file_is_lost_is_counted() {
        let mut fixture = fixture();
        let sources = [fixture.variant(), fixture.variant()];
        let imported = fixture.import(&sources).imported;
        assert_eq!(fixture.import(&sources).known_without_file, 0);
        let lost = fixture
            .library
            .asset(imported[1])
            .expect("read")
            .expect("present");
        let file = fixture.library.original_of(&lost).expect("its place");
        fs::remove_file(file.path()).expect("lost");

        let summary = fixture.import(&sources);

        assert_eq!(summary.already_present, 2);
        assert_eq!(summary.known_without_file, 1);
    }

    #[test]
    fn duplicates_and_unreadable_files_keep_the_caches_and_change_nothing_visible() {
        let mut fixture = fixture();
        let (all, trash) = fixture.warm();
        let duplicate = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/red-dot.png");
        let missing = fixture.workspace.path().join("missing.png");

        let summary = fixture.import(&[duplicate, missing]);

        assert_eq!(summary.already_present, 1);
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(*shown, *all);
        assert!(Arc::ptr_eq(
            &fixture
                .library
                .shared_assets(AssetView::Trash)
                .expect("trash"),
            &trash
        ));
    }

    #[test]
    fn an_adoption_whose_row_counts_do_not_add_up_is_refused_and_a_true_one_is_accepted() {
        let fixture = fixture();
        let (all, _) = fixture.warm();
        let stamp = fixture.library.connection.total_changes();
        let rows = fixture.library.asset_rows().expect("rows");
        let links = fixture.library.link_rows().expect("links");

        let refused = fixture.library.query_cache.adopt(
            stamp,
            stamp + 1,
            Vec::new(),
            AssetRows {
                visible: rows.visible + 1,
                trashed: rows.trashed,
            },
            links,
        );
        let refused_trash = fixture.library.query_cache.adopt(
            stamp,
            stamp + 1,
            Vec::new(),
            AssetRows {
                visible: rows.visible,
                trashed: rows.trashed + 1,
            },
            links,
        );
        let accepted = fixture
            .library
            .query_cache
            .adopt(stamp, stamp + 1, Vec::new(), rows, links);

        assert!(!refused && !refused_trash && accepted);
        let cache = fixture.library.query_cache.lock(stamp + 1);
        assert!(cache.all.as_ref().is_some_and(|kept| **kept == *all));
    }

    #[test]
    fn a_full_disk_is_named_as_the_reason_of_the_interruption() {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Full").expect("library");
        let sources = workspace.path().join("sources");
        fs::create_dir(&sources).expect("folder");
        for number in 0..400 {
            let drawing =
                format!("<svg xmlns='http://www.w3.org/2000/svg' width='{number}1' height='9'/>");
            fs::write(sources.join(format!("drawing-{number}.svg")), drawing).expect("file");
        }
        let pages: i64 = library
            .connection
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .expect("pages");
        library
            .connection
            .query_row(
                &format!("PRAGMA max_page_count = {}", pages + 2),
                [],
                |_| Ok(()),
            )
            .expect("the room is limited");

        let summary = library
            .import_paths(&[sources], None, |_| true, |_| ImportControl::Continue)
            .expect("a summary");

        assert!(
            matches!(
                summary.ending,
                ImportEnding::Interrupted(crate::library::ImportError::Library(
                    crate::library::LibraryError::StorageFull
                ))
            ),
            "{:?}",
            summary.ending
        );
    }

    #[test]
    fn imports_placed_among_newer_and_older_items_follow_the_listing_order() {
        let mut fixture = fixture();
        let ids: Vec<_> = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing")
            .iter()
            .map(|asset| asset.id)
            .collect();
        fixture
            .library
            .connection
            .execute(
                "UPDATE assets SET added_at_unix_ms = 99999999999990 WHERE id = ?1",
                [ids[0]],
            )
            .expect("one item is in the future");
        fixture
            .library
            .connection
            .execute(
                "UPDATE assets SET added_at_unix_ms = 1 WHERE id = ?1",
                [ids[1]],
            )
            .expect("one item is in the past");
        fixture.warm();
        let paths = [fixture.variant(), fixture.variant()];

        fixture.import(&paths);

        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(
            *shown,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
        assert_eq!(shown.len(), 4);
        assert_eq!(shown[0].id, ids[0]);
        assert_eq!(shown[3].id, ids[1]);
    }

    #[test]
    fn an_import_variant_never_used_as_cached_state_is_only_what_the_database_holds() {
        let mut fixture = fixture();
        fixture.warm();
        let paths = [fixture.variant()];
        fixture.import(&paths);

        let outcome = fixture
            .library
            .import_file(&paths[0], None)
            .expect("the same file again");

        assert!(matches!(outcome, ImportOutcome::AlreadyPresent(_)));
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(
            *shown,
            fixture.library.load_assets(AssetView::All).expect("fresh")
        );
    }
}
