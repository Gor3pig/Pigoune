use std::collections::HashSet;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use super::deletion::Deletion;
use super::{AssetId, Library, LibraryError, OriginalFile, companions, content, layout};

const DELETION_PATIENCE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthTarget {
    pub id: AssetId,
    pub display_name: String,
    pub collection: Option<String>,
    trashed: bool,
    stored_path: PathBuf,
    expected_hash: String,
    expected_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthPlan {
    root: PathBuf,
    targets: Vec<HealthTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthIssue {
    pub id: AssetId,
    pub display_name: String,
    pub collection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HealthReport {
    pub checked: usize,
    pub missing: Vec<HealthIssue>,
    pub damaged: Vec<HealthIssue>,
    pub unrecorded: Vec<PathBuf>,
}

impl HealthReport {
    #[must_use]
    pub fn problems(&self) -> usize {
        self.missing.len() + self.damaged.len() + self.unrecorded.len()
    }
}

impl Library {
    pub fn health_plan(&self) -> Result<HealthPlan, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT id, display_name, stored_path, content_hash, byte_size,
                (SELECT min(collections.name) FROM asset_collections
                    JOIN collections ON collections.id = asset_collections.collection_id
                    WHERE asset_collections.asset_id = assets.id
                    AND collections.trashed_at_unix_ms IS NULL),
                trashed_at_unix_ms IS NOT NULL
             FROM assets ORDER BY added_at_unix_ms, id",
        )?;
        let targets = statement
            .query_map([], |row| {
                Ok(HealthTarget {
                    id: row.get(0)?,
                    display_name: row.get(1)?,
                    stored_path: PathBuf::from(row.get::<_, String>(2)?),
                    expected_hash: row.get(3)?,
                    expected_bytes: row.get(4)?,
                    collection: row.get(5)?,
                    trashed: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(HealthPlan {
            root: self.root.clone(),
            targets,
        })
    }
}

impl HealthPlan {
    #[must_use]
    pub fn total(&self) -> usize {
        self.targets.len()
    }

    pub fn run(
        &self,
        mut progress: impl FnMut(HealthProgress) -> ControlFlow<()>,
    ) -> Option<HealthReport> {
        let total = self.targets.len();
        let mut report = HealthReport::default();
        for (done, target) in self.targets.iter().enumerate() {
            if progress(HealthProgress { done, total }).is_break() {
                return None;
            }
            if target.trashed {
                continue;
            }
            match self.condition_of(target) {
                Condition::Intact => {}
                Condition::Missing => report.missing.push(issue_of(target)),
                Condition::Damaged => report.damaged.push(issue_of(target)),
            }
            report.checked += 1;
        }
        if progress(HealthProgress { done: total, total }).is_break() {
            return None;
        }
        while Deletion::is_underway(&self.root) {
            if progress(HealthProgress { done: total, total }).is_break() {
                return None;
            }
            thread::sleep(DELETION_PATIENCE);
        }
        report.unrecorded = self.unrecorded_files();
        Some(report)
    }

    fn condition_of(&self, target: &HealthTarget) -> Condition {
        let Ok(original) = OriginalFile::new(&self.root, target.id, &target.stored_path) else {
            return Condition::Missing;
        };
        if original.check().is_err() {
            return Condition::Missing;
        }
        match fs::symlink_metadata(original.path()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Condition::Missing,
            Err(_) => Condition::Damaged,
            Ok(metadata) if !metadata.is_file() => Condition::Missing,
            Ok(metadata) if metadata.len() != target.expected_bytes => Condition::Damaged,
            Ok(_) => match content::digest_original(&original) {
                Ok(digest) if digest.hash == target.expected_hash => Condition::Intact,
                _ => Condition::Damaged,
            },
        }
    }

    fn unrecorded_files(&self) -> Vec<PathBuf> {
        let recorded: HashSet<&Path> = self
            .targets
            .iter()
            .map(|target| target.stored_path.as_path())
            .collect();
        let mut found = Vec::new();
        collect_files(&self.root, &layout::files_dir(&self.root), &mut found);
        let known: HashSet<AssetId> = self.targets.iter().map(|target| target.id).collect();
        found.retain(|file| {
            !recorded.contains(file.as_path())
                && !layout::asset_of_companion(file).is_some_and(|id| known.contains(&id))
                && !companions::is_beside_an_original(&self.root, file)
        });
        found.sort();
        found
    }
}

enum Condition {
    Intact,
    Missing,
    Damaged,
}

fn issue_of(target: &HealthTarget) -> HealthIssue {
    HealthIssue {
        id: target.id,
        display_name: target.display_name.clone(),
        collection: target.collection.clone(),
    }
}

fn collect_files(root: &Path, folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() && layout::is_unfinished_import(&name)
            || kind.is_file() && layout::is_unfinished_replacement_in(folder, &name)
        {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            collect_files(root, &path, found);
        } else if let Ok(relative) = path.strip_prefix(root) {
            found.push(relative.to_path_buf());
        }
    }
}
