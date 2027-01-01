use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use super::AssetId;
use super::credits_table::{self, Credits, CreditsTable};
use super::delivery::{Delivery, at_destination, deliver, delivering};
use super::export::{
    FLAT_EXTENSION, FlatFiles, Source, base_name_of, create_free_file, export_base_name,
    flat_unavailable, free_name, original_extension,
};
use super::layout::library_display_name;
use super::portable_name::with_accepted_name;
use super::{Asset, AssetView, Collection, CollectionId, Library, LibraryError, OriginalFile};

const OUTLINE_DEPTH: usize = 2;
const OUTLINE_LINES: usize = 5;
const CREDITS_EXTENSION: &str = "csv";
const LIBRARY_FALLBACK: &str = "Library";
const UNCLASSIFIED_FALLBACK: &str = "Unclassified";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryExportPlan {
    root_folder: FolderPlan,
    total: usize,
    credits: Option<CreditsTable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FolderPlan {
    name: String,
    files: Vec<FilePlan>,
    folders: Vec<FolderPlan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FilePlan {
    display_name: String,
    base_name: String,
    extension: Option<String>,
    source: Result<OriginalFile, PathBuf>,
    flat_of: Option<AssetId>,
    asset: AssetId,
    credits: Credits,
}

struct PlanContext {
    annotated: HashSet<AssetId>,
    suffix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineFolder {
    pub depth: usize,
    pub name: String,
    pub files: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOutline {
    pub root: String,
    pub folders: Vec<OutlineFolder>,
    pub more: usize,
}

#[derive(Debug)]
pub struct ExportFailure {
    pub name: String,
    pub annotated_copy: bool,
    pub error: LibraryError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Default)]
pub struct LibraryExportReport {
    pub folder: PathBuf,
    pub exported: usize,
    pub failures: Vec<ExportFailure>,
    pub canceled: bool,
}

impl Library {
    pub fn library_export_plan(
        &self,
        unclassified_name: &str,
        annotated_suffix: &str,
    ) -> Result<LibraryExportPlan, LibraryError> {
        let context = PlanContext {
            annotated: self.annotated_ids()?,
            suffix: annotated_suffix.to_owned(),
        };
        let collections = self.visible_collections()?;
        let mut folders = collections
            .iter()
            .filter(|collection| collection.parent.is_none())
            .map(|collection| self.folder_plan(collection, &collections, &context))
            .collect::<Result<Vec<_>, _>>()?;
        let unclassified = self.visible_assets_in(AssetView::Unclassified)?;
        if !unclassified.is_empty() {
            folders.push(FolderPlan {
                name: export_base_name(unclassified_name, None)
                    .unwrap_or_else(|| UNCLASSIFIED_FALLBACK.to_owned()),
                files: unclassified
                    .iter()
                    .flat_map(|asset| self.file_plans(asset, &context))
                    .collect(),
                folders: Vec::new(),
            });
        }
        let root_folder = FolderPlan {
            name: export_base_name(&library_display_name(&self.root), None)
                .unwrap_or_else(|| LIBRARY_FALLBACK.to_owned()),
            files: Vec::new(),
            folders,
        };
        Ok(LibraryExportPlan::of(root_folder))
    }

    pub fn collection_export_plan(
        &self,
        collection: CollectionId,
        annotated_suffix: &str,
    ) -> Result<Option<LibraryExportPlan>, LibraryError> {
        let context = PlanContext {
            annotated: self.annotated_ids()?,
            suffix: annotated_suffix.to_owned(),
        };
        let collections = self.visible_collections()?;
        collections
            .iter()
            .find(|known| known.id == collection)
            .map(|chosen| self.folder_plan(chosen, &collections, &context))
            .transpose()
            .map(|folder| folder.map(LibraryExportPlan::of))
    }

    pub fn export_outline(&self, unclassified_name: &str) -> Result<ExportOutline, LibraryError> {
        let collections = self.visible_collections()?;
        let own_files = self.files_per_collection()?;
        let mut folders = Vec::new();
        for top in collections.iter().filter(|c| c.parent.is_none()) {
            outline_of(top, 1, &collections, &own_files, &mut folders);
        }
        let unclassified = self.view_count(AssetView::Unclassified)?;
        let reserved = usize::from(unclassified > 0);
        let kept_lines = OUTLINE_LINES - reserved;
        let more = folders.len().saturating_sub(kept_lines);
        folders.truncate(kept_lines);
        if unclassified > 0 {
            folders.push(OutlineFolder {
                depth: 1,
                name: export_base_name(unclassified_name, None)
                    .unwrap_or_else(|| UNCLASSIFIED_FALLBACK.to_owned()),
                files: unclassified,
            });
        }
        Ok(ExportOutline {
            root: export_base_name(&library_display_name(&self.root), None)
                .unwrap_or_else(|| LIBRARY_FALLBACK.to_owned()),
            folders,
            more,
        })
    }

    fn files_per_collection(&self) -> Result<HashMap<CollectionId, usize>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT asset_collections.collection_id, count(*) FROM asset_collections
             JOIN assets ON assets.id = asset_collections.asset_id
             WHERE assets.trashed_at_unix_ms IS NULL
             GROUP BY asset_collections.collection_id",
        )?;
        let counts = statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    usize::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(counts)
    }

    fn folder_plan(
        &self,
        collection: &Collection,
        all: &[Collection],
        context: &PlanContext,
    ) -> Result<FolderPlan, LibraryError> {
        let folders = all
            .iter()
            .filter(|child| child.parent == Some(collection.id))
            .map(|child| self.folder_plan(child, all, context))
            .collect::<Result<_, _>>()?;
        Ok(FolderPlan {
            name: export_base_name(&collection.name, None)
                .unwrap_or_else(|| collection.id.to_string()),
            files: self.files_directly_in(collection.id, context)?,
            folders,
        })
    }

    fn files_directly_in(
        &self,
        collection: CollectionId,
        context: &PlanContext,
    ) -> Result<Vec<FilePlan>, LibraryError> {
        let assets = self.assets_directly_in(collection)?;
        Ok(assets
            .iter()
            .flat_map(|asset| self.file_plans(asset, context))
            .collect())
    }

    fn file_plans(&self, asset: &Asset, context: &PlanContext) -> Vec<FilePlan> {
        let original = FilePlan {
            display_name: asset.display_name.clone(),
            base_name: base_name_of(asset),
            extension: original_extension(asset),
            source: self
                .original_of(asset)
                .map_err(|_| asset.stored_path.clone()),
            flat_of: None,
            asset: asset.id,
            credits: Credits::of(asset),
        };
        if !context.annotated.contains(&asset.id) {
            return vec![original];
        }
        let flat = FilePlan {
            display_name: asset.display_name.clone(),
            base_name: format!("{} {}", base_name_of(asset), context.suffix),
            extension: Some(FLAT_EXTENSION.to_owned()),
            source: Err(PathBuf::new()),
            flat_of: Some(asset.id),
            asset: asset.id,
            credits: Credits::of(asset),
        };
        vec![original, flat]
    }
}

impl LibraryExportPlan {
    fn of(root_folder: FolderPlan) -> Self {
        Self {
            total: root_folder.file_count(),
            root_folder,
            credits: None,
        }
    }

    #[must_use]
    pub fn total(&self) -> usize {
        self.total
    }

    #[must_use]
    pub fn holds_any_of(&self, assets: &HashSet<AssetId>) -> bool {
        self.root_folder
            .any_file(&|file| assets.contains(&file.asset))
    }

    #[must_use]
    pub fn has_credits(&self) -> bool {
        self.root_folder.any_file(&|file| file.credits.are_known())
    }

    #[must_use]
    pub fn annotated(&self) -> Vec<AssetId> {
        let mut found = HashSet::new();
        self.root_folder.collect_annotated(&mut found);
        found.into_iter().collect()
    }

    #[must_use]
    pub fn with_credits(self, table: CreditsTable) -> Self {
        Self {
            credits: Some(table),
            ..self
        }
    }

    pub fn run(
        &self,
        destination: &Path,
        flats: &FlatFiles,
    ) -> Result<LibraryExportReport, LibraryError> {
        self.run_with_progress(destination, flats, |_| ControlFlow::Continue(()))
    }

    pub fn run_with_progress(
        &self,
        destination: &Path,
        flats: &FlatFiles,
        mut progress: impl FnMut(ExportProgress) -> ControlFlow<()>,
    ) -> Result<LibraryExportReport, LibraryError> {
        if !destination.is_dir() {
            return Err(LibraryError::NotFound(destination.to_path_buf()));
        }
        let folder = create_free_folder(destination, &self.root_folder.name, &mut HashSet::new())?;
        let mut report = LibraryExportReport {
            folder: folder.clone(),
            ..LibraryExportReport::default()
        };
        let mut credits = Vec::new();
        let (flow, refused) = delivering(self.total, |deliver| {
            let mut run = Run {
                flats,
                progress: &mut progress,
                report: &mut report,
                deliver,
                done: 0,
                total: self.total,
                credits: &mut credits,
            };
            write_folder(&self.root_folder, &folder, &mut run)
        });
        report.canceled = flow.is_break();
        report.exported -= refused.len();
        if let Some(table) = &self.credits {
            let refused: HashSet<&Path> = refused.iter().map(|file| file.path.as_path()).collect();
            credits.retain(|(path, _)| !refused.contains(path.as_path()));
            if let Err(error) = write_credits(table, &folder, credits) {
                report.failures.push(ExportFailure {
                    name: table.file_name.clone(),
                    annotated_copy: false,
                    error: error.into(),
                });
            }
        }
        report
            .failures
            .extend(refused.into_iter().map(|refused| ExportFailure {
                name: refused.tag.name,
                annotated_copy: refused.tag.annotated_copy,
                error: refused.error.into(),
            }));
        Ok(report)
    }
}

fn write_credits(
    table: &CreditsTable,
    folder: &Path,
    written: Vec<(PathBuf, Credits)>,
) -> io::Result<()> {
    if written.is_empty() {
        return Ok(());
    }
    let lines: Vec<(String, Credits)> = written
        .into_iter()
        .map(|(path, credits)| {
            let inside = path.strip_prefix(folder).unwrap_or(&path);
            let file = inside.to_string_lossy();
            let file = if file.starts_with(['=', '+', '-', '@']) {
                format!("./{file}")
            } else {
                file.into_owned()
            };
            (file, credits)
        })
        .collect();
    let contents = credits_table::written(&table.headings, &lines);
    let (mut file, path) = create_free_file(
        folder,
        &table.file_name,
        Some(CREDITS_EXTENSION),
        &mut HashSet::new(),
    )
    .map_err(at_destination)?;
    if let Err(error) = file.write_all(contents.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(at_destination(error));
    }
    deliver(file, &path, contents.len() as u64)
}

impl FolderPlan {
    fn any_file(&self, holds: &dyn Fn(&FilePlan) -> bool) -> bool {
        self.files.iter().any(holds) || self.folders.iter().any(|folder| folder.any_file(holds))
    }

    fn collect_annotated(&self, found: &mut HashSet<AssetId>) {
        found.extend(self.files.iter().filter_map(|file| file.flat_of));
        for folder in &self.folders {
            folder.collect_annotated(found);
        }
    }

    fn file_count(&self) -> usize {
        self.files.len()
            + self
                .folders
                .iter()
                .map(FolderPlan::file_count)
                .sum::<usize>()
    }
}

struct Named {
    name: String,
    annotated_copy: bool,
}

struct Run<'a> {
    flats: &'a FlatFiles,
    progress: &'a mut dyn FnMut(ExportProgress) -> ControlFlow<()>,
    report: &'a mut LibraryExportReport,
    deliver: &'a dyn Fn(Delivery<Named>),
    done: usize,
    total: usize,
    credits: &'a mut Vec<(PathBuf, Credits)>,
}

