use std::fs;

use super::trash::forget_thumbnails;
use super::{AssetId, Library, RemoveRecordError, layout};
use super::{companions, details_store, ignored_duplicates};

impl Library {
    pub fn remove_record_of_missing_file(&mut self, id: AssetId) -> Result<(), RemoveRecordError> {
        let asset = self
            .asset(id)?
            .ok_or(RemoveRecordError::AssetNotFound(id))?;
        let inside = layout::is_stored_path_of(id, &asset.stored_path);
        let file = self.root.join(&asset.stored_path);
        if inside && !matches!(fs::exists(&file), Ok(false)) {
            return Err(RemoveRecordError::FileStillThere(id));
        }
        let transaction = self.connection.transaction()?;
        transaction.execute("DELETE FROM assets WHERE id = ?1", [id])?;
        ignored_duplicates::forget_dead_actions(&transaction)?;
        transaction.commit()?;
        details_store::forget(&mut self.connection, &[id]);
        self.history.clear();
        forget_thumbnails(&self.root, id);
        if inside
            && super::storage_guard::check_asset_folder(&self.root, id).is_ok()
            && let Some(folder) = file.parent()
        {
            companions::forget_unused(&self.root, id, &asset.stored_path, "");
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }
}
