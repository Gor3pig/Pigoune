use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::query_terms::Candidate;
use super::{Asset, AssetId, AssetView, Library, LibraryError, clock};
use crate::media::{AssetColor, AssetFormat, AssetShape, Dimensions, Rgb};

const FIELD_SEPARATOR: char = '\n';
const ALTERNATIVE_SEPARATOR: char = ',';
pub const MAX_QUERY_WORDS: usize = 8;
const MILLISECONDS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetFilter {
    pub text: String,
    pub formats: Vec<AssetFormat>,
    pub favorites_only: bool,
    pub colors: Vec<AssetColor>,
    pub custom_color: Option<Rgb>,
    pub shapes: Vec<AssetShape>,
    pub fits_screen: bool,
    pub screen: Option<Dimensions>,
    pub every_color: bool,
    pub states: Vec<AssetState>,
    pub added: Option<AddedPeriod>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetState {
    Annotated,
    Untagged,
    Unlicensed,
}

impl AssetState {
    pub const ALL: [Self; 3] = [Self::Annotated, Self::Untagged, Self::Unlicensed];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddedPeriod {
    LastSevenDays,
    LastThirtyDays,
    ThisYear,
}

impl AddedPeriod {
    pub const ALL: [Self; 3] = [Self::LastSevenDays, Self::LastThirtyDays, Self::ThisYear];
}

struct Facts<'a> {
    tags: &'a HashMap<AssetId, Vec<String>>,
    annotated: HashSet<AssetId>,
    added_since_unix_ms: Option<i64>,
}

impl AssetFilter {
    #[must_use]
    pub fn text(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn chosen_filters(&self) -> usize {
        self.formats.len()
            + self.colors.len()
            + usize::from(self.custom_color.is_some())
            + usize::from(self.favorites_only)
            + self.shapes.len()
            + usize::from(self.fits_screen)
            + self.states.len()
            + usize::from(self.added.is_some())
    }

    #[must_use]
    pub fn chosen_colors(&self) -> usize {
        self.colors.len() + usize::from(self.custom_color.is_some())
    }

    #[must_use]
    pub fn narrows(&self) -> bool {
        self.chosen_filters() > 0 || !query_groups(&self.text).is_empty()
    }

    fn keeps_apart_from_text(&self, asset: &Asset, facts: &Facts<'_>) -> bool {
        self.states.iter().all(|state| match state {
            AssetState::Annotated => facts.annotated.contains(&asset.id),
            AssetState::Untagged => facts.tags.get(&asset.id).is_none_or(Vec::is_empty),
            AssetState::Unlicensed => asset.license.trim().is_empty(),
        }) && facts
            .added_since_unix_ms
            .is_none_or(|since| asset.added_at_unix_ms >= since)
            && (self.formats.is_empty() || self.formats.contains(&asset.format))
            && (!self.favorites_only || asset.is_favorite)
            && self.keeps_colors_of(asset)
            && self.keeps_shape_of(asset)
            && self.keeps_size_of(asset)
    }

    fn keeps_shape_of(&self, asset: &Asset) -> bool {
        self.shapes.is_empty()
            || asset
                .dimensions
                .is_some_and(|size| self.shapes.contains(&AssetShape::of(size)))
    }

    fn keeps_size_of(&self, asset: &Asset) -> bool {
        let Some(screen) = self.screen.filter(|_| self.fits_screen) else {
            return true;
        };
        !asset.format.is_vector()
            && asset.dimensions.is_some_and(|size| {
                size.width() >= screen.width() && size.height() >= screen.height()
            })
    }

    fn keeps_colors_of(&self, asset: &Asset) -> bool {
        if self.chosen_colors() == 0 {
            return true;
        }
        let has_family =
            |family: &AssetColor| asset.colors.iter().any(|color| color.family == *family);
        let has_custom = |custom: Rgb| {
            asset
                .colors
                .iter()
                .any(|color| custom.is_close_to(color.average))
        };
        if self.every_color {
            self.colors.iter().all(has_family) && self.custom_color.is_none_or(has_custom)
        } else {
            self.colors.iter().any(has_family) || self.custom_color.is_some_and(has_custom)
        }
    }
}

impl Library {
    pub fn find_assets_in(
        &self,
        view: AssetView,
        filter: &AssetFilter,
    ) -> Result<Vec<Asset>, LibraryError> {
        if !filter.narrows() {
            return self.visible_assets_in(view);
        }
        let filter = self.with_library_screen(filter);
        let assets = self.shared_assets(view)?;
        let tags = self.tag_names_by_asset()?;
        Ok(self
            .matching(assets.iter(), &filter, &tags)?
            .into_iter()
            .cloned()
            .collect())
    }

    pub fn assets_left_out(
        &self,
        view: AssetView,
        filter: &AssetFilter,
        assets: &[AssetId],
    ) -> Result<Vec<AssetId>, LibraryError> {
        if !filter.narrows() {
            return self.assets_outside_view(view, assets);
        }
        let asked: HashSet<AssetId> = assets.iter().copied().collect();
        let filter = self.with_library_screen(filter);
        let shared = self.shared_assets(view)?;
        let tags = self.tag_names_by_asset()?;
        let found: HashSet<AssetId> = self
            .matching(
                shared.iter().filter(|asset| asked.contains(&asset.id)),
                &filter,
                &tags,
            )?
            .into_iter()
            .map(|asset| asset.id)
            .collect();
        Ok(assets
            .iter()
            .copied()
            .filter(|asset| !found.contains(asset))
            .collect())
    }

    pub(super) fn matching<'a>(
        &self,
        assets: impl IntoIterator<Item = &'a Asset>,
        filter: &AssetFilter,
        tags: &HashMap<AssetId, Vec<String>>,
    ) -> Result<Vec<&'a Asset>, LibraryError> {
        let terms = self.terms_of(&filter.text)?;
        let facts = Facts {
            tags,
            annotated: if filter.states.contains(&AssetState::Annotated) {
                self.annotated_ids()?
            } else {
                HashSet::new()
            },
            added_since_unix_ms: filter
                .added
                .map(|period| self.beginning_of(period))
                .transpose()?,
        };
        let image_texts =
            (self.searches_image_text && !terms.is_empty()).then(|| self.image_texts_by_asset());
        let mut cache = self.query_cache.lock(self.connection.total_changes());
        let cacheable = self.connection.is_autocommit();
        Ok(assets
            .into_iter()
            .filter(|asset| {
                filter.keeps_apart_from_text(asset, &facts)
                    && (terms.is_empty() || {
                        let tags = tags.get(&asset.id).map_or(&[][..], Vec::as_slice);
                        let text = if cacheable {
                            Cow::Borrowed(
                                cache
                                    .texts
                                    .entry(asset.id)
                                    .or_insert_with(|| searchable_text(asset, tags))
                                    .as_str(),
                            )
                        } else {
                            Cow::Owned(searchable_text(asset, tags))
                        };
                        terms.accept(&Candidate {
                            asset,
                            tags,
                            text: &text,
                            image_text: image_texts.as_ref().and_then(|texts| texts.get(&asset.id)),
                        })
                    })
            })
            .collect())
    }

    fn beginning_of(&self, period: AddedPeriod) -> Result<i64, LibraryError> {
        let days_ago = |days: i64| clock::now_unix_ms() - days * MILLISECONDS_PER_DAY;
        match period {
            AddedPeriod::LastSevenDays => Ok(days_ago(7)),
            AddedPeriod::LastThirtyDays => Ok(days_ago(30)),
            AddedPeriod::ThisYear => Ok(self.connection.query_row(
                "SELECT unixepoch('now', 'localtime', 'start of year', 'utc') * 1000",
                [],
                |row| row.get(0),
            )?),
        }
    }

    pub(super) fn count_among<'a>(
        &self,
        filter: &AssetFilter,
        assets: impl IntoIterator<Item = &'a Asset>,
        tags: &HashMap<AssetId, Vec<String>>,
    ) -> Result<usize, LibraryError> {
        if !filter.narrows() {
            return Ok(assets.into_iter().count());
        }
        let filter = self.with_library_screen(filter);
        Ok(self.matching(assets, &filter, tags)?.len())
    }

    pub(super) fn with_library_screen(&self, filter: &AssetFilter) -> AssetFilter {
        AssetFilter {
            screen: filter.screen.or(self.screen),
            ..filter.clone()
        }
    }

    pub(super) fn tag_names_by_asset(
        &self,
    ) -> Result<Arc<HashMap<AssetId, Vec<String>>>, LibraryError> {
        let stamp = self.connection.total_changes();
        let cacheable = self.connection.is_autocommit();
        if cacheable && let Some(known) = self.query_cache.lock(stamp).tags.clone() {
            return Ok(known);
        }
        let mut statement = self.connection.prepare(
            "WITH RECURSIVE reach(tag_id, ancestor_id) AS (
                 SELECT id, id FROM tags
                 UNION
                 SELECT reach.tag_id, tags.parent_id FROM reach
                 JOIN tags ON tags.id = reach.ancestor_id
                 WHERE tags.parent_id IS NOT NULL
             )
             SELECT asset_tags.asset_id, tags.name FROM asset_tags
             JOIN reach ON reach.tag_id = asset_tags.tag_id
             JOIN tags ON tags.id = reach.ancestor_id",
        )?;
        let mut names: HashMap<AssetId, Vec<String>> = HashMap::new();
        for row in statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (asset, name) = row?;
            names.entry(asset).or_default().push(name);
        }
        let names = Arc::new(names);
        if cacheable {
            self.query_cache.lock(stamp).tags = Some(names.clone());
        }
        Ok(names)
    }
}