impl Run<'_> {
    fn advance(&mut self) -> ControlFlow<()> {
        self.done += 1;
        (self.progress)(ExportProgress {
            done: self.done,
            total: self.total,
        })
    }
}

fn write_folder(plan: &FolderPlan, path: &Path, run: &mut Run<'_>) -> ControlFlow<()> {
    let mut taken = HashSet::new();
    for file in &plan.files {
        match copy_file(file, path, run.flats, &mut taken) {
            Ok(delivery) => {
                run.report.exported += 1;
                run.credits
                    .push((delivery.path.clone(), file.credits.clone()));
                (run.deliver)(delivery);
            }
            Err(error) => run.report.failures.push(ExportFailure {
                name: file.display_name.clone(),
                annotated_copy: file.flat_of.is_some(),
                error: error.into(),
            }),
        }
        run.advance()?;
    }
    for sub_plan in &plan.folders {
        match create_free_folder(path, &sub_plan.name, &mut taken) {
            Ok(sub_path) => write_folder(sub_plan, &sub_path, run)?,
            Err(error) => report_unwritten_folder(sub_plan, &error, run)?,
        }
    }
    ControlFlow::Continue(())
}

fn report_unwritten_folder(
    plan: &FolderPlan,
    error: &io::Error,
    run: &mut Run<'_>,
) -> ControlFlow<()> {
    for file in &plan.files {
        run.report.failures.push(ExportFailure {
            name: file.display_name.clone(),
            annotated_copy: file.flat_of.is_some(),
            error: io::Error::new(error.kind(), error.to_string()).into(),
        });
        run.advance()?;
    }
    for sub_plan in &plan.folders {
        report_unwritten_folder(sub_plan, error, run)?;
    }
    ControlFlow::Continue(())
}

