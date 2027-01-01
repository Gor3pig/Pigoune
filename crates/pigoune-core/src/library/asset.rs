use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::collection::{distinct_count, id_batches, ids_as_json};
use super::query_cache::AssetRows;
use super::view::{self, AssetView, SUBTREE};
use super::{AssetId, CollectionId, Library, LibraryError, OriginalFile, layout};
use crate::media::{
    self, AnimationTiming, AssetFormat, Dimensions, DominantColor, VisualAnalysis, VisualDetail,
    dominant_from_text,
};
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{OptionalExtension, Row, params};

const EMBEDDED_SIZES_SEPARATOR: char = ',';
const ASSET_COLUMNS: &str =
    "id, display_name, original_file_name, stored_path, format, width, height,
    byte_size, content_hash, is_animated, embedded_sizes, added_at_unix_ms, trashed_at_unix_ms,
    is_favorite, note, source_url, license, author, colors,
    file_created_at_unix_ms, file_modified_at_unix_ms";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub id: AssetId,
    pub display_name: String,
    pub original_file_name: String,
    pub stored_path: PathBuf,
    pub format: AssetFormat,
    pub dimensions: Option<Dimensions>,
    pub byte_size: u64,
    pub content_hash: String,
    pub is_animated: bool,
    pub embedded_sizes: Vec<Dimensions>,
    pub added_at_unix_ms: i64,
    pub file_created_at_unix_ms: Option<i64>,
    pub file_modified_at_unix_ms: Option<i64>,
    pub trashed_at_unix_ms: Option<i64>,
    pub is_favorite: bool,
    pub note: String,
    pub source_url: String,
    pub license: String,
    pub author: String,
    pub colors: Vec<DominantColor>,
}

impl Library {
    pub fn asset(&self, id: AssetId) -> Result<Option<Asset>, LibraryError> {
        Ok(self
            .connection
            .query_row(
                &format!("SELECT {ASSET_COLUMNS} FROM assets WHERE id = ?1"),
                [id],
                asset_from_row,
            )
            .optional()?)
    }

