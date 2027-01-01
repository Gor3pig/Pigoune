use std::collections::HashSet;
use std::sync::Arc;

use super::image_text::ImageWord;
use super::search::{comparable, query_groups};
use super::{Asset, AssetId, Library, LibraryError};

const EXCLUSION_SIGN: char = '-';
const TAG_SIGN: char = '#';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryWord<'a> {
    pub excluded: bool,
    pub only_tags: bool,
    pub text: &'a str,
}

impl<'a> QueryWord<'a> {
    #[must_use]
    pub fn of(typed: &'a str) -> Self {
        let (excluded, kept) = match typed.strip_prefix(EXCLUSION_SIGN) {
            Some(rest) if begins_a_word(rest) || tag_asked_by(rest).is_some() => (true, rest),
            _ => (false, typed),
        };
        let (only_tags, text) = tag_asked_by(kept).map_or((false, kept), |tag| (true, tag));
        Self {
            excluded,
            only_tags,
            text,
        }
    }

    fn as_plain_text(self, typed: &'a str) -> &'a str {
        if self.excluded {
            typed.trim_start_matches(EXCLUSION_SIGN)
        } else {
            typed
        }
    }
}

fn tag_asked_by(typed: &str) -> Option<&str> {
    typed
        .strip_prefix(TAG_SIGN)
        .filter(|rest| begins_a_word(rest))
}

fn begins_a_word(text: &str) -> bool {
    text.starts_with(|first: char| !first.is_ascii_punctuation() && !first.is_whitespace())
}

pub(super) struct Candidate<'a> {
    pub asset: &'a Asset,
    pub tags: &'a [String],
    pub text: &'a str,
    pub image_text: Option<&'a String>,
}

#[derive(Debug)]
enum Sought {
    Tag(Vec<String>),
    Text {
        word: String,
        in_image: ImageWord,
        filed: Arc<HashSet<AssetId>>,
    },
}

#[derive(Debug)]
struct Term {
    excluded: bool,
    sought: Sought,
}

impl Term {
    fn accepts(&self, candidate: &Candidate<'_>) -> bool {
        let found = match &self.sought {
            Sought::Tag(names) => candidate.tags.iter().any(|tag| names.contains(tag)),
            Sought::Text {
                word,
                in_image,
                filed,
            } => {
                candidate.text.contains(word.as_str())
                    || filed.contains(&candidate.asset.id)
                    || candidate
                        .image_text
                        .is_some_and(|text| in_image.is_in(text))
            }
        };
        found != self.excluded
    }
}

pub(super) struct QueryTerms(Vec<Vec<Term>>);

impl QueryTerms {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn accept(&self, candidate: &Candidate<'_>) -> bool {
        self.0
            .iter()
            .any(|terms| terms.iter().all(|term| term.accepts(candidate)))
    }
}

impl Library {
    pub(super) fn terms_of(&self, query: &str) -> Result<QueryTerms, LibraryError> {
        query_groups(query)
            .iter()
            .map(|words| words.iter().map(|word| self.term_of(word)).collect())
            .collect::<Result<_, _>>()
            .map(QueryTerms)
    }

    fn term_of(&self, typed: &str) -> Result<Term, LibraryError> {
        let parsed = QueryWord::of(typed);
        if parsed.only_tags {
            let names = self.tag_names_equal_to(&comparable(parsed.text))?;
            if !names.is_empty() {
                return Ok(Term {
                    excluded: parsed.excluded,
                    sought: Sought::Tag(names),
                });
            }
        }
        let word = comparable(parsed.as_plain_text(typed));
        Ok(Term {
            excluded: parsed.excluded,
            sought: Sought::Text {
                in_image: ImageWord::new(&word),
                filed: self.assets_filed_under(&word)?,
                word,
            },
        })
    }

    fn tag_names_equal_to(&self, wanted: &str) -> Result<Vec<String>, LibraryError> {
        let mut statement = self.connection.prepare_cached("SELECT name FROM tags")?;
        let mut names = Vec::new();
        for name in statement.query_map([], |row| row.get::<_, String>(0))? {
            let name = name?;
            if comparable(&name) == wanted {
                names.push(name);
            }
        }
        Ok(names)
    }

    fn assets_filed_under(&self, word: &str) -> Result<Arc<HashSet<AssetId>>, LibraryError> {
        let stamp = self.connection.total_changes();
        let cacheable = self.connection.is_autocommit();
        if cacheable && let Some(known) = self.query_cache.lock(stamp).filed.get(word) {
            return Ok(Arc::clone(known));
        }
        let named: Vec<String> = {
            let mut statement = self.connection.prepare_cached(
                "SELECT id, name FROM collections WHERE trashed_at_unix_ms IS NULL",
            )?;
            let mut named = Vec::new();
            for row in statement.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })? {
                let (id, name) = row?;
                if comparable(&name).contains(word) {
                    named.push(format!("\"{id}\""));
                }
            }
            named
        };
        let filed = Arc::new(if named.is_empty() {
            HashSet::new()
        } else {
            self.assets_below(&format!("[{}]", named.join(",")))?
        });
        if cacheable {
            self.query_cache
                .lock(stamp)
                .filed
                .insert(word.to_owned(), Arc::clone(&filed));
        }
        Ok(filed)
    }

    fn assets_below(&self, collections: &str) -> Result<HashSet<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare_cached(
            "WITH RECURSIVE below(id) AS (
                 SELECT value FROM json_each(?1)
                 UNION
                 SELECT collections.id FROM collections
                 JOIN below ON collections.parent_id = below.id
                 WHERE collections.trashed_at_unix_ms IS NULL
             )
             SELECT DISTINCT asset_id FROM asset_collections
             WHERE collection_id IN (SELECT id FROM below)",
        )?;
        let assets = statement
            .query_map([collections], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(assets)
    }
}

#[cfg(test)]
mod tests {
    use super::QueryWord;

    fn parsed(typed: &str) -> (bool, bool, &str) {
        let word = QueryWord::of(typed);
        (word.excluded, word.only_tags, word.text)
    }

    #[test]
    fn a_hyphen_before_a_word_excludes_it() {
        assert_eq!(parsed("-logo"), (true, false, "logo"));
        assert_eq!(parsed("-Élan"), (true, false, "Élan"));
        assert_eq!(parsed("-🎉"), (true, false, "🎉"));
    }

    #[test]
    fn a_number_sign_before_a_word_asks_for_a_tag() {
        assert_eq!(parsed("#logo"), (false, true, "logo"));
        assert_eq!(parsed("-#logo"), (true, true, "logo"));
    }

    #[test]
    fn other_hyphens_and_number_signs_are_letters_like_others() {
        for typed in ["porte-clés", "logo-", "--save", "-", "#", "-.5", "c#", "##"] {
            assert_eq!(parsed(typed), (false, false, typed));
        }
    }
}