fn copy_file(
    file: &FilePlan,
    folder: &Path,
    flats: &FlatFiles,
    taken: &mut HashSet<String>,
) -> io::Result<Delivery<Named>> {
    let source = match file.flat_of {
        Some(id) => Source::Render(flats.get(&id).cloned().ok_or_else(flat_unavailable)?),
        None => match &file.source {
            Ok(original) => Source::Original(original.clone()),
            Err(recorded) => {
                return Err(io::Error::other(LibraryError::UnsafeStorage(
                    recorded.clone(),
                )));
            }
        },
    };
    let (mut target, copy) =
        create_free_file(folder, &file.base_name, file.extension.as_deref(), taken)
            .map_err(at_destination)?;
    let copied = source
        .open()
        .and_then(|mut source| io::copy(&mut source, &mut target));
    match copied {
        Ok(bytes) => Ok(Delivery {
            file: target,
            path: copy,
            bytes,
            tag: Named {
                name: file.display_name.clone(),
                annotated_copy: file.flat_of.is_some(),
            },
        }),
        Err(error) => {
            let _ = fs::remove_file(&copy);
            Err(error)
        }
    }
}

fn create_free_folder(
    parent: &Path,
    base: &str,
    taken: &mut HashSet<String>,
) -> io::Result<PathBuf> {
    with_accepted_name(base, |base| {
        loop {
            let path = parent.join(free_name(base, None, taken));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    })
}

fn outline_of(
    collection: &Collection,
    depth: usize,
    all: &[Collection],
    own_files: &HashMap<CollectionId, usize>,
    folders: &mut Vec<OutlineFolder>,
) {
    folders.push(OutlineFolder {
        depth,
        name: export_base_name(&collection.name, None).unwrap_or_else(|| collection.id.to_string()),
        files: files_below(collection, all, own_files),
    });
    if depth < OUTLINE_DEPTH {
        for child in all
            .iter()
            .filter(|child| child.parent == Some(collection.id))
        {
            outline_of(child, depth + 1, all, own_files, folders);
        }
    }
}

fn files_below(
    collection: &Collection,
    all: &[Collection],
    own_files: &HashMap<CollectionId, usize>,
) -> usize {
    own_files.get(&collection.id).copied().unwrap_or(0)
        + all
            .iter()
            .filter(|child| child.parent == Some(collection.id))
            .map(|child| files_below(child, all, own_files))
            .sum::<usize>()
}
