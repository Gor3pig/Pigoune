use std::collections::HashMap;

use rusqlite::params;

use super::collection::{id_batches, ids_as_json};
use super::{AssetId, Library, LibraryError, TagId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetRelations {
    pub tags: Vec<Vec<String>>,
    pub collections: Vec<String>,
}

impl Library {
    pub fn relations_of(
        &self,
        assets: &[AssetId],
    ) -> Result<HashMap<AssetId, AssetRelations>, LibraryError> {
        let mut relations: HashMap<AssetId, AssetRelations> = assets
            .iter()
            .map(|asset| (*asset, AssetRelations::default()))
            .collect();
        let paths = self.tag_paths()?;
        for batch in id_batches(assets) {
            self.add_tags_to(&mut relations, &batch, &paths)?;
            self.add_collections_to(&mut relations, &batch)?;
        }
        for relation in relations.values_mut() {
            relation
                .tags
                .sort_by_cached_key(|path| path.join("\u{1f}").to_lowercase());
            relation
                .collections
                .sort_by_cached_key(|name| name.to_lowercase());
        }
        Ok(relations)
    }

    fn tag_paths(&self) -> Result<HashMap<TagId, Vec<String>>, LibraryError> {
        let tags = self.tags()?;
        let by_id: HashMap<TagId, (&str, Option<TagId>)> = tags
            .iter()
            .map(|tag| (tag.id, (tag.name.as_str(), tag.parent)))
            .collect();
        let mut paths = HashMap::with_capacity(tags.len());
        for tag in &tags {
            let mut path = vec![tag.name.clone()];
            let mut parent = tag.parent;
            while let Some((name, above)) = parent.and_then(|id| by_id.get(&id)) {
                path.push((*name).to_owned());
                parent = *above;
                if path.len() > by_id.len() {
                    break;
                }
            }
            path.reverse();
            paths.insert(tag.id, path);
        }
        Ok(paths)
    }

    fn add_tags_to(
        &self,
        relations: &mut HashMap<AssetId, AssetRelations>,
        batch: &[AssetId],
        paths: &HashMap<TagId, Vec<String>>,
    ) -> Result<(), LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT asset_id, tag_id FROM asset_tags
             WHERE asset_id IN (SELECT value FROM json_each(?1))",
        )?;
        let rows = statement.query_map(params![ids_as_json(batch)], |row| {
            Ok((row.get::<_, AssetId>(0)?, row.get::<_, TagId>(1)?))
        })?;
        for row in rows {
            let (asset, tag) = row?;
            if let (Some(relation), Some(path)) = (relations.get_mut(&asset), paths.get(&tag)) {
                relation.tags.push(path.clone());
            }
        }
        Ok(())
    }

    fn add_collections_to(
        &self,
        relations: &mut HashMap<AssetId, AssetRelations>,
        batch: &[AssetId],
    ) -> Result<(), LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT asset_collections.asset_id, collections.name FROM asset_collections
             JOIN collections ON collections.id = asset_collections.collection_id
             WHERE asset_collections.asset_id IN (SELECT value FROM json_each(?1))
                 AND collections.trashed_at_unix_ms IS NULL",
        )?;
        let rows = statement.query_map(params![ids_as_json(batch)], |row| {
            Ok((row.get::<_, AssetId>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (asset, name) = row?;
            if let Some(relation) = relations.get_mut(&asset) {
                relation.collections.push(name);
            }
        }
        Ok(())
    }
}
