use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use super::staging::StagingDir;
use super::{AssetId, ImportError, Library};

const BATCH_DURATION: Duration = Duration::from_secs(1);

pub(super) struct ImportBatch {
    staged: Vec<(StagingDir, PathBuf)>,
    restored: Vec<AssetId>,
    started: Instant,
}

impl ImportBatch {
    pub(super) fn begin(connection: &Connection) -> Result<Self, ImportError> {
        connection.execute_batch("BEGIN")?;
        Ok(Self {
            staged: Vec::new(),
            restored: Vec::new(),
            started: Instant::now(),
        })
    }

    pub(super) fn stage(&mut self, staging: StagingDir, destination: PathBuf) {
        self.staged.push((staging, destination));
    }

    pub(super) fn last_staged(&self) -> Option<&Path> {
        self.staged.last().map(|(staging, _)| staging.path())
    }

    pub(super) fn note_restored(&mut self, asset: AssetId) {
        self.restored.push(asset);
    }

    pub(super) fn is_due(&self) -> bool {
        self.started.elapsed() >= BATCH_DURATION
    }

    fn commit(self, connection: &Connection) -> Result<Vec<AssetId>, ImportError> {
        let mut promoted = Vec::with_capacity(self.staged.len());
        for (staging, destination) in self.staged {
            if let Err(error) = promote(staging, &destination) {
                roll_back(connection, &promoted);
                return Err(error.into());
            }
            promoted.push(destination);
        }
        if let Err(error) = connection.execute_batch("COMMIT") {
            roll_back(connection, &promoted);
            return Err(error.into());
        }
        Ok(self.restored)
    }

    pub(super) fn abandon(self, connection: &Connection) {
        roll_back(connection, &[]);
        drop(self.staged);
    }
}

impl Library {
    pub(super) fn commit_batch(&mut self, batch: ImportBatch) -> Result<(), ImportError> {
        for restored in batch.commit(&self.connection)? {
            self.history.forget_trashing_of(restored);
        }
        Ok(())
    }
}

fn promote(staging: StagingDir, destination: &Path) -> io::Result<()> {
    if let Some(bucket) = destination.parent() {
        super::storage_guard::prepare_bucket(bucket).map_err(io::Error::other)?;
    }
    staging.promote_to(destination)
}

fn roll_back(connection: &Connection, promoted: &[PathBuf]) {
    let _ = connection.execute_batch("ROLLBACK");
    for destination in promoted {
        let _ = super::cache_guard::remove_tree_keeping_links(destination);
    }
}
