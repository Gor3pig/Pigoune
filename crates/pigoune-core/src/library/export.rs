use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::cache_guard;
use super::delivery::{Delivery, Refused, at_destination, deliver, delivering};
use super::export_lifetime::{self, EntryKind, Shortage, SpaceProbe};
use super::library_export::ExportProgress;
use super::live_transfer;
use super::portable_name::with_accepted_parts;
use super::{Asset, AssetId, Library, LibraryError, OriginalFile, layout};

#[derive(Debug)]
pub struct CopyFailure {
    pub asset: AssetId,
    pub display_name: String,
    pub error: io::Error,
}

#[derive(Debug)]
pub struct CopyReport {
    pub copies: Vec<PathBuf>,
    pub failures: Vec<CopyFailure>,
    pub canceled: bool,
}

impl CopyReport {
    fn forget_refused(&mut self, refused: Vec<Refused<Named>>) {
        let paths: HashSet<&PathBuf> = refused.iter().map(|refused| &refused.path).collect();
        self.copies.retain(|copy| !paths.contains(copy));
        self.failures
            .extend(refused.into_iter().map(|refused| CopyFailure {
                asset: refused.tag.asset,
                display_name: refused.tag.display_name,
                error: refused.error,
            }));
    }
}

struct Named {
    asset: AssetId,
    display_name: String,
}

#[derive(Debug)]
struct PlannedCopy {
    asset: AssetId,
    display_name: String,
    base: String,
    extension: Option<String>,
    source: io::Result<Source>,
}

#[derive(Debug)]
pub struct SelectionExportPlan {
    folder: PathBuf,
    copies: Vec<PlannedCopy>,
}

impl SelectionExportPlan {
    #[must_use]
    pub fn total(&self) -> usize {
        self.copies.len()
    }

    pub fn run(
        self,
        mut progress: impl FnMut(ExportProgress) -> ControlFlow<()>,
    ) -> Result<CopyReport, LibraryError> {
        let total = self.copies.len();
        let mut taken = HashSet::new();
        let mut report = CopyReport {
            copies: Vec::new(),
            failures: Vec::new(),
            canceled: false,
        };
        let folder = self.folder;
        let copies = self.copies;
        let (written, refused) = delivering(total, |deliver| {
            for (index, planned) in copies.into_iter().enumerate() {
                copy_planned(planned, &folder, &mut taken, &mut report, deliver)?;
                let done = index + 1;
                if progress(ExportProgress { done, total }).is_break() {
                    report.canceled = true;
                    break;
                }
            }
            Ok::<_, LibraryError>(())
        });
        written?;
        report.forget_refused(refused);
        Ok(report)
    }
}

fn copy_planned(
    planned: PlannedCopy,
    folder: &Path,
    taken: &mut HashSet<String>,
    report: &mut CopyReport,
    deliver: &dyn Fn(Delivery<Named>),
) -> Result<(), LibraryError> {
    let first = report.copies.is_empty() && report.failures.is_empty();
    let mut fail = |error: io::Error| {
        report.failures.push(CopyFailure {
            asset: planned.asset,
            display_name: planned.display_name.clone(),
            error,
        });
    };
    let mut source = match planned.source.and_then(|source| source.open()) {
        Ok(source) => source,
        Err(error) => {
            fail(error);
            return Ok(());
        }
    };
    let (mut file, copy) =
        match create_free_file(folder, &planned.base, planned.extension.as_deref(), taken) {
            Ok(created) => created,
            Err(error) if first && refuses_any_file(&error) => return Err(error.into()),
            Err(error) => {
                fail(at_destination(error));
                return Ok(());
            }
        };
    match io::copy(&mut source, &mut file) {
        Ok(bytes) => {
            report.copies.push(copy.clone());
            deliver(Delivery {
                file,
                path: copy,
                bytes,
                tag: Named {
                    asset: planned.asset,
                    display_name: planned.display_name,
                },
            });
        }
        Err(error) => {
            drop(file);
            let _ = fs::remove_file(&copy);
            fail(error);
        }
    }
    Ok(())
}

fn refuses_any_file(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::PermissionDenied
            | io::ErrorKind::ReadOnlyFilesystem
            | io::ErrorKind::StorageFull
    )
}

const MAX_NAME_BYTES: usize = 200;
const FORBIDDEN_CHARACTERS: [char; 2] = ['/', '\0'];
const REPLACEMENT: char = '-';
const MAX_EXTENSION_CHARS: usize = 5;
const DEFAULT_EXTENSION: &str = "png";
pub const FLAT_EXTENSION: &str = "png";

pub type FlatFiles = std::collections::HashMap<AssetId, PathBuf>;

pub fn flat_unavailable() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        "the annotated image could not be rendered",
    )
}

impl Library {
    pub fn export_copies(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.export_copies_checking(assets, flats, &|_| None)
    }

    pub fn export_copies_checking(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
        space: SpaceProbe<'_>,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.export_operation(assets, flats, now_ms(), space)
    }

    pub fn discard_export_copies(&self, copies: &[PathBuf]) {
        discard_exports(&self.root, copies);
    }

