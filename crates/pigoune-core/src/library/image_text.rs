use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};

use super::annotated::RENDER_VERSION;
use super::query_terms::QueryWord;
use super::search::{comparable, query_groups};
use super::{AssetId, Library, LibraryError};

const LONGEST_STORED_TEXT: usize = 100_000;
const SHORTEST_INNER_PART: usize = 4;
const LINE_BREAK_HYPHENS: [char; 3] = ['-', '\u{2010}', '\u{ad}'];

fn mark_of_the_annotations() -> String {
    format!(
        "COALESCE((
        SELECT '|typed-text-{RENDER_VERSION}@' || n.updated_at_unix_ms
        FROM main.asset_annotations n WHERE n.asset_id = a.id
    ), '')"
    )
}

fn expected_recipe() -> String {
    format!("(?1 || {})", mark_of_the_annotations())
}

fn mark_of_the_reading(recipe: &str) -> String {
    format!(
        "CASE WHEN instr({recipe}, '|typed-text') > 0
    THEN substr({recipe}, instr({recipe}, '|typed-text')) ELSE '' END"
    )
}

fn read_with_these_annotations() -> String {
    format!(
        "({}) = {}",
        mark_of_the_reading("t.recipe"),
        mark_of_the_annotations()
    )
}

#[derive(Debug)]
pub(super) struct ImageWord(Vec<String>);

impl ImageWord {
    pub fn new(comparable_word: &str) -> Self {
        Self(
            words_of(comparable_word)
                .map(|part| match part.chars().count() {
                    1 => format!(" {part} "),
                    length if length < SHORTEST_INNER_PART => format!(" {part}"),
                    _ => part.to_owned(),
                })
                .collect(),
        )
    }

    pub fn is_in(&self, words: &str) -> bool {
        !self.0.is_empty() && self.0.iter().all(|part| words.contains(part.as_str()))
    }
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn searchable_words(text: &str) -> String {
    let text = comparable(text);
    let mut words = String::from(" ");
    let mut cut_word: Option<&str> = None;
    for line in text.lines() {
        for (position, word) in words_of(line).enumerate() {
            if position == 0
                && let Some(start) = cut_word.take()
            {
                words.push_str(start);
                words.push_str(word);
                words.push(' ');
            }
            words.push_str(word);
            words.push(' ');
        }
        cut_word = line
            .trim_end()
            .strip_suffix(LINE_BREAK_HYPHENS)
            .and_then(|line| words_of(line).last());
    }
    words
}

#[must_use]
pub fn line_with_query<'a>(text: &'a str, query: &str) -> Option<&'a str> {
    let wanted: Vec<ImageWord> = query_groups(query)
        .iter()
        .flatten()
        .map(|word| QueryWord::of(word))
        .filter(|word| !word.excluded)
        .map(|word| ImageWord::new(&comparable(word.text)))
        .collect();
    text.lines()
        .map(|line| (line, searchable_words(line)))
        .map(|(line, words)| {
            (
                line,
                wanted.iter().filter(|word| word.is_in(&words)).count(),
            )
        })
        .rev()
        .max_by_key(|(_, count)| *count)
        .filter(|(_, count)| *count > 0)
        .map(|(line, _)| line)
}

fn shortened(text: &str) -> &str {
    let text = text.trim();
    if text.len() <= LONGEST_STORED_TEXT {
        return text;
    }
    let end = text.floor_char_boundary(LONGEST_STORED_TEXT);
    text[..end]
        .rfind(char::is_whitespace)
        .map_or(&text[..end], |space| &text[..space])
}