#[must_use]
pub fn query_groups(query: &str) -> Vec<Vec<String>> {
    let mut remaining = MAX_QUERY_WORDS;
    all_query_groups(query)
        .into_iter()
        .map(|words| {
            let kept: Vec<String> = words.into_iter().take(remaining).collect();
            remaining -= kept.len();
            kept
        })
        .filter(|words| !words.is_empty())
        .collect()
}

#[must_use]
pub fn query_word_count(query: &str) -> usize {
    all_query_groups(query).iter().map(Vec::len).sum()
}

fn all_query_groups(query: &str) -> Vec<Vec<String>> {
    query
        .split(ALTERNATIVE_SEPARATOR)
        .map(|group| {
            let words = words_with(group, char::is_alphanumeric);
            if words.is_empty() {
                words_with(group, is_worth_searching)
                    .into_iter()
                    .filter(|word| !comparable(word).trim().is_empty())
                    .collect()
            } else {
                words
            }
        })
        .filter(|words| !words.is_empty())
        .collect()
}

fn words_with(group: &str, is_expected: impl Fn(char) -> bool) -> Vec<String> {
    group
        .split_whitespace()
        .filter(|word| word.chars().any(&is_expected))
        .map(str::to_owned)
        .collect()
}

fn is_worth_searching(character: char) -> bool {
    let is_punctuation = character.is_ascii_punctuation()
        || matches!(
            character,
            '\u{2000}'..='\u{206f}' | '«' | '»' | '¡' | '¿' | '·' | '\u{feff}'
        );
    !is_punctuation && !character.is_control() && !is_combining_mark(character)
}

