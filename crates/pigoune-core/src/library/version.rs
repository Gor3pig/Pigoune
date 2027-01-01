use rusqlite::{OptionalExtension, params};

use super::{AssetError, AssetId, Library};

impl Library {
    pub fn take_after_version(&mut self, newer: AssetId, older: AssetId) -> Result<(), AssetError> {
        let old = self.asset(older)?.ok_or(AssetError::NotFound(older))?;
        let new = self.asset(newer)?.ok_or(AssetError::NotFound(newer))?;
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO asset_tags (asset_id, tag_id)
             SELECT ?1, tag_id FROM asset_tags WHERE asset_id = ?2",
            params![newer, older],
        )?;
        transaction.execute(
            "INSERT OR IGNORE INTO asset_collections (asset_id, collection_id)
             SELECT ?1, collection_id FROM asset_collections WHERE asset_id = ?2",
            params![newer, older],
        )?;
        transaction.execute(
            "UPDATE assets SET source_url = ?2, license = ?3, author = ?4 WHERE id = ?1",
            params![newer, old.source_url, old.license, old.author],
        )?;
        let mut name = new.display_name.clone();
        let mut rank = 2;
        while transaction
            .query_row(
                "SELECT 1 FROM assets
                 WHERE id <> ?1 AND display_name = ?2 AND trashed_at_unix_ms IS NULL",
                params![newer, name],
                |_| Ok(()),
            )
            .optional()?
            .is_some()
        {
            name = format!("{} ({rank})", new.display_name);
            rank += 1;
        }
        transaction.execute(
            "UPDATE assets SET display_name = ?2 WHERE id = ?1",
            params![newer, name],
        )?;
        transaction.commit()?;
        Ok(())
    }
}
