use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::params;

use super::search::comparable;
use super::{AssetId, Library, LibraryError};

const LONGEST_STORED_TEXT: usize = 20_000;
const SHORTEST_WORD: usize = 2;

#[must_use]
pub fn normalize_image_text(raw: &str) -> String {
    let mut text = String::new();
    for word in comparable(raw).split_whitespace() {
        let word = word.trim_matches(|character: char| !character.is_alphanumeric());
        if word.chars().count() < SHORTEST_WORD {
            continue;
        }
        if text.len() + word.len() + 1 > LONGEST_STORED_TEXT {
            break;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    text
}

impl Library {
    pub fn assets_awaiting_image_text(
        &self,
        recipe: &str,
        limit: usize,
    ) -> Result<Vec<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT a.id FROM main.assets a
             LEFT JOIN details.asset_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL
               AND (t.asset_id IS NULL OR t.recipe <> ?1 OR t.content_hash <> a.content_hash)
             ORDER BY a.added_at_unix_ms DESC, a.id DESC LIMIT ?2",
        )?;
        let ids = statement
            .query_map(
                params![recipe, i64::try_from(limit).unwrap_or(i64::MAX)],
                |row| row.get(0),
            )?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn count_awaiting_image_text(&self, recipe: &str) -> Result<(u64, u64), LibraryError> {
        Ok(self.connection.query_row(
            "SELECT COUNT(CASE WHEN t.asset_id IS NULL OR t.recipe <> ?1
                                 OR t.content_hash <> a.content_hash THEN 1 END),
                    COUNT(*)
             FROM main.assets a
             LEFT JOIN details.asset_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL",
            [recipe],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn analysis_backlog_with_text(&self, recipe: &str) -> Result<(u64, u64), LibraryError> {
        Ok(self.connection.query_row(
            "SELECT COUNT(CASE WHEN a.colors IS NULL OR a.visual_hash IS NULL
                                 OR t.asset_id IS NULL OR t.recipe <> ?1
                                 OR t.content_hash <> a.content_hash THEN 1 END),
                    COUNT(*)
             FROM main.assets a
             LEFT JOIN details.asset_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL",
            [recipe],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn record_image_texts(
        &mut self,
        recipe: &str,
        batch: &[(AssetId, String)],
    ) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| library.store_image_texts(recipe, batch))
    }

    fn store_image_texts(
        &mut self,
        recipe: &str,
        batch: &[(AssetId, String)],
    ) -> Result<(), LibraryError> {
        let transaction = self.connection.transaction()?;
        {
            let mut statement = transaction.prepare_cached(
                "INSERT OR REPLACE INTO details.asset_texts (asset_id, recipe, content_hash, text)
                 SELECT id, ?2, content_hash, ?3 FROM main.assets WHERE id = ?1",
            )?;
            for (id, raw) in batch {
                statement.execute(params![id, recipe, normalize_image_text(raw)])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn forget_all_image_texts(&mut self) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| {
            library
                .connection
                .execute("DELETE FROM details.asset_texts", [])?;
            Ok(())
        })
    }

    pub(super) fn image_texts_by_asset(&self) -> Arc<HashMap<AssetId, String>> {
        let stamp = self.connection.total_changes();
        let cacheable = self.connection.is_autocommit();
        if cacheable && let Some(known) = self.query_cache.lock(stamp).image_texts.clone() {
            return known;
        }
        let texts = Arc::new(self.read_image_texts().unwrap_or_default());
        if cacheable {
            self.query_cache.lock(stamp).image_texts = Some(texts.clone());
        }
        texts
    }

    fn read_image_texts(&self) -> Result<HashMap<AssetId, String>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT t.asset_id, t.text FROM details.asset_texts t
             JOIN main.assets a ON a.id = t.asset_id AND a.content_hash = t.content_hash
             WHERE t.text <> ''",
        )?;
        let texts = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(texts)
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_image_text;

    #[test]
    fn case_accents_and_edge_punctuation_are_removed() {
        assert_eq!(
            normalize_image_text("  « Élève », L'École !\n(2024) "),
            "eleve l'ecole 2024"
        );
    }

    #[test]
    fn single_characters_and_symbols_are_dropped() {
        assert_eq!(normalize_image_text("a | - ~ ok x"), "ok");
    }

    #[test]
    fn inner_punctuation_is_kept_so_addresses_stay_searchable() {
        assert_eq!(normalize_image_text("Mail: me@site.fr."), "mail me@site.fr");
    }

    #[test]
    fn a_huge_text_is_cut_to_a_bounded_size() {
        let raw = "mot ".repeat(50_000);
        assert!(normalize_image_text(&raw).len() <= 20_000);
    }
}