#[must_use]
pub fn query_text(groups: &[Vec<String>]) -> String {
    groups
        .iter()
        .filter(|words| !words.is_empty())
        .map(|words| words.join(" "))
        .collect::<Vec<_>>()
        .join(&format!("{ALTERNATIVE_SEPARATOR} "))
}

#[cfg(test)]
fn search_groups(query: &str) -> Vec<Vec<String>> {
    query_groups(query)
        .into_iter()
        .map(|words| words.iter().map(|word| comparable(word)).collect())
        .collect()
}

#[cfg(test)]
fn search_words(query: &str) -> Vec<String> {
    search_groups(&query.replace(ALTERNATIVE_SEPARATOR, " "))
        .into_iter()
        .flatten()
        .collect()
}

fn searchable_text(asset: &Asset, tags: &[String]) -> String {
    let fields = [
        asset.display_name.as_str(),
        asset.note.as_str(),
        asset.source_url.as_str(),
        asset.license.as_str(),
        asset.author.as_str(),
    ];
    let tags = tags.iter().map(String::as_str);
    let mut text = String::new();
    for field in fields.into_iter().chain(tags) {
        push_field(&mut text, &comparable(field));
    }
    let original = comparable(name_without_extension(&asset.original_file_name));
    if !text.contains(&original) {
        push_field(&mut text, &original);
    }
    text
}

fn push_field(text: &mut String, field: &str) {
    text.push_str(field);
    text.push(FIELD_SEPARATOR);
}

fn name_without_extension(file_name: &str) -> &str {
    Path::new(file_name)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(file_name)
}

#[must_use]
pub fn comparable(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for character in text
        .nfkd()
        .filter(|character| !is_combining_mark(*character))
        .flat_map(char::to_lowercase)
    {
        match special_letter(character) {
            Some(letters) => plain.push_str(letters),
            None => plain.push(character),
        }
    }
    plain
}