    pub(super) fn asset_rows(&self) -> Result<AssetRows, LibraryError> {
        let (visible, trashed): (i64, i64) = self.connection.query_row(
            "SELECT count(CASE WHEN trashed_at_unix_ms IS NULL THEN 1 END),
                    count(CASE WHEN trashed_at_unix_ms IS NOT NULL THEN 1 END)
             FROM assets",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(AssetRows {
            visible: usize::try_from(visible).unwrap_or(0),
            trashed: usize::try_from(trashed).unwrap_or(0),
        })
    }

    pub fn assets_among(
        &self,
        assets: &[AssetId],
    ) -> Result<HashMap<AssetId, Asset>, LibraryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {ASSET_COLUMNS} FROM assets WHERE id IN (SELECT value FROM json_each(?1))"
        ))?;
        let mut found = HashMap::new();
        for batch in id_batches(assets) {
            for asset in statement.query_map([ids_as_json(&batch)], asset_from_row)? {
                let asset = asset?;
                found.insert(asset.id, asset);
            }
        }
        Ok(found)
    }

    pub(super) fn assets_directly_in(
        &self,
        collection: CollectionId,
    ) -> Result<Vec<Asset>, LibraryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {ASSET_COLUMNS} FROM assets
             WHERE id IN (SELECT asset_id FROM asset_collections WHERE collection_id = ?1)
             AND trashed_at_unix_ms IS NULL
             ORDER BY added_at_unix_ms, id"
        ))?;
        Ok(statement
            .query_map([collection], asset_from_row)?
            .collect::<Result<_, _>>()?)
    }

    pub fn all_are_favorite(&self, assets: &[AssetId]) -> Result<bool, LibraryError> {
        let favorites: i64 = self.connection.query_row(
            "SELECT count(*) FROM assets
             WHERE is_favorite = 1 AND id IN (SELECT value FROM json_each(?1))",
            [ids_as_json(assets)],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(favorites).is_ok_and(|favorites| favorites == distinct_count(assets)))
    }

    pub fn visible_assets(&self) -> Result<Vec<Asset>, LibraryError> {
        self.visible_assets_in(AssetView::All)
    }

    pub fn visible_assets_in(&self, view: AssetView) -> Result<Vec<Asset>, LibraryError> {
        match view {
            AssetView::Smart(id) => self.smart_collection_assets(id),
            AssetView::All | AssetView::Trash => Ok(self.cached_assets(view)?.as_ref().clone()),
            _ => self.load_assets(view),
        }
    }

    pub(super) fn shared_assets(&self, view: AssetView) -> Result<Arc<Vec<Asset>>, LibraryError> {
        match view {
            AssetView::All | AssetView::Trash => self.cached_assets(view),
            _ => Ok(Arc::new(self.visible_assets_in(view)?)),
        }
    }

    fn cached_assets(&self, view: AssetView) -> Result<Arc<Vec<Asset>>, LibraryError> {
        if !self.connection.is_autocommit() {
            return Ok(Arc::new(self.load_assets(view)?));
        }
        let stamp = self.connection.total_changes();
        let known = {
            let cache = self.query_cache.lock(stamp);
            if matches!(view, AssetView::Trash) {
                cache.trash.clone()
            } else {
                cache.all.clone()
            }
        };
        if let Some(known) = known {
            return Ok(known);
        }
        let loaded = Arc::new(self.load_assets(view)?);
        let mut cache = self.query_cache.lock(stamp);
        if matches!(view, AssetView::Trash) {
            cache.trash = Some(loaded.clone());
        } else {
            cache.all = Some(loaded.clone());
        }
        Ok(loaded)
    }

    pub(super) fn load_assets(&self, view: AssetView) -> Result<Vec<Asset>, LibraryError> {
        let filter = view::filter(view);
        let clause = filter.clause();
        let mut statement = self.connection.prepare(&format!(
            "{SUBTREE} SELECT {ASSET_COLUMNS} FROM assets
             WHERE {clause}
             ORDER BY added_at_unix_ms DESC, id DESC"
        ))?;
        let assets = statement
            .query_map([filter.parameter], asset_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(assets)
    }

    pub fn view_contains(&self, view: AssetView, asset: AssetId) -> Result<bool, LibraryError> {
        if let AssetView::Smart(id) = view {
            return Ok(self
                .smart_collection_assets(id)?
                .iter()
                .any(|candidate| candidate.id == asset));
        }
        let filter = view::filter(view);
        let clause = filter.clause();
        Ok(self
            .connection
            .query_row(
                &format!("{SUBTREE} SELECT 1 FROM assets WHERE id = ?2 AND {clause}"),
                params![filter.parameter, asset],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn assets_outside_view(
        &self,
        view: AssetView,
        assets: &[AssetId],
    ) -> Result<Vec<AssetId>, LibraryError> {
        let inside = self.ids_in_view(view)?;
        Ok(assets
            .iter()
            .copied()
            .filter(|asset| !inside.contains(asset))
            .collect())
    }

    pub fn ids_in_view(&self, view: AssetView) -> Result<HashSet<AssetId>, LibraryError> {
        if let AssetView::Smart(id) = view {
            return Ok(self
                .smart_collection_assets(id)?
                .into_iter()
                .map(|asset| asset.id)
                .collect());
        }
        let filter = view::filter(view);
        let clause = filter.clause();
        let mut statement = self
            .connection
            .prepare(&format!("{SUBTREE} SELECT id FROM assets WHERE {clause}"))?;
        let ids = statement
            .query_map([filter.parameter], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn original_of(&self, asset: &Asset) -> Result<OriginalFile, LibraryError> {
        OriginalFile::new(&self.root, asset.id, &asset.stored_path)
    }

    #[must_use]
    pub fn animation_timing(&self, asset: &Asset) -> Option<AnimationTiming> {
        if !asset.is_animated {
            return None;
        }
        let original = self.original_of(asset).ok()?;
        original.check().ok()?;
        media::animation_timing(original.path(), asset.format)
    }

    #[must_use]
    pub fn page_count_file(&self, asset: &Asset) -> Option<PathBuf> {
        if !matches!(asset.format, AssetFormat::Pdf | AssetFormat::Ai) {
            return None;
        }
        let original = self.original_of(asset).ok()?;
        original.check().ok()?;
        Some(original.path().to_path_buf())
    }

    #[must_use]
    pub fn page_count(&self, asset: &Asset) -> Option<u32> {
        media::page_count(&self.page_count_file(asset)?)
    }

    pub fn thumbnail_file(&self, id: AssetId, pixels: u32) -> PathBuf {
        layout::thumbnail_path(&self.root, id, pixels)
    }

    pub fn drawn_thumbnail_file(
        &self,
        id: AssetId,
        pixels: u32,
        render: &super::AnnotationRender,
    ) -> PathBuf {
        layout::drawn_thumbnail_path(&self.root, id, pixels, &render.key)
    }

    pub fn asset_ids_for_thumbnails(&self) -> Result<Vec<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT id FROM assets WHERE trashed_at_unix_ms IS NULL
             ORDER BY added_at_unix_ms DESC, id DESC",
        )?;
        let ids = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn assets_awaiting_colors(&self, limit: usize) -> Result<Vec<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT id FROM assets WHERE colors IS NULL
             ORDER BY added_at_unix_ms DESC, id DESC LIMIT ?1",
        )?;
        let ids = statement
            .query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn record_colors_batch(
        &mut self,
        batch: &[(AssetId, Vec<DominantColor>)],
    ) -> Result<(), LibraryError> {
        let outside_transaction = self.connection.is_autocommit();
        let before = self.connection.total_changes();
        let transaction = self.connection.transaction()?;
        let mut changed = 0;
        {
            let mut statement =
                transaction.prepare_cached("UPDATE assets SET colors = ?2 WHERE id = ?1")?;
            for (id, colors) in batch {
                changed += statement.execute(params![id, media::dominant_text(colors)])?;
            }
        }
        transaction.commit()?;
        if outside_transaction {
            let stored: Vec<(AssetId, Vec<DominantColor>)> = batch
                .iter()
                .map(|(id, colors)| (*id, dominant_from_text(&media::dominant_text(colors))))
                .collect();
            self.query_cache.adopt_colors(
                before,
                self.connection.total_changes(),
                &stored,
                changed,
            );
        }
        Ok(())
    }

    pub fn assets_awaiting_visual_hash(&self, limit: usize) -> Result<Vec<AssetId>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT id FROM assets WHERE visual_hash IS NULL
             ORDER BY added_at_unix_ms DESC, id DESC LIMIT ?1",
        )?;
        let ids = statement
            .query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn count_awaiting_visual_hash(&self) -> Result<u64, LibraryError> {
        Ok(self.connection.query_row(
            "SELECT COUNT(*) FROM assets
             WHERE visual_hash IS NULL AND trashed_at_unix_ms IS NULL",
            [],
            |row| row.get(0),
        )?)
    }

    pub fn analysis_backlog(&self) -> Result<(u64, u64), LibraryError> {
        self.known_backlog
            .or_count(self.connection.total_changes(), None, || {
                self.count_analysis_backlog()
            })
    }

    fn count_analysis_backlog(&self) -> Result<(u64, u64), LibraryError> {
        Ok(self.connection.query_row(
            "SELECT COUNT(CASE WHEN colors IS NULL OR visual_hash IS NULL THEN 1 END), COUNT(*)
             FROM assets WHERE trashed_at_unix_ms IS NULL",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    pub(super) fn keeping_queries_cached<T, E>(
        &mut self,
        write: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let outside_transaction = self.connection.is_autocommit();
        let before = self.connection.total_changes();
        let written = write(self);
        if outside_transaction && written.is_ok() {
            self.query_cache
                .carry(before, self.connection.total_changes());
        }
        written
    }

    pub fn record_visual_details_batch(
        &mut self,
        batch: &[(AssetId, Option<VisualDetail>)],
    ) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| library.store_visual_details(batch))
    }

    fn store_visual_details(
        &mut self,
        batch: &[(AssetId, Option<VisualDetail>)],
    ) -> Result<(), LibraryError> {
        let transaction = self.connection.transaction()?;
        {
            let mut statement = transaction.prepare_cached(
                "INSERT OR REPLACE INTO details.asset_details (asset_id, detail)
                 SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM main.assets WHERE id = ?1)",
            )?;
            for (id, detail) in batch {
                let bytes = detail
                    .as_ref()
                    .map_or_else(Vec::new, |detail| detail.as_bytes().to_vec());
                statement.execute(params![id, bytes])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn record_visual_analysis_batch(
        &mut self,
        batch: &[(AssetId, Option<VisualAnalysis>)],
    ) -> Result<(), LibraryError> {
        self.keeping_queries_cached(|library| library.store_visual_analysis(batch))
    }

    fn store_visual_analysis(
        &mut self,
        batch: &[(AssetId, Option<VisualAnalysis>)],
    ) -> Result<(), LibraryError> {
        let mut analyses: Vec<(&AssetId, Vec<u8>, Vec<u8>)> = Vec::with_capacity(batch.len());
        for (id, analysis) in batch {
            let (hash, detail): (Vec<u8>, Vec<u8>) = analysis.as_ref().map_or_else(
                || (Vec::new(), Vec::new()),
                |analysis| {
                    (
                        analysis.hash.to_bytes().to_vec(),
                        analysis.detail.as_bytes().to_vec(),
                    )
                },
            );
            analyses.push((id, hash, detail));
        }
        let transaction = self.connection.transaction()?;
        {
            let mut hashes =
                transaction.prepare_cached("UPDATE assets SET visual_hash = ?2 WHERE id = ?1")?;
            for (id, hash, _) in &analyses {
                hashes.execute(params![id, hash])?;
            }
        }
        transaction.commit()?;
        let transaction = self.connection.transaction()?;
        {
            let mut details = transaction.prepare_cached(
                "INSERT OR REPLACE INTO details.asset_details (asset_id, detail)
                 SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM main.assets WHERE id = ?1)",
            )?;
            for (id, _, detail) in &analyses {
                details.execute(params![id, detail])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn record_colors(
        &mut self,
        id: AssetId,
        colors: &[DominantColor],
    ) -> Result<(), LibraryError> {
        self.record_colors_batch(&[(id, colors.to_vec())])
    }
}

fn asset_from_row(row: &Row) -> rusqlite::Result<Asset> {
    let width: Option<u32> = row.get("width")?;
    let height: Option<u32> = row.get("height")?;
    Ok(Asset {
        id: row.get("id")?,
        display_name: row.get("display_name")?,
        original_file_name: row.get("original_file_name")?,
        stored_path: PathBuf::from(row.get::<_, String>("stored_path")?),
        format: row.get("format")?,
        dimensions: width
            .zip(height)
            .and_then(|(width, height)| Dimensions::new(width, height)),
        byte_size: row.get("byte_size")?,
        content_hash: row.get("content_hash")?,
        is_animated: row.get("is_animated")?,
        embedded_sizes: row.get::<_, EmbeddedSizes>("embedded_sizes")?.0,
        added_at_unix_ms: row.get("added_at_unix_ms")?,
        file_created_at_unix_ms: row.get("file_created_at_unix_ms")?,
        file_modified_at_unix_ms: row.get("file_modified_at_unix_ms")?,
        trashed_at_unix_ms: row.get("trashed_at_unix_ms")?,
        is_favorite: row.get("is_favorite")?,
        note: row.get("note")?,
        source_url: row.get("source_url")?,
        license: row.get("license")?,
        author: row.get("author")?,
        colors: row
            .get::<_, Option<String>>("colors")?
            .map(|text| dominant_from_text(&text))
            .unwrap_or_default(),
    })
}

pub(super) struct EmbeddedSizes(pub Vec<Dimensions>);

impl ToSql for EmbeddedSizes {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        let text = self
            .0
            .iter()
            .map(Dimensions::to_string)
            .collect::<Vec<_>>()
            .join(&EMBEDDED_SIZES_SEPARATOR.to_string());
        text.to_sql(target)
    }
}

impl FromSql for EmbeddedSizes {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        if text.is_empty() {
            return Ok(Self(Vec::new()));
        }
        text.split(EMBEDDED_SIZES_SEPARATOR)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map(Self)
            .map_err(|_| FromSqlError::InvalidType)
    }
}

impl ToSql for AssetFormat {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        self.code().to_sql(target)
    }
}

impl FromSql for AssetFormat {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Self::from_code(value.as_str()?).ok_or(FromSqlError::InvalidType)
    }
}

#[cfg(test)]
mod cache_tests {
    use std::path::Path;
    use std::sync::Arc;

    use rusqlite::Connection;

    use super::{AssetView, DominantColor, Library, LibraryError};
    use crate::library::{AssetCommand, AssetId, ImportOutcome, TagCommand};
    use crate::media::{AssetColor, Rgb};

    struct Fixture {
        _workspace: tempfile::TempDir,
        library: Library,
        assets: Vec<AssetId>,
    }

    fn fixture() -> Fixture {
        let workspace = tempfile::tempdir().expect("temporary directory");
        let mut library = Library::create(workspace.path(), "Essai").expect("library is created");
        let mut assets = Vec::new();
        for name in ["red-dot.png", "dark-circle.svg", "blue-photo.jpg"] {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name);
            match library.import_file(&source, None).expect("import succeeds") {
                ImportOutcome::Imported(id) => assets.push(id),
                outcome => panic!("unexpected outcome {outcome:?}"),
            }
        }
        library
            .apply_tag_command(&TagCommand::Add {
                assets: assets.clone(),
                name: "Brands/Logo".to_owned(),
            })
            .expect("assets are tagged");
        Fixture {
            _workspace: workspace,
            library,
            assets,
        }
    }

    fn warm(library: &Library) -> (Arc<Vec<super::Asset>>, Arc<Vec<super::Asset>>) {
        let all = library.shared_assets(AssetView::All).expect("listing");
        let trash = library.shared_assets(AssetView::Trash).expect("trash");
        library.tag_names_by_asset().expect("tag names");
        (all, trash)
    }

    fn still_cached(library: &Library, all: &Arc<Vec<super::Asset>>) -> bool {
        Arc::ptr_eq(
            &library.shared_assets(AssetView::All).expect("listing"),
            all,
        )
    }

    #[test]
    fn the_hash_the_details_and_both_in_a_row_keep_a_valid_cache() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        let (all, _) = warm(&fixture.library);
        let tags = fixture.library.tag_names_by_asset().expect("tag names");

        fixture
            .library
            .record_visual_analysis_batch(&[(id, None)])
            .expect("the analysis is recorded");
        assert!(still_cached(&fixture.library, &all));
        fixture
            .library
            .record_visual_details_batch(&[(id, None)])
            .expect("the details are recorded");
        assert!(still_cached(&fixture.library, &all));
        fixture
            .library
            .record_visual_analysis_batch(&[(id, None)])
            .expect("the analysis is recorded again");
        assert!(still_cached(&fixture.library, &all));
        assert!(Arc::ptr_eq(
            &fixture.library.tag_names_by_asset().expect("tag names"),
            &tags
        ));
    }

    #[test]
    fn a_cache_already_stale_before_the_write_is_not_revived() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        let (all, _) = warm(&fixture.library);
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetFavorite {
                assets: vec![id],
                favorite: true,
            })
            .expect("a favorite is set");

        fixture
            .library
            .record_visual_analysis_batch(&[(id, None)])
            .expect("the analysis is recorded");

        assert!(!still_cached(&fixture.library, &all));
        let shown = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert!(
            shown
                .iter()
                .any(|asset| asset.id == id && asset.is_favorite)
        );
    }

    #[test]
    fn a_write_that_fails_halfway_keeps_the_usual_invalidation_and_the_error() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        let (all, _) = warm(&fixture.library);
        let details = fixture
            .library
            .root
            .join(crate::library::CACHE_DIR_NAME)
            .join("visual-details.db");
        let outside = Connection::open(&details).expect("the details file opens");
        let definition: String = outside
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name = 'asset_details'",
                [],
                |row| row.get(0),
            )
            .expect("the details table exists");
        outside
            .execute_batch("DROP TABLE asset_details")
            .expect("the table is dropped");

        let result = fixture.library.record_visual_analysis_batch(&[(id, None)]);
        outside
            .execute_batch(&definition)
            .expect("the table is restored");

        assert!(matches!(result, Err(LibraryError::Database(_))));
        assert!(!still_cached(&fixture.library, &all));
    }

    #[test]
    fn nothing_is_carried_when_the_connection_was_inside_a_transaction() {
        let mut fixture = fixture();
        let (all, _) = warm(&fixture.library);
        fixture
            .library
            .connection
            .execute_batch("BEGIN")
            .expect("a transaction opens");

        let written = fixture.library.keeping_queries_cached(|library| {
            library
                .connection
                .execute("UPDATE assets SET note = 'changed'", [])?;
            Ok::<(), LibraryError>(())
        });
        fixture
            .library
            .connection
            .execute_batch("COMMIT")
            .expect("the transaction commits");

        assert!(written.is_ok());
        assert!(!still_cached(&fixture.library, &all));
    }

    #[test]
    fn a_library_without_a_warm_cache_is_unaffected() {
        let mut fixture = fixture();
        let id = fixture.assets[0];

        fixture
            .library
            .record_visual_details_batch(&[(id, None)])
            .expect("the details are recorded");

        let all = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert_eq!(all.len(), 3);
    }

    fn red() -> Vec<DominantColor> {
        vec![DominantColor {
            family: AssetColor::Red,
            average: Rgb::new(200, 20, 20),
        }]
    }

    fn blue() -> Vec<DominantColor> {
        vec![DominantColor {
            family: AssetColor::Blue,
            average: Rgb::new(10, 40, 220),
        }]
    }

    fn listing(library: &Library, view: AssetView) -> Vec<super::Asset> {
        library
            .shared_assets(view)
            .expect("listing")
            .as_ref()
            .clone()
    }

    fn fresh(library: &Library, view: AssetView) -> Vec<super::Asset> {
        library.load_assets(view).expect("fresh listing")
    }

    fn colours_of(assets: &[super::Asset], id: AssetId) -> Vec<DominantColor> {
        assets
            .iter()
            .find(|asset| asset.id == id)
            .map(|asset| asset.colors.clone())
            .expect("the asset is listed")
    }

    fn trash(fixture: &mut Fixture, id: AssetId) {
        fixture
            .library
            .apply_asset_command(&AssetCommand::SetTrashed {
                assets: vec![id],
                trashed: true,
            })
            .expect("trashed");
    }

    type Dependents = (
        Option<Arc<std::collections::HashMap<AssetId, Vec<String>>>>,
        usize,
        bool,
    );

    fn cached_dependents(library: &Library) -> Dependents {
        let cache = library.query_cache.lock(library.connection.total_changes());
        (
            cache.tags.clone(),
            cache.texts.len(),
            cache.tag_counts.is_some() && cache.collection_counts.is_some(),
        )
    }

    #[test]
    fn a_colour_write_patches_the_listing_and_keeps_what_does_not_depend_on_colours() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        warm(&fixture.library);
        fixture
            .library
            .find_assets_in(AssetView::All, &crate::library::AssetFilter::text("logo"))
            .expect("a search fills the texts");
        fixture.library.view_counts().expect("counts");
        let (tags, texts, counts) = cached_dependents(&fixture.library);
        assert!(texts > 0 && counts);

        fixture
            .library
            .record_colors_batch(&[(id, red())])
            .expect("colours are recorded");

        let shown = listing(&fixture.library, AssetView::All);
        assert_eq!(shown, fresh(&fixture.library, AssetView::All));
        assert_eq!(colours_of(&shown, id), red());
        let (kept_tags, kept_texts, kept_counts) = cached_dependents(&fixture.library);
        assert!(Arc::ptr_eq(&kept_tags.expect("tags"), &tags.expect("tags")));
        assert_eq!((kept_texts, kept_counts), (texts, counts));
    }

    #[test]
    fn active_and_trashed_items_are_both_patched_in_order_with_the_last_value_winning() {
        let mut fixture = fixture();
        let [first, second, third] = [fixture.assets[0], fixture.assets[1], fixture.assets[2]];
        trash(&mut fixture, second);
        warm(&fixture.library);
        let absent = AssetId::parse("00000000-0000-7000-8000-000000000999").expect("valid id");

        fixture
            .library
            .record_colors_batch(&[
                (first, red()),
                (second, red()),
                (first, blue()),
                (absent, red()),
                (third, Vec::new()),
            ])
            .expect("colours are recorded");

        for view in [AssetView::All, AssetView::Trash] {
            assert_eq!(
                listing(&fixture.library, view),
                fresh(&fixture.library, view)
            );
        }
        let active = listing(&fixture.library, AssetView::All);
        let trashed = listing(&fixture.library, AssetView::Trash);
        assert_eq!(colours_of(&active, first), blue());
        assert!(colours_of(&active, third).is_empty());
        assert_eq!(colours_of(&trashed, second), red());
        assert_eq!(
            active.iter().map(|asset| asset.id).collect::<Vec<_>>(),
            fresh(&fixture.library, AssetView::All)
                .iter()
                .map(|asset| asset.id)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn colour_filters_and_smart_collections_follow_a_patched_listing() {
        let mut fixture = fixture();
        let id = fixture.assets[1];
        let red_filter = crate::library::AssetFilter {
            colors: vec![AssetColor::Red],
            ..crate::library::AssetFilter::default()
        };
        let smart = fixture
            .library
            .create_smart_collection("Red things", &red_filter)
            .expect("smart collection");
        warm(&fixture.library);
        assert!(
            fixture
                .library
                .find_assets_in(AssetView::All, &red_filter)
                .expect("search")
                .is_empty()
        );

        fixture
            .library
            .record_colors_batch(&[(id, red())])
            .expect("colours are recorded");

        let found = fixture
            .library
            .find_assets_in(AssetView::All, &red_filter)
            .expect("search");
        assert_eq!(found.iter().map(|asset| asset.id).collect::<Vec<_>>(), [id]);
        assert_eq!(
            fixture
                .library
                .view_counts()
                .expect("counts")
                .of(AssetView::Smart(smart)),
            1
        );
        fixture
            .library
            .record_colors_batch(&[(id, blue())])
            .expect("colours are recorded");
        assert!(
            fixture
                .library
                .find_assets_in(AssetView::All, &red_filter)
                .expect("search")
                .is_empty()
        );
        assert_eq!(
            fixture
                .library
                .view_counts()
                .expect("counts")
                .of(AssetView::Smart(smart)),
            0
        );
    }

    #[test]
    fn an_absent_listing_stays_absent_and_the_present_one_is_patched() {
        let mut fixture = fixture();
        let [first, second] = [fixture.assets[0], fixture.assets[1]];
        trash(&mut fixture, second);
        fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");

        fixture
            .library
            .record_colors_batch(&[(first, red()), (second, red())])
            .expect("colours are recorded");

        {
            let cache = fixture
                .library
                .query_cache
                .lock(fixture.library.connection.total_changes());
            assert!(cache.all.is_some() && cache.trash.is_none());
        }
        assert_eq!(
            listing(&fixture.library, AssetView::All),
            fresh(&fixture.library, AssetView::All)
        );
        assert_eq!(
            listing(&fixture.library, AssetView::Trash),
            fresh(&fixture.library, AssetView::Trash)
        );
    }

    #[test]
    fn a_cache_that_was_never_filled_stays_unfilled() {
        let mut fixture = fixture();
        let id = fixture.assets[0];

        fixture
            .library
            .record_colors_batch(&[(id, red())])
            .expect("colours are recorded");

        let cache = fixture
            .library
            .query_cache
            .lock(fixture.library.connection.total_changes());
        assert!(cache.all.is_none() && cache.trash.is_none() && cache.tags.is_none());
    }

    #[test]
    fn an_adoption_that_does_not_add_up_is_refused_and_changes_nothing() {
        let fixture = fixture();
        let id = fixture.assets[0];
        warm(&fixture.library);
        let stamp = fixture.library.connection.total_changes();
        let known = listing(&fixture.library, AssetView::All);
        let batch = [(id, red())];
        let cache = &fixture.library.query_cache;

        assert!(!cache.adopt_colors(stamp + 1, stamp + 2, &batch, 1));
        assert!(!cache.adopt_colors(stamp, stamp + 2, &batch, 1));
        assert!(!cache.adopt_colors(stamp, stamp + 1, &batch, 2));
        assert!(!cache.adopt_colors(stamp, stamp, &batch, 0));
        assert_eq!(listing(&fixture.library, AssetView::All), known);

        assert!(cache.adopt_colors(stamp, stamp + 1, &batch, 1));
        assert_eq!(
            colours_of(
                &cache
                    .lock(stamp + 1)
                    .all
                    .as_ref()
                    .expect("listing")
                    .to_vec(),
                id
            ),
            red()
        );
    }

    #[test]
    fn a_batch_that_fails_halfway_leaves_a_listing_equal_to_the_database() {
        let mut fixture = fixture();
        let [first, second] = [fixture.assets[0], fixture.assets[1]];
        warm(&fixture.library);
        fixture
            .library
            .connection
            .execute_batch(&format!(
                "CREATE TEMP TRIGGER refuse_second BEFORE UPDATE ON assets
                 WHEN NEW.id = '{second}'
                 BEGIN SELECT RAISE(ABORT, 'refused'); END"
            ))
            .expect("the trigger is created");

        let failed = fixture
            .library
            .record_colors_batch(&[(first, red()), (second, red())]);

        assert!(matches!(failed, Err(LibraryError::Database(_))));
        let shown = listing(&fixture.library, AssetView::All);
        assert_eq!(shown, fresh(&fixture.library, AssetView::All));
        assert!(colours_of(&shown, first).is_empty());
        fixture
            .library
            .connection
            .execute_batch("DROP TRIGGER refuse_second")
            .expect("the trigger is dropped");
        fixture
            .library
            .record_colors_batch(&[(first, red()), (second, blue())])
            .expect("colours are recorded");
        let shown = listing(&fixture.library, AssetView::All);
        assert_eq!(shown, fresh(&fixture.library, AssetView::All));
        assert_eq!(colours_of(&shown, second), blue());
    }

    #[test]
    fn a_colour_write_inside_a_transaction_is_refused_and_adopts_nothing() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        warm(&fixture.library);
        fixture
            .library
            .connection
            .execute_batch("BEGIN")
            .expect("a transaction opens");

        let refused = fixture.library.record_colors_batch(&[(id, red())]);
        fixture
            .library
            .connection
            .execute_batch("ROLLBACK")
            .expect("the transaction is rolled back");

        assert!(refused.is_err());
        let shown = listing(&fixture.library, AssetView::All);
        assert_eq!(shown, fresh(&fixture.library, AssetView::All));
        assert!(colours_of(&shown, id).is_empty());
    }

    #[test]
    fn an_ordinary_write_after_a_colour_write_still_invalidates_the_listing() {
        let mut fixture = fixture();
        let id = fixture.assets[0];
        let (all, _) = warm(&fixture.library);
        fixture
            .library
            .record_colors_batch(&[(id, red())])
            .expect("colours are recorded");
        let patched = fixture
            .library
            .shared_assets(AssetView::All)
            .expect("listing");
        assert!(!Arc::ptr_eq(&patched, &all) || Arc::strong_count(&all) > 1);

        fixture
            .library
            .apply_asset_command(&AssetCommand::SetFavorite {
                assets: vec![id],
                favorite: true,
            })
            .expect("favorite");

        let shown = listing(&fixture.library, AssetView::All);
        assert_eq!(shown, fresh(&fixture.library, AssetView::All));
        assert!(
            shown
                .iter()
                .any(|asset| asset.id == id && asset.is_favorite)
        );
        assert_eq!(colours_of(&shown, id), red());
    }
}
