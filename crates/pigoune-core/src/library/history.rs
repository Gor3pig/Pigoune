use std::collections::VecDeque;

use super::collection_command::Newcomers;
use super::{
    AssetCommand, AssetError, AssetId, CollectionCommand, CollectionError, DuplicateCommand,
    DuplicateError, Library, SmartCollectionCommand, SmartCollectionError, TagCommand, TagError,
};

pub const HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Asset(AssetCommand),
    Collection(CollectionCommand),
    Tag(TagCommand),
    SmartCollection(SmartCollectionCommand),
    Duplicate(DuplicateCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeStamp(u64);

#[derive(Debug, thiserror::Error)]
pub enum UndoError {
    #[error(transparent)]
    Asset(#[from] AssetError),
    #[error(transparent)]
    Collection(#[from] CollectionError),
    #[error(transparent)]
    Tag(#[from] TagError),
    #[error(transparent)]
    SmartCollection(#[from] SmartCollectionError),
    #[error(transparent)]
    Duplicate(#[from] DuplicateError),
}

impl UndoError {
    #[must_use]
    pub fn may_pass(&self) -> bool {
        match self {
            Self::Asset(AssetError::Library(error))
            | Self::Collection(CollectionError::Library(error))
            | Self::Tag(TagError::Library(error))
            | Self::SmartCollection(SmartCollectionError::Library(error))
            | Self::Duplicate(DuplicateError::Library(error)) => error.may_pass(),
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<Entry>,
    redoable: Vec<Entry>,
    recorded: u64,
}

#[derive(Debug)]
struct Entry {
    stamp: ChangeStamp,
    done: Change,
    inverse: Change,
}

impl History {
    pub fn record(&mut self, done: Change, inverse: Change) {
        if inverse.changes_nothing() || inverse == done {
            return;
        }
        let done = done.narrowed_to(&inverse);
        self.redoable.clear();
        if self.entries.len() == HISTORY_LIMIT {
            self.entries.pop_front();
        }
        self.recorded += 1;
        self.entries.push_back(Entry {
            stamp: ChangeStamp(self.recorded),
            done,
            inverse,
        });
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.redoable.clear();
    }

    pub fn forget_trashing_of(&mut self, restored: AssetId) {
        self.redoable.clear();
        self.entries.retain_mut(|entry| {
            let (
                Change::Asset(AssetCommand::SetTrashed {
                    assets: trashed,
                    trashed: true,
                }),
                Change::Asset(AssetCommand::SetTrashed {
                    assets: to_restore,
                    trashed: false,
                }),
            ) = (&mut entry.done, &mut entry.inverse)
            else {
                return true;
            };
            trashed.retain(|asset| *asset != restored);
            to_restore.retain(|asset| *asset != restored);
            !to_restore.is_empty()
        });
    }
}

impl Library {
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.entries.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.history.redoable.is_empty()
    }

    #[must_use]
    pub fn latest_change(&self) -> Option<ChangeStamp> {
        self.history.entries.back().map(|entry| entry.stamp)
    }

    #[must_use]
    pub fn latest_redoable(&self) -> Option<ChangeStamp> {
        self.history.redoable.last().map(|entry| entry.stamp)
    }

    pub fn redo_change(&mut self, stamp: ChangeStamp) -> Result<Option<Change>, UndoError> {
        if self.latest_redoable() == Some(stamp) {
            self.redo()
        } else {
            Ok(None)
        }
    }

    pub fn undo_change(&mut self, stamp: ChangeStamp) -> Result<Option<Change>, UndoError> {
        if self.latest_change() == Some(stamp) {
            self.undo()
        } else {
            Ok(None)
        }
    }

    pub fn undo(&mut self) -> Result<Option<Change>, UndoError> {
        let Some(entry) = self.history.entries.pop_back() else {
            return Ok(None);
        };
        let redo = match self.run_change(&entry.inverse) {
            Ok(redo) => redo,
            Err(error) => {
                if error.may_pass() {
                    self.history.entries.push_back(entry);
                }
                return Err(error);
            }
        };
        self.history.redoable.push(Entry {
            stamp: entry.stamp,
            done: entry.done.clone(),
            inverse: redo,
        });
        Ok(Some(entry.done))
    }

    pub fn redo(&mut self) -> Result<Option<Change>, UndoError> {
        let Some(entry) = self.history.redoable.pop() else {
            return Ok(None);
        };
        let again = match &entry.done {
            Change::Collection(CollectionCommand::Trash { .. }) => &entry.done,
            _ => &entry.inverse,
        };
        let inverse = match self.run_change(again) {
            Ok(inverse) => inverse,
            Err(error) => {
                if error.may_pass() {
                    self.history.redoable.push(entry);
                }
                return Err(error);
            }
        };
        if self.history.entries.len() == HISTORY_LIMIT {
            self.history.entries.pop_front();
        }
        self.history.entries.push_back(Entry {
            stamp: entry.stamp,
            done: entry.done.clone(),
            inverse,
        });
        Ok(Some(entry.done))
    }

    fn run_change(&mut self, change: &Change) -> Result<Change, UndoError> {
        Ok(match change {
            Change::Asset(command) => Change::Asset(self.run_asset_command(command)?),
            Change::Collection(command) => {
                Change::Collection(self.run_collection_command(command, Newcomers::PlacedLast)?)
            }
            Change::Tag(command) => Change::Tag(self.run_tag_command(command)?),
            Change::SmartCollection(command) => {
                Change::SmartCollection(self.run_smart_collection_command(command)?)
            }
            Change::Duplicate(command) => Change::Duplicate(self.run_duplicate_command(command)?),
        })
    }
}

impl Change {
    fn narrowed_to(self, inverse: &Change) -> Change {
        match (self, inverse) {
            (
                Self::Asset(AssetCommand::SetFavorite { favorite, .. }),
                Self::Asset(AssetCommand::SetFavorite { assets, .. }),
            ) => Self::Asset(AssetCommand::SetFavorite {
                assets: assets.clone(),
                favorite,
            }),
            (
                Self::Asset(AssetCommand::SetTrashed { trashed, .. }),
                Self::Asset(AssetCommand::SetTrashed { assets, .. }),
            ) => Self::Asset(AssetCommand::SetTrashed {
                assets: assets.clone(),
                trashed,
            }),
            (
                Self::Collection(CollectionCommand::AddAssets { collection, .. }),
                Self::Collection(CollectionCommand::RemoveAssets { assets, .. }),
            ) => Self::Collection(CollectionCommand::AddAssets {
                collection,
                assets: assets.clone(),
            }),
            (
                Self::Collection(CollectionCommand::RemoveAssets { collection, .. }),
                Self::Collection(CollectionCommand::AddAssets { assets, .. }),
            ) => Self::Collection(CollectionCommand::RemoveAssets {
                collection,
                assets: assets.clone(),
            }),
            (
                Self::Tag(TagCommand::Link { tag, .. }),
                Self::Tag(TagCommand::Unlink { assets, .. }),
            ) => Self::Tag(TagCommand::Link {
                tag,
                assets: assets.clone(),
            }),
            (
                Self::Tag(TagCommand::Unlink { tag, .. }),
                Self::Tag(TagCommand::Link { assets, .. }),
            ) => Self::Tag(TagCommand::Unlink {
                tag,
                assets: assets.clone(),
            }),
            (done, _) => done,
        }
    }

    fn changes_nothing(&self) -> bool {
        match self {
            Self::Asset(command) => command.changes_nothing(),
            Self::Collection(command) => command.changes_nothing(),
            Self::Tag(command) => command.changes_nothing(),
            Self::SmartCollection(_) => false,
            Self::Duplicate(command) => command.changes_nothing(),
        }
    }
}

impl AssetCommand {
    fn changes_nothing(&self) -> bool {
        match self {
            Self::SetFavorite { assets, .. } | Self::SetTrashed { assets, .. } => assets.is_empty(),
            Self::Rename { .. } | Self::SetText { .. } => false,
            Self::Batch(commands) => commands.iter().all(Self::changes_nothing),
        }
    }
}

impl CollectionCommand {
    fn changes_nothing(&self) -> bool {
        match self {
            Self::AddAssets { assets, .. }
            | Self::RemoveAssets { assets, .. }
            | Self::MoveAssets { assets, .. } => assets.is_empty(),
            Self::SetTrashed {
                collections,
                assets,
                ..
            } => collections.is_empty() && assets.is_empty(),
            Self::Create { .. }
            | Self::Delete { .. }
            | Self::Rename { .. }
            | Self::Restyle { .. }
            | Self::SkipDuplicates { .. }
            | Self::Move { .. }
            | Self::Arrange { .. }
            | Self::ArrangeAssets { .. }
            | Self::Trash { .. } => false,
            Self::Batch(commands) => commands.iter().all(Self::changes_nothing),
        }
    }
}

impl TagCommand {
    fn changes_nothing(&self) -> bool {
        match self {
            Self::Link { assets, .. } | Self::Unlink { assets, .. } => assets.is_empty(),
            Self::Add { .. }
            | Self::Rename { .. }
            | Self::Move { .. }
            | Self::Merge { .. }
            | Self::Dissolve { .. }
            | Self::Delete { .. }
            | Self::Recreate { .. } => false,
            Self::Batch(commands) => commands.iter().all(Self::changes_nothing),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AssetCommand, AssetError, Library, LibraryError, TextField};
    use super::UndoError;

    fn limit_pages(library: &Library, pages: u32) {
        library
            .connection
            .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |row| {
                row.get::<_, u32>(0)
            })
            .expect("the limit changes");
    }

    fn pages(library: &Library) -> u32 {
        library
            .connection
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .expect("pages are counted")
    }

    #[test]
    fn an_undo_stopped_by_a_full_disk_can_be_tried_again() {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library");
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/red-dot.png");
        library.import_file(sample.as_ref(), None).expect("import");
        let asset = library.visible_assets().expect("assets")[0].id;
        let long = "a long note ".repeat(20_000);
        for value in [long.as_str(), "short"] {
            library
                .apply_asset_command(&AssetCommand::SetText {
                    asset,
                    field: TextField::Note,
                    value: value.to_owned(),
                })
                .expect("the note changes");
        }
        library.connection.execute_batch("VACUUM").expect("vacuum");
        let latest = library.latest_change();
        limit_pages(&library, pages(&library));

        let refused = library.undo();

        assert!(
            matches!(
                refused,
                Err(UndoError::Asset(AssetError::Library(
                    LibraryError::StorageFull
                )))
            ),
            "{refused:?}"
        );
        assert_eq!(library.latest_change(), latest);
        limit_pages(&library, 1_000_000);
        assert!(library.undo().expect("undo").is_some());
        let note = library.asset(asset).expect("read").expect("asset").note;
        assert_eq!(note, long.trim());
    }
}