fn special_letter(character: char) -> Option<&'static str> {
    match character {
        'œ' => Some("oe"),
        'æ' => Some("ae"),
        'ß' => Some("ss"),
        'ø' => Some("o"),
        'ł' => Some("l"),
        'đ' => Some("d"),
        'ı' => Some("i"),
        '\u{2018}' | '\u{2019}' | '\u{02bc}' => Some("'"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_QUERY_WORDS, comparable, query_groups, query_text, query_word_count, search_groups,
        search_words,
    };

    #[test]
    fn a_symbol_beside_words_is_left_out_of_the_search() {
        assert_eq!(search_words("1920 \u{d7} 1080"), ["1920", "1080"]);
        assert_eq!(search_words("facture 25 €"), ["facture", "25"]);
        assert_eq!(search_words("total → 2024 ✓"), ["total", "2024"]);
        assert_eq!(
            search_groups("facture 25 €, 🎉"),
            [
                vec!["facture".to_owned(), "25".to_owned()],
                vec!["🎉".to_owned()]
            ]
        );
    }

    #[test]
    fn a_symbol_is_searched_and_a_lone_punctuation_mark_is_not() {
        assert_eq!(search_words("🎉 © €"), ["🎉", "©", "€"]);
        assert_eq!(search_words("❤\u{fe0f}"), search_words("❤"));
        assert!(search_words("- \u{2013} … « » + \u{200d} \u{fe0f}").is_empty());
    }

    #[test]
    fn a_lone_accent_is_not_searched() {
        assert!(query_groups("\u{b4} \u{a8} \u{af} \u{b8}").is_empty());
        assert_eq!(query_groups("logo, \u{b4}"), [vec!["logo"]]);
        assert_eq!(query_groups("\u{b4} 🎉"), [vec!["🎉"]]);
    }

    #[test]
    fn every_apostrophe_is_the_same() {
        assert_eq!(comparable("Capture d\u{2019}écran"), "capture d'ecran");
        assert_eq!(comparable("l\u{2018}eau, l\u{02bc}air"), "l'eau, l'air");
    }

    #[test]
    fn ligatures_and_the_dotless_i_are_folded() {
        assert_eq!(comparable("ﬁle ﬂeur ﬃ"), "file fleur ffi");
        assert_eq!(comparable("ISTANBUL ıspanak"), "istanbul ispanak");
        assert_eq!(comparable("Ｆｕｌｌ"), "full");
    }

    #[test]
    fn case_and_accents_are_ignored() {
        assert_eq!(comparable("Élève À L'École"), "eleve a l'ecole");
        assert_eq!(comparable("ÇA"), "ca");
    }

    #[test]
    fn ligatures_and_special_letters_become_plain_letters() {
        assert_eq!(comparable("Cœur ŒUF Sœur"), "coeur oeuf soeur");
        assert_eq!(
            comparable("Æon Straße Ørsted Łódź Đorđe"),
            "aeon strasse orsted lodz dorde"
        );
    }

    #[test]
    fn a_query_is_split_into_comparable_words() {
        assert_eq!(search_words("  Logo   Rouge "), ["logo", "rouge"]);
        assert!(search_words("   ").is_empty());
    }

    #[test]
    fn lone_symbols_are_not_words() {
        assert_eq!(search_words("logo + chèvre & 2"), ["logo", "chevre", "2"]);
    }

    #[test]
    fn a_query_keeps_its_words_as_typed() {
        assert_eq!(
            query_groups(" Logo + Rouge ,, Chèvre"),
            [vec!["Logo", "Rouge"], vec!["Chèvre"]]
        );
    }

    #[test]
    fn groups_become_a_tidy_query_again() {
        let groups = vec![
            vec!["Logo".to_owned(), "Rouge".to_owned()],
            Vec::new(),
            vec!["Chèvre".to_owned()],
        ];
        assert_eq!(query_text(&groups), "Logo Rouge, Chèvre");
        assert_eq!(
            query_groups(&query_text(&groups)),
            query_groups("Logo Rouge, Chèvre")
        );
        assert_eq!(query_text(&[]), "");
    }

    #[test]
    fn only_the_first_words_of_a_long_query_are_kept() {
        let query = "un deux trois, quatre cinq six, sept huit neuf dix";
        let kept: usize = query_groups(query).iter().map(Vec::len).sum();
        assert_eq!(kept, MAX_QUERY_WORDS);
        assert_eq!(query_word_count(query), 10);
        assert_eq!(
            query_groups(query).last().map(Vec::as_slice),
            Some(["sept".to_owned(), "huit".to_owned()].as_slice())
        );
    }

    #[test]
    fn commas_separate_alternatives() {
        assert_eq!(
            search_groups("logo rouge, chèvre,, "),
            [vec!["logo", "rouge"], vec!["chevre"]]
        );
    }
}