impl Library {
    pub fn assets_awaiting_image_text(
        &self,
        recipe: &str,
        limit: usize,
    ) -> Result<Vec<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT a.id FROM main.assets a
             LEFT JOIN details.image_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL
               AND (t.asset_id IS NULL OR t.recipe <> {}
                    OR t.content_hash <> a.content_hash)
             ORDER BY t.asset_id IS NOT NULL, t.text = '',
                      a.added_at_unix_ms DESC, a.id DESC LIMIT ?2",
            expected_recipe()
        ))?;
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
            &format!(
                "SELECT COUNT(CASE WHEN t.asset_id IS NULL OR t.recipe <> {}
                                 OR t.content_hash <> a.content_hash THEN 1 END),
                    COUNT(*)
             FROM main.assets a
             LEFT JOIN details.image_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL",
                expected_recipe()
            ),
            [recipe],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn analysis_backlog_with_text(&self, recipe: &str) -> Result<(u64, u64), LibraryError> {
        self.known_backlog
            .or_count(self.connection.total_changes(), Some(recipe), || {
                self.count_analysis_backlog_with_text(recipe)
            })
    }

    fn count_analysis_backlog_with_text(&self, recipe: &str) -> Result<(u64, u64), LibraryError> {
        Ok(self.connection.query_row(
            &format!(
                "SELECT COUNT(CASE WHEN a.colors IS NULL OR a.visual_hash IS NULL
                                 OR t.asset_id IS NULL OR t.recipe <> {}
                                 OR t.content_hash <> a.content_hash THEN 1 END),
                    COUNT(*)
             FROM main.assets a
             LEFT JOIN details.image_texts t ON t.asset_id = a.id
             WHERE a.trashed_at_unix_ms IS NULL",
                expected_recipe()
            ),
            [recipe],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub fn record_image_texts(
        &mut self,
        recipe: &str,
        batch: &[(AssetId, String)],
    ) -> Result<(), LibraryError> {
        let texts: Vec<(AssetId, &str, String)> = batch
            .iter()
            .map(|(id, raw)| {
                let text = shortened(raw);
                (*id, text, searchable_words(text))
            })
            .collect();
        self.keeping_queries_cached(|library| library.store_image_texts(recipe, &texts))?;
        if self.connection.is_autocommit() {
            let words = texts.into_iter().map(|(id, _, words)| (id, words));
            self.query_cache
                .adopt_image_texts(self.connection.total_changes(), words.collect());
        }
        Ok(())
    }

    pub fn read_image_texts_again(&mut self) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| {
            library.connection.execute(
                &format!(
                    "UPDATE details.image_texts SET recipe = {}",
                    mark_of_the_reading("recipe")
                ),
                [],
            )
        })?;
        Ok(())
    }

    pub fn has_image_texts(&self) -> Result<bool, LibraryError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM details.image_texts)",
            [],
            |row| row.get(0),
        )?)
    }

    pub fn erase_image_texts(&mut self) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| {
            library
                .connection
                .execute("DELETE FROM details.image_texts", [])
        })?;
        self.query_cache.forget_image_texts();
        let _ = self.connection.execute_batch("VACUUM details");
        Ok(())
    }

    fn store_image_texts(
        &mut self,
        recipe: &str,
        texts: &[(AssetId, &str, String)],
    ) -> Result<(), LibraryError> {
        let transaction = self.connection.transaction()?;
        {
            let mut statement = transaction.prepare_cached(&format!(
                "INSERT OR REPLACE INTO details.image_texts
                     (asset_id, recipe, content_hash, text, words)
                 SELECT a.id, {}, a.content_hash, ?3, ?4
                 FROM main.assets a WHERE a.id = ?2",
                expected_recipe()
            ))?;
            for (id, text, words) in texts {
                statement.execute(params![recipe, id, text, words])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn image_text(&self, id: AssetId) -> Result<Option<String>, LibraryError> {
        Ok(self
            .connection
            .query_row(
                &format!(
                    "SELECT t.text FROM details.image_texts t
                     JOIN main.assets a ON a.id = t.asset_id AND a.content_hash = t.content_hash
                     WHERE t.asset_id = ?1 AND t.text <> '' AND {}",
                    read_with_these_annotations()
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?)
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
        let mut statement = self.connection.prepare(&format!(
            "SELECT t.asset_id, t.words FROM details.image_texts t
             JOIN main.assets a ON a.id = t.asset_id AND a.content_hash = t.content_hash
             WHERE t.text <> '' AND {}",
            read_with_these_annotations()
        ))?;
        let texts = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(texts)
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageWord, LONGEST_STORED_TEXT, line_with_query, searchable_words, shortened};
    use crate::library::comparable;

    fn finds(query: &str, text: &str) -> bool {
        ImageWord::new(&comparable(query)).is_in(&searchable_words(text))
    }

    #[test]
    fn case_accents_and_punctuation_are_ignored() {
        let text = "« Élève », L’École !\n(2024) contact@site.fr";
        for query in [
            "eleve",
            "ÉCOLE",
            "l'école",
            "L’école",
            "2024",
            "contact@site.fr",
        ] {
            assert!(finds(query, text), "{query}");
        }
    }

    #[test]
    fn long_words_are_found_inside_others_and_short_ones_only_at_their_start() {
        assert!(finds("suppe", "Gemüsesuppe"));
        assert!(finds("par", "Partir demain"));
        assert!(!finds("art", "Partir demain"));
        assert!(finds("art", "Musée d’art"));
        assert!(!finds("a", "Partir demain"));
        assert!(finds("5", "Page 5"));
        assert!(!finds("5", "Page 15"));
    }

    #[test]
    fn a_word_never_spreads_over_two_words() {
        assert!(!finds("grandefete", "grande fete"));
        assert!(!finds("...", "grande fete"));
    }

    #[test]
    fn a_word_cut_at_the_end_of_a_line_is_found_whole() {
        assert!(finds("bibliothèque", "la biblio-\nthèque ouvre"));
        assert!(finds("ouvre", "la biblio-\nthèque ouvre"));
    }

    #[test]
    fn the_line_with_the_most_words_of_the_query_is_shown() {
        let text = "Musée fermé\nFermeture du musée dimanche\nMerci";

        assert_eq!(line_with_query(text, "musee"), Some("Musée fermé"));
        assert_eq!(
            line_with_query(text, "MUSÉE dimanche"),
            Some("Fermeture du musée dimanche")
        );
        assert_eq!(
            line_with_query("Palette\n#ffcc00", "#ffcc00 -palette"),
            Some("#ffcc00")
        );
        assert_eq!(line_with_query(text, "absent"), None);
        assert_eq!(line_with_query(text, ""), None);
    }

    #[test]
    fn a_huge_text_is_cut_between_two_words() {
        let raw = "école ".repeat(50_000);
        let text = shortened(&raw);

        assert!(text.len() <= LONGEST_STORED_TEXT);
        assert!(text.ends_with("école"));
        assert_eq!(shortened("  court  "), "court");
        assert!(shortened(&"é".repeat(50_000)).len() <= LONGEST_STORED_TEXT);
    }
}