    pub(super) fn export_operation(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
        now_ms: u64,
        space: SpaceProbe<'_>,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        run_operation(
            &layout::export_dir(&self.root),
            &self.root,
            &live_transfer::is_protected,
            || self.transfer_items(assets, flats),
            now_ms,
            space,
            &|| true,
        )
    }

    fn source_of(
        &self,
        asset: &Asset,
        annotated: bool,
        flats: &FlatFiles,
    ) -> Result<(Source, Option<String>), LibraryError> {
        if annotated {
            let flat = flats.get(&asset.id).ok_or_else(flat_unavailable)?;
            Ok((
                Source::Render(flat.clone()),
                Some(FLAT_EXTENSION.to_owned()),
            ))
        } else {
            let original = self.original_of(asset)?;
            Ok((Source::Original(original), original_extension(asset)))
        }
    }

    fn transfer_items(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Vec<ExportItem>, LibraryError> {
        let annotated = self.annotated_among(assets)?;
        let found = self.assets_among(assets)?;
        let mut items = Vec::new();
        for id in assets {
            let Some(asset) = found.get(id) else {
                continue;
            };
            let (source, extension) = self.source_of(asset, annotated.contains(id), flats)?;
            items.push(ExportItem {
                source,
                base: base_name_of(asset),
                extension,
            });
        }
        Ok(items)
    }

    pub fn clipboard_copies(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.clipboard_copies_checking(assets, flats, &|_| None)
    }

    pub fn clipboard_copies_checking(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
        space: SpaceProbe<'_>,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.clipboard_operation(assets, flats, now_ms(), space)
    }

    pub(super) fn clipboard_operation(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
        now_ms: u64,
        space: SpaceProbe<'_>,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.clipboard_plan(assets, flats)?
            .map_or_else(|| Ok(Vec::new()), |plan| plan.run_at(now_ms, space))
    }

    pub fn export_plan(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Option<TransferPlan>, LibraryError> {
        self.transfer_plan(TransferFolder::Export, assets, flats)
    }

    pub fn clipboard_plan(
        &self,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Option<TransferPlan>, LibraryError> {
        self.transfer_plan(TransferFolder::Clipboard, assets, flats)
    }

    pub fn opening_plan(
        &self,
        asset: AssetId,
        flats: &FlatFiles,
    ) -> Result<Option<TransferPlan>, LibraryError> {
        self.transfer_plan(TransferFolder::Opening(asset), &[asset], flats)
    }

    fn transfer_plan(
        &self,
        folder: TransferFolder,
        assets: &[AssetId],
        flats: &FlatFiles,
    ) -> Result<Option<TransferPlan>, LibraryError> {
        let items = self.transfer_items(assets, flats)?;
        Ok((!items.is_empty()).then(|| TransferPlan {
            folder,
            library_root: self.root.clone(),
            items,
        }))
    }

    pub fn save_pasted_image(
        &self,
        name: &str,
        extension: &str,
        contents: &[u8],
    ) -> Result<PathBuf, LibraryError> {
        let folder = layout::pasted_dir(&self.root);
        cache_guard::check_folder(&self.root, &folder)?;
        let _ = cache_guard::remove_tree_keeping_links(&folder);
        cache_guard::create_cache_folder(&folder)?;
        let extension = safe_extension(extension);
        let base = export_base_name(name, Some(&extension)).unwrap_or_else(|| name.to_owned());
        let (file, path) = create_free_file(&folder, &base, Some(&extension), &mut HashSet::new())?;
        Ok(write_whole_file(file, path, contents)?)
    }

    pub fn opening_copy(
        &self,
        asset: AssetId,
        flats: &FlatFiles,
    ) -> Result<Option<PathBuf>, LibraryError> {
        self.opening_copy_checking(asset, flats, &|_| None)
    }

    pub fn opening_copy_checking(
        &self,
        asset: AssetId,
        flats: &FlatFiles,
        space: SpaceProbe<'_>,
    ) -> Result<Option<PathBuf>, LibraryError> {
        self.opening_operation(asset, flats, now_ms(), space)
    }

    pub(super) fn opening_operation(
        &self,
        asset: AssetId,
        flats: &FlatFiles,
        now_ms: u64,
        space: SpaceProbe<'_>,
    ) -> Result<Option<PathBuf>, LibraryError> {
        let Some(plan) = self.opening_plan(asset, flats)? else {
            return Ok(None);
        };
        Ok(plan.run_at(now_ms, space)?.into_iter().next())
    }

    pub fn export_to(
        &self,
        assets: &[AssetId],
        folder: &Path,
        flats: &FlatFiles,
    ) -> Result<CopyReport, LibraryError> {
        if !folder.is_dir() {
            return Err(LibraryError::NotFound(folder.to_path_buf()));
        }
        self.selection_export_plan(assets, folder, flats)?
            .run(|_| ControlFlow::Continue(()))
    }

    pub fn selection_export_plan(
        &self,
        assets: &[AssetId],
        folder: &Path,
        flats: &FlatFiles,
    ) -> Result<SelectionExportPlan, LibraryError> {
        if !folder.is_dir() {
            return Err(LibraryError::NotFound(folder.to_path_buf()));
        }
        self.plan_selection(assets, folder, flats)
    }

    pub fn save_converted(
        asset: &Asset,
        folder: &Path,
        name_suffix: Option<&str>,
        extension: &str,
        contents: &[u8],
    ) -> Result<PathBuf, LibraryError> {
        if !folder.is_dir() {
            return Err(LibraryError::NotFound(folder.to_path_buf()));
        }
        let base = match name_suffix {
            Some(suffix) => format!("{}-{suffix}", base_name_of(asset)),
            None => base_name_of(asset),
        };
        let (mut file, path) =
            create_free_file(folder, &base, Some(extension), &mut HashSet::new())?;
        if let Err(error) = file.write_all(contents) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(error.into());
        }
        deliver(file, &path, contents.len() as u64)?;
        Ok(path)
    }

    fn plan_selection(
        &self,
        assets: &[AssetId],
        folder: &Path,
        flats: &FlatFiles,
    ) -> Result<SelectionExportPlan, LibraryError> {
        let annotated = self.annotated_among(assets)?;
        let found = self.assets_among(assets)?;
        let mut copies = Vec::new();
        for id in assets {
            let Some(asset) = found.get(id) else {
                continue;
            };
            let (source, extension) = match self.source_of(asset, annotated.contains(id), flats) {
                Ok((source, extension)) => (Ok(source), extension),
                Err(error) => (Err(io::Error::other(error)), None),
            };
            copies.push(PlannedCopy {
                asset: asset.id,
                display_name: asset.display_name.clone(),
                base: base_name_of(asset),
                extension,
                source,
            });
        }
        Ok(SelectionExportPlan {
            folder: folder.to_path_buf(),
            copies,
        })
    }
}

#[derive(Debug, Clone)]
pub(super) enum Source {
    Original(OriginalFile),
    Render(PathBuf),
}

impl Source {
    fn length(&self) -> Result<u64, LibraryError> {
        match self {
            Self::Original(original) => Ok(fs::symlink_metadata(original.path())?.len()),
            Self::Render(path) => cache_guard::plain_file_length(path),
        }
    }

    pub(super) fn read(&self) -> Result<File, LibraryError> {
        match self {
            Self::Original(original) => original.read(),
            Self::Render(path) => cache_guard::open_plain_checked(path, cache_guard::unsafe_entry),
        }
    }

    pub(super) fn open(&self) -> io::Result<File> {
        self.read().map_err(cache_guard::into_io)
    }
}

pub(super) fn original_extension(asset: &Asset) -> Option<String> {
    Path::new(&asset.original_file_name)
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
}

pub(super) fn base_name_of(asset: &Asset) -> String {
    export_base_name(&asset.display_name, original_extension(asset).as_deref())
        .unwrap_or_else(|| asset.id.to_string())
}

#[must_use]
pub fn annotated_file_name(asset: &Asset, suffix: &str) -> String {
    format!("{} {suffix}.{FLAT_EXTENSION}", base_name_of(asset))
}

pub(super) fn create_free_file(
    folder: &Path,
    base: &str,
    extension: Option<&str>,
    taken: &mut HashSet<String>,
) -> io::Result<(File, PathBuf)> {
    with_accepted_parts(base, extension, |base, extension| {
        loop {
            let path = folder.join(free_name(base, extension, taken));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => return Ok((file, path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    })
}

fn write_whole_file(mut file: File, path: PathBuf, contents: &[u8]) -> io::Result<PathBuf> {
    let written = file.write_all(contents);
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

struct ExportItem {
    source: Source,
    base: String,
    extension: Option<String>,
}

fn length_of(items: &[ExportItem]) -> Result<u64, LibraryError> {
    items.iter().map(|item| item.source.length()).sum()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(0))
}

const SLICE_BYTES: u64 = 8 * 1024 * 1024;

fn random_part() -> u64 {
    Uuid::now_v7().as_u64_pair().1
}

pub struct TransferPlan {
    folder: TransferFolder,
    library_root: PathBuf,
    items: Vec<ExportItem>,
}

enum TransferFolder {
    Export,
    Clipboard,
    Opening(AssetId),
}

impl TransferPlan {
    pub fn run(self, space: SpaceProbe<'_>) -> Result<Vec<PathBuf>, LibraryError> {
        self.run_at(now_ms(), space)
    }

    pub fn run_while(
        self,
        space: SpaceProbe<'_>,
        is_wanted: &dyn Fn() -> bool,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        self.run_at_while(now_ms(), space, is_wanted)
    }

    #[must_use]
    pub fn files(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn bytes(&self) -> u64 {
        length_of(&self.items).unwrap_or(0)
    }

    fn run_at(self, now_ms: u64, space: SpaceProbe<'_>) -> Result<Vec<PathBuf>, LibraryError> {
        self.run_at_while(now_ms, space, &|| true)
    }

    fn run_at_while(
        self,
        now_ms: u64,
        space: SpaceProbe<'_>,
        is_wanted: &dyn Fn() -> bool,
    ) -> Result<Vec<PathBuf>, LibraryError> {
        let root = match self.folder {
            TransferFolder::Export => layout::export_dir(&self.library_root),
            TransferFolder::Clipboard => layout::clipboard_dir(&self.library_root),
            TransferFolder::Opening(asset) => {
                let opening = layout::opening_dir(&self.library_root);
                cache_guard::check_folder(&self.library_root, &opening)?;
                export_lifetime::secure_root(&opening)?;
                opening.join(asset.to_string())
            }
        };
        run_operation(
            &root,
            &self.library_root,
            &live_transfer::is_protected,
            || Ok(self.items),
            now_ms,
            space,
            is_wanted,
        )
    }
}

pub(super) fn transfer_budget_roots(library_root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![
        layout::export_dir(library_root),
        layout::clipboard_dir(library_root),
    ];
    if let Ok(children) = fs::read_dir(layout::opening_dir(library_root)) {
        roots.extend(children.flatten().filter_map(|child| {
            let name = child.file_name();
            let is_folder = child.file_type().is_ok_and(|kind| kind.is_dir());
            (is_folder && AssetId::parse(&name.to_string_lossy()).is_some()).then(|| child.path())
        }));
    }
    roots
}

fn run_operation(
    root: &Path,
    library_root: &Path,
    protected: &dyn Fn(&Path) -> bool,
    items_for: impl FnOnce() -> Result<Vec<ExportItem>, LibraryError>,
    now_ms: u64,
    space: SpaceProbe<'_>,
    is_wanted: &dyn Fn() -> bool,
) -> Result<Vec<PathBuf>, LibraryError> {
    cache_guard::check_folder(library_root, root)?;
    export_lifetime::secure_root(root)?;
    export_lifetime::remove_unfinished(root);
    let items = items_for()?;
    let bytes = length_of(&items)?;
    let (_reservation, others) = export_lifetime::Reservation::of(library_root, bytes);
    let budget_roots = transfer_budget_roots(library_root);
    let budget_roots: Vec<&Path> = budget_roots.iter().map(PathBuf::as_path).collect();
    export_lifetime::make_room_across(&budget_roots, now_ms, bytes, others, protected, &mut || {
        space(root)
    })
    .map_err(|shortage| match shortage {
        Shortage::Disk => LibraryError::StorageFull,
        Shortage::Copies => LibraryError::TooManyCopies,
    })?;
    let (operation, _underway) = loop {
        let name = export_lifetime::operation_name(now_ms, random_part());
        let underway = export_lifetime::Underway::begin(&name);
        match export_lifetime::create_staging(root, &name) {
            Ok(_) => break (name, underway),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    };
    let staging = root.join(export_lifetime::staging_name(&operation));
    let outcome = fill_operation(&items, &staging, is_wanted).and_then(|(names, bytes)| {
        export_lifetime::publish(root, &operation, bytes)?;
        Ok(names)
    });
    match outcome {
        Ok(names) => {
            let published = root.join(&operation);
            Ok(names.iter().map(|name| published.join(name)).collect())
        }
        Err(error) => {
            export_lifetime::discard_staging(root, &operation);
            Err(error)
        }
    }
}

fn fill_operation(
    items: &[ExportItem],
    staging: &Path,
    is_wanted: &dyn Fn() -> bool,
) -> Result<(Vec<String>, u64), LibraryError> {
    let mut taken = HashSet::new();
    let mut names = Vec::with_capacity(items.len());
    let mut bytes = 0;
    for item in items {
        let mut source = item.source.read()?;
        let (mut file, copy) =
            create_free_file(staging, &item.base, item.extension.as_deref(), &mut taken)?;
        bytes += copy_while(&mut source, &mut file, is_wanted)?;
        if let Some(name) = copy.file_name() {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    Ok((names, bytes))
}

fn copy_while(source: &mut File, copy: &mut File, is_wanted: &dyn Fn() -> bool) -> io::Result<u64> {
    let mut bytes = 0;
    loop {
        if !is_wanted() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let written = io::copy(&mut source.take(SLICE_BYTES), copy)?;
        bytes += written;
        if written < SLICE_BYTES {
            return Ok(bytes);
        }
    }
}

pub fn private_copies(
    private_root: &Path,
    files: &[PathBuf],
    space: SpaceProbe<'_>,
) -> Result<Vec<PathBuf>, LibraryError> {
    fs::create_dir_all(private_root)?;
    run_operation(
        &layout::export_dir(private_root),
        private_root,
        &|_| false,
        || files.iter().map(|file| item_of_file(file)).collect(),
        now_ms(),
        space,
        &|| true,
    )
}

fn item_of_file(file: &Path) -> Result<ExportItem, LibraryError> {
    let text =
        |part: Option<&std::ffi::OsStr>| part.map(|part| part.to_string_lossy().into_owned());
    Ok(ExportItem {
        source: Source::Render(file.to_path_buf()),
        base: text(file.file_stem()).ok_or_else(|| LibraryError::NotFound(file.to_path_buf()))?,
        extension: text(file.extension()),
    })
}

pub fn discard_exports(library_root: &Path, copies: &[PathBuf]) {
    let root = layout::export_dir(library_root);
    let operation = copies.first().and_then(|copy| copy.parent());
    if cache_guard::check_folder(library_root, &root).is_err() {
        return;
    }
    for entry in export_lifetime::list_entries(&root) {
        if entry.kind == EntryKind::Operation && operation == Some(root.join(&entry.name).as_path())
        {
            let _ = export_lifetime::remove_entry(&root, &entry);
        }
    }
}

pub fn forget_exports(root: &Path) {
    let now = now_ms();
    export_lifetime::tidy(&layout::export_dir(root), now);
    export_lifetime::tidy_except(
        &layout::clipboard_dir(root),
        now,
        &live_transfer::is_protected,
    );
    export_lifetime::tidy_children(&layout::opening_dir(root), now, &|name| {
        AssetId::parse(name).is_some()
    });
    let _ = cache_guard::remove_tree_keeping_links(&layout::pasted_dir(root));
}

fn safe_extension(extension: &str) -> String {
    let kept: String = extension
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(MAX_EXTENSION_CHARS)
        .collect::<String>()
        .to_lowercase();
    if kept.is_empty() {
        DEFAULT_EXTENSION.to_owned()
    } else {
        kept
    }
}

pub(super) fn export_base_name(display_name: &str, extension: Option<&str>) -> Option<String> {
    let cleaned: String = display_name
        .trim()
        .chars()
        .map(|character| {
            if FORBIDDEN_CHARACTERS.contains(&character) || character.is_control() {
                REPLACEMENT
            } else {
                character
            }
        })
        .collect();
    let without_extension = match extension {
        Some(extension) => strip_extension(&cleaned, extension),
        None => &cleaned,
    };
    let visible = without_extension.trim().trim_start_matches('.').trim();
    (!visible.is_empty()).then(|| truncated(visible).to_owned())
}

fn strip_extension<'a>(name: &'a str, extension: &str) -> &'a str {
    let suffix = format!(".{}", extension.to_lowercase());
    let Some(cut) = name.len().checked_sub(suffix.len()).filter(|cut| *cut > 0) else {
        return name;
    };
    match (name.get(..cut), name.get(cut..)) {
        (Some(stem), Some(tail)) if tail.to_lowercase() == suffix => stem,
        _ => name,
    }
}

fn truncated(name: &str) -> &str {
    if name.len() <= MAX_NAME_BYTES {
        return name;
    }
    let mut end = MAX_NAME_BYTES;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

pub(super) fn free_name(
    base: &str,
    extension: Option<&str>,
    taken: &mut HashSet<String>,
) -> String {
    let with_extension = |stem: &str| match extension {
        Some(extension) => format!("{stem}.{extension}"),
        None => stem.to_owned(),
    };
    let mut name = with_extension(base);
    let mut rank = 2;
    while !taken.insert(name.to_lowercase()) {
        name = with_extension(&format!("{base} ({rank})"));
        rank += 1;
    }
    name
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::super::{export_lifetime, layout};
    use super::{
        export_base_name, forget_exports, free_name, now_ms, private_copies, strip_extension,
    };

    #[test]
    fn private_copies_keep_their_names_leave_the_files_alone_and_end_with_the_day() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = folder.path().join("private");
        let given = [
            folder.path().join("été n°1 #50% l'image.png"),
            folder.path().join("a.b.svg"),
        ];
        for file in &given {
            fs::write(file, "content").expect("written");
        }

        let copies = private_copies(&root, &given, &|_| None).expect("copied");

        let names = |files: &[std::path::PathBuf]| -> Vec<_> {
            files
                .iter()
                .map(|file| file.file_name().map(std::ffi::OsStr::to_owned))
                .collect()
        };
        assert_eq!(names(&copies), names(&given));
        assert!(given.iter().all(|file| file.is_file()));
        forget_exports(&root);
        assert!(copies.iter().all(|copy| copy.is_file()), "still being read");

        let old = aged_by_two_days(copies[0].parent().expect("an operation"));
        forget_exports(&root);
        assert!(!old.exists());
        assert!(given.iter().all(|file| file.is_file()));
    }

    fn aged_by_two_days(operation: &Path) -> PathBuf {
        let folder = operation.parent().expect("a folder");
        let name = operation.file_name().expect("a name").to_string_lossy();
        let aged = export_lifetime::operation_name(now_ms() - 48 * 60 * 60 * 1000, 7);
        fs::rename(
            folder.join(export_lifetime::size_name(&name)),
            folder.join(export_lifetime::size_name(&aged)),
        )
        .expect("record aged");
        fs::rename(operation, folder.join(&aged)).expect("aged");
        folder.join(aged)
    }

    #[test]
    fn work_saved_in_a_copy_is_never_forgotten_wherever_the_copy_was_given() {
        let workspace = tempfile::tempdir().expect("a folder");
        let root = workspace.path();
        let asset = "01a15389-0f99-7438-9ab3-9d143a65c533";
        for folder in [
            layout::export_dir(root),
            layout::clipboard_dir(root),
            layout::opening_dir(root).join(asset),
        ] {
            let prepare = |random| {
                export_lifetime::secure_root(&folder).expect("root");
                let name = export_lifetime::operation_name(now_ms(), random);
                let staging = export_lifetime::create_staging(&folder, &name).expect("staging");
                fs::write(staging.join("logo.svg"), "logo").expect("copied");
                let ready = export_lifetime::publish(&folder, &name, 4).expect("published");
                aged_by_two_days(&ready)
            };
            let edited = prepare(1);
            fs::write(edited.join("logo.svg"), "a longer logo").expect("edited");

            forget_exports(root);
            assert_eq!(
                fs::read_to_string(edited.join("logo.svg")).expect("kept"),
                "a longer logo"
            );
            fs::remove_dir_all(&edited).expect("cleared");

            let untouched = prepare(2);
            forget_exports(root);
            assert!(!untouched.exists());
        }
    }

    #[test]
    fn a_link_is_never_followed_to_make_a_private_copy() {
        let folder = tempfile::tempdir().expect("a folder");
        let secret = folder.path().join("secret.png");
        fs::write(&secret, "secret").expect("written");
        let link = folder.path().join("link.png");
        std::os::unix::fs::symlink(&secret, &link).expect("linked");

        assert!(private_copies(&folder.path().join("private"), &[link], &|_| None).is_err());
    }

    #[test]
    fn an_extension_is_removed_only_where_the_name_really_ends_with_it() {
        assert_eq!(strip_extension("logo.SVG", "svg"), "logo");
        assert_eq!(strip_extension(".svg", "svg"), ".svg");
        assert_eq!(strip_extension("logo.png", "svg"), "logo.png");
        assert_eq!(strip_extension("caf\u{e9}.png", "png"), "caf\u{e9}");
    }

    #[test]
    fn a_letter_whose_lowercase_is_shorter_does_not_break_the_extension_cut() {
        assert_eq!(strip_extension("x.\u{212A}", "k"), "x.\u{212A}");
        assert_eq!(
            strip_extension("\u{212A}\u{212A}\u{212A}.png", "png"),
            "\u{212A}\u{212A}\u{212A}"
        );
    }

    #[test]
    fn the_display_name_becomes_a_safe_file_name() {
        assert_eq!(
            export_base_name("  Logo / GitHub  ", Some("svg")).as_deref(),
            Some("Logo - GitHub")
        );
        assert_eq!(
            export_base_name(".cache", Some("png")).as_deref(),
            Some("cache")
        );
        assert_eq!(export_base_name("   ", Some("png")), None);
    }

    #[test]
    fn an_extension_already_typed_is_not_doubled() {
        assert_eq!(
            export_base_name("logo.SVG", Some("svg")).as_deref(),
            Some("logo")
        );
    }

    #[test]
    fn identical_names_are_numbered() {
        let mut taken = HashSet::new();
        assert_eq!(free_name("Logo", Some("svg"), &mut taken), "Logo.svg");
        assert_eq!(free_name("logo", Some("svg"), &mut taken), "logo (2).svg");
        assert_eq!(free_name("Logo", Some("svg"), &mut taken), "Logo (3).svg");
    }
}

#[cfg(test)]
mod operations {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use super::super::export_lifetime::VolumeSpace;
    use super::super::{AssetId, ImportOutcome, Library, LibraryError};
    use super::FlatFiles;

    const HOUR: u64 = 60 * 60 * 1000;
    const GIB: u64 = 1024 * 1024 * 1024;
    const NOW: u64 = 5_000 * HOUR;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn library() -> (tempfile::TempDir, Library) {
        let workspace = tempfile::tempdir().expect("workspace");
        let library = Library::create(workspace.path(), "Essai").expect("library");
        (workspace, library)
    }

    fn import(library: &mut Library, name: &str) -> AssetId {
        match library.import_file(&fixture(name), None).expect("import") {
            ImportOutcome::Imported(id) => id,
            outcome => panic!("unexpected outcome {outcome:?}"),
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "it stands in for a probe that may not know the free space"
    )]
    fn roomy(_: &Path) -> Option<VolumeSpace> {
        Some(VolumeSpace {
            free: 500 * GIB,
            total: 1000 * GIB,
        })
    }

    fn entries(library: &Library) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(super::layout::export_dir(library.root()))
            .expect("export folder")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_next_export_removes_what_is_older_than_a_day_and_keeps_the_rest() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let old = library
            .export_operation(&[png], &FlatFiles::new(), NOW - 30 * HOUR, &roomy)
            .expect("old");
        let middle = library
            .export_operation(&[png], &FlatFiles::new(), NOW - 5 * HOUR, &roomy)
            .expect("middle");
        let recent = library
            .export_operation(&[png], &FlatFiles::new(), NOW - HOUR, &roomy)
            .expect("recent");

        let current = library
            .export_operation(&[png], &FlatFiles::new(), NOW, &roomy)
            .expect("current");

        assert!(!old[0].exists());
        assert!(middle[0].exists() && recent[0].exists() && current[0].exists());
    }

    #[test]
    fn an_export_that_does_not_fit_fails_without_removing_anything_recent() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let recent = library
            .export_operation(&[png], &FlatFiles::new(), NOW - HOUR, &roomy)
            .expect("recent");
        let before = entries(&library);
        let cramped = |_: &Path| {
            Some(VolumeSpace {
                free: GIB / 32,
                total: 100 * GIB,
            })
        };

        let result = library.export_operation(&[png], &FlatFiles::new(), NOW, &cramped);

        assert!(matches!(result, Err(LibraryError::StorageFull)));
        assert!(recent[0].exists());
        assert_eq!(entries(&library), before);
    }

    #[test]
    fn a_copy_that_begins_never_removes_the_one_that_is_still_being_written() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let plan = |library: &Library| {
            library
                .clipboard_plan(&[png], &FlatFiles::new())
                .expect("planned")
                .expect("one image")
        };
        let clipboard = super::layout::clipboard_dir(library.root());
        std::fs::create_dir_all(&clipboard).expect("folder");
        let name = super::export_lifetime::operation_name(NOW, 7);
        let staging =
            super::export_lifetime::create_staging(&clipboard, &name).expect("being written");
        let underway = super::export_lifetime::Underway::begin(&name);

        let other = plan(&library).run(&roomy).expect("copied");
        assert!(staging.is_dir());
        assert!(other[0].exists());

        drop(underway);
        plan(&library).run(&roomy).expect("copied");
        assert!(!staging.exists());
        assert!(other[0].exists());
    }

    #[test]
    fn planning_a_copy_reads_no_file() {
        let (_workspace, mut library) = library();
        let id = import(&mut library, "red-dot.png");
        let asset = library.asset(id).expect("read").expect("recorded");
        let stored = library.original_of(&asset).expect("safe");
        fs::remove_file(stored.path()).expect("removed");

        let plan = library
            .export_plan(&[id], &FlatFiles::new())
            .expect("planned without looking at the file")
            .expect("one image");

        assert!(plan.run(&roomy).is_err());
        assert!(entries(&library).is_empty(), "{:?}", entries(&library));
    }

    #[test]
    fn a_copy_no_longer_wanted_stops_and_leaves_nothing() {
        let (_workspace, mut library) = library();
        let assets = [
            import(&mut library, "red-dot.png"),
            import(&mut library, "blue-photo.jpg"),
        ];
        let plan = library
            .export_plan(&assets, &FlatFiles::new())
            .expect("planned")
            .expect("two images");
        assert_eq!(plan.files(), 2);
        let sizes = ["red-dot.png", "blue-photo.jpg"]
            .map(|name| fs::metadata(fixture(name)).expect("read").len());
        assert_eq!(plan.bytes(), sizes.iter().sum::<u64>());
        let asked = std::cell::Cell::new(0);

        let stopped = plan.run_while(&roomy, &|| {
            asked.set(asked.get() + 1);
            asked.get() < 2
        });

        assert!(stopped.is_err());
        assert!(entries(&library).is_empty(), "{:?}", entries(&library));
    }

    #[test]
    fn a_big_file_stops_on_the_way_and_is_whole_when_it_is_wanted() {
        let workspace = tempfile::tempdir().expect("a folder");
        let original = workspace.path().join("original");
        let big = super::SLICE_BYTES * 2 + 5;
        let content: Vec<u8> = (0..big).map(|index| (index % 251) as u8).collect();
        fs::write(&original, &content).expect("written");
        let copy_to = |name: &str, slices: u64| {
            let asked = std::cell::Cell::new(0);
            let mut source = fs::File::open(&original).expect("opened");
            let path = workspace.path().join(name);
            let mut file = fs::File::create(&path).expect("created");
            let outcome = super::copy_while(&mut source, &mut file, &|| {
                asked.set(asked.get() + 1);
                asked.get() <= slices
            });
            (outcome, fs::read(path).expect("read"))
        };

        let (stopped, partial) = copy_to("stopped", 1);
        assert_eq!(
            stopped.expect_err("stopped").kind(),
            std::io::ErrorKind::Interrupted
        );
        assert_eq!(partial.len() as u64, super::SLICE_BYTES);

        let (finished, whole) = copy_to("whole", u64::MAX);
        assert_eq!(finished.expect("copied"), big);
        assert!(whole == content, "the copy is the same as the original");
    }

    #[test]
    fn a_copy_leaves_room_for_the_ones_still_being_made() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let copy = || library.export_operation(&[png], &FlatFiles::new(), NOW, &roomy);
        let (reservation, _) = super::export_lifetime::Reservation::of(library.root(), 8 * GIB);

        assert!(matches!(copy(), Err(LibraryError::TooManyCopies)));

        drop(reservation);
        assert!(copy().is_ok());
    }

    #[test]
    fn what_another_copy_already_wrote_is_not_counted_twice() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let tight = |_: &Path| {
            Some(VolumeSpace {
                free: 6 * GIB,
                total: 20 * GIB,
            })
        };
        let copy = || library.export_operation(&[png], &FlatFiles::new(), NOW, &tight);
        let _reservation = super::export_lifetime::Reservation::of(library.root(), 6 * GIB);
        let other = super::export_lifetime::operation_name(NOW, 42);
        let _underway = super::export_lifetime::Underway::begin(&other);
        let clipboard = library.root().join("cache/clipboard");
        super::export_lifetime::secure_root(&clipboard).expect("created");
        let staging = super::export_lifetime::create_staging(&clipboard, &other).expect("created");
        let half_written = fs::File::create(staging.join("huge.tif")).expect("created");

        assert!(matches!(copy(), Err(LibraryError::StorageFull)));

        half_written.set_len(5 * GIB).expect("written");
        assert!(copy().is_ok());
    }

    #[test]
    fn many_copies_made_at_once_all_arrive_whole() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let expected = fs::read(fixture("red-dot.png")).expect("read");
        let plans: Vec<_> = (0..24)
            .map(|_| library.clipboard_plan(&[png], &FlatFiles::new()))
            .map(|plan| plan.expect("planned").expect("one image"))
            .collect();

        let copies: Vec<Vec<PathBuf>> = std::thread::scope(|scope| {
            let running: Vec<_> = plans
                .into_iter()
                .map(|plan| scope.spawn(|| plan.run(&roomy).expect("copied")))
                .collect();
            running
                .into_iter()
                .map(|copy| copy.join().expect("finished"))
                .collect()
        });

        assert_eq!(copies.len(), 24);
        for copy in copies {
            assert_eq!(fs::read(&copy[0]).expect("read"), expected);
        }
    }

    #[test]
    fn a_short_volume_frees_the_oldest_normal_export_and_then_succeeds() {
        let (_workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let normal = library
            .export_operation(&[png], &FlatFiles::new(), NOW - 10 * HOUR, &roomy)
            .expect("normal");
        let recent = library
            .export_operation(&[png], &FlatFiles::new(), NOW - HOUR, &roomy)
            .expect("recent");
        let watched = normal[0].clone();
        let space = move |_: &Path| {
            Some(VolumeSpace {
                free: if watched.exists() { GIB / 2 } else { 500 * GIB },
                total: 100 * GIB,
            })
        };

        let current = library
            .export_operation(&[png], &FlatFiles::new(), NOW, &space)
            .expect("there is room once the old export is gone");

        assert!(!normal[0].exists());
        assert!(recent[0].exists() && current[0].exists());
    }

    #[test]
    fn the_size_of_a_flattened_copy_is_counted_not_the_size_of_the_original() {
        let (workspace, mut library) = library();
        let png = import(&mut library, "red-dot.png");
        let shape = crate::annotations::Shape::new(
            "rectangle",
            crate::annotations::Geometry::Box(crate::annotations::Rect {
                x: 0.0,
                y: 0.0,
                width: 2.0,
                height: 2.0,
            }),
            crate::annotations::Options::new(),
        );
        library
            .save_annotations(
                png,
                &crate::annotations::AnnotationDocument::new(
                    None,
                    vec![crate::annotations::AnnotationObject::new(1, shape)],
                ),
            )
            .expect("annotated");
        let flat = workspace.path().join("flat.png");
        fs::write(&flat, vec![0_u8; 5 * 1024 * 1024]).expect("large flattened copy");
        let mut flats = FlatFiles::new();
        flats.insert(png, flat);
        let tight = |_: &Path| {
            Some(VolumeSpace {
                free: 66 * 1024 * 1024,
                total: 10 * GIB,
            })
        };

        let refused = library.export_operation(&[png], &flats, NOW, &tight);

        assert!(matches!(refused, Err(LibraryError::StorageFull)));
        assert!(entries(&library).is_empty());
    }

    #[test]
    fn a_copy_that_fails_halfway_removes_only_the_new_operation() {
        let (_workspace, mut library) = library();
        let svg = import(&mut library, "dark-circle.svg");
        let png = import(&mut library, "red-dot.png");
        let previous = library
            .export_operation(&[svg], &FlatFiles::new(), NOW - HOUR, &roomy)
            .expect("previous");
        let before = entries(&library);
        let asset = library.asset(png).expect("read").expect("exists");
        let source = library.root().join(&asset.stored_path);
        fs::set_permissions(&source, fs::Permissions::from_mode(0o000)).expect("locked");

        let result = library.export_operation(&[svg, png], &FlatFiles::new(), NOW, &roomy);

        fs::set_permissions(&source, fs::Permissions::from_mode(0o644)).expect("unlocked");
        assert!(result.is_err());
        assert!(previous[0].exists());
        assert_eq!(entries(&library), before);
    }

    #[test]
    fn publishing_is_complete_before_the_paths_are_given() {
        let (_workspace, mut library) = library();
        let svg = import(&mut library, "dark-circle.svg");
        let png = import(&mut library, "red-dot.png");

        let copies = library
            .export_operation(&[svg, png], &FlatFiles::new(), NOW, &roomy)
            .expect("copies");

        for copy in &copies {
            assert!(copy.is_file());
            assert!(!copy.to_string_lossy().contains(".partial"));
        }
        assert!(
            entries(&library)
                .iter()
                .all(|name| !name.ends_with(".partial"))
        );
    }
}
