use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, params};
use unicode_normalization::UnicodeNormalization;

use super::{
    AssetId, CollectionCommand, CollectionError, CollectionId, Library, LibraryError, clock,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: CollectionId,
    pub name: String,
    pub parent: Option<CollectionId>,
    pub position: i64,
    pub created_at_unix_ms: i64,
    pub look: CollectionLook,
    pub skip_duplicates: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionLook {
    pub icon: Option<String>,
    pub color: Option<String>,
}

const MAX_LOOK_KEY_CHARS: usize = 48;

impl CollectionLook {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        [&self.icon, &self.color]
            .into_iter()
            .flatten()
            .all(|key| is_look_key(key))
    }
}

fn is_look_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_LOOK_KEY_CHARS
        && key.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionPath {
    pub id: CollectionId,
    pub names: Vec<String>,
}

pub(super) const COLLECTION_COLUMNS: &str =
    "id, name, parent_id, position, created_at_unix_ms, icon, color, skip_duplicates";

impl Library {
    pub fn create_collection(
        &mut self,
        name: &str,
        parent: Option<CollectionId>,
    ) -> Result<CollectionId, CollectionError> {
        let collection = self.collection_to_create(name, parent)?;
        let id = collection.id;
        self.apply_collection_command(&CollectionCommand::Create { collection })?;
        Ok(id)
    }

    pub fn collection_to_create(
        &self,
        name: &str,
        parent: Option<CollectionId>,
    ) -> Result<Collection, LibraryError> {
        Ok(Collection {
            id: CollectionId::generate(),
            name: name.to_owned(),
            parent,
            position: next_position(&self.connection, parent)?,
            created_at_unix_ms: clock::now_unix_ms(),
            look: CollectionLook::default(),
            skip_duplicates: false,
        })
    }

    pub fn collection(&self, id: CollectionId) -> Result<Option<Collection>, LibraryError> {
        Ok(self
            .connection
            .query_row(
                &format!("SELECT {COLLECTION_COLUMNS} FROM collections WHERE id = ?1"),
                [id],
                collection_from_row,
            )
            .optional()?)
    }

    pub fn visible_collections(&self) -> Result<Vec<Collection>, LibraryError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {COLLECTION_COLUMNS} FROM collections
             WHERE trashed_at_unix_ms IS NULL
             ORDER BY position, created_at_unix_ms, id"
        ))?;
        let collections = statement
            .query_map([], collection_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(collections)
    }

    pub fn collections_of(&self, asset: AssetId) -> Result<Vec<CollectionId>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT asset_collections.collection_id FROM asset_collections
             JOIN collections ON collections.id = asset_collections.collection_id
             WHERE asset_collections.asset_id = ?1 AND collections.trashed_at_unix_ms IS NULL
             ORDER BY asset_collections.collection_id",
        )?;
        let ids = statement
            .query_map([asset], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    pub fn collections_held_by(
        &self,
        assets: &[AssetId],
    ) -> Result<HashMap<AssetId, Vec<CollectionId>>, LibraryError> {
        let mut statement = self.connection.prepare(
            "SELECT asset_collections.asset_id, asset_collections.collection_id
             FROM asset_collections
             JOIN collections ON collections.id = asset_collections.collection_id
             WHERE asset_collections.asset_id IN (SELECT value FROM json_each(?1))
                 AND collections.trashed_at_unix_ms IS NULL
             ORDER BY asset_collections.asset_id, asset_collections.collection_id",
        )?;
        let mut held: HashMap<AssetId, Vec<CollectionId>> = HashMap::new();
        for row in
            statement.query_map([ids_as_json(assets)], |row| Ok((row.get(0)?, row.get(1)?)))?
        {
            let (asset, collection) = row?;
            held.entry(asset).or_default().push(collection);
        }
        Ok(held)
    }

    pub fn all_in_collection(
        &self,
        assets: &[AssetId],
        collection: CollectionId,
    ) -> Result<bool, LibraryError> {
        let present: i64 = self.connection.query_row(
            "SELECT count(DISTINCT asset_collections.asset_id) FROM asset_collections
             JOIN collections ON collections.id = asset_collections.collection_id
             WHERE asset_collections.collection_id = ?2
                 AND collections.trashed_at_unix_ms IS NULL
                 AND asset_collections.asset_id IN (SELECT value FROM json_each(?1))",
            params![ids_as_json(assets), collection],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(present).is_ok_and(|present| present == distinct_count(assets)))
    }

    pub fn collection_paths(&self) -> Result<Vec<CollectionPath>, LibraryError> {
        let collections = self.visible_collections()?;
        let by_id: HashMap<CollectionId, &Collection> = collections
            .iter()
            .map(|collection| (collection.id, collection))
            .collect();
        let mut paths: Vec<CollectionPath> = collections
            .iter()
            .map(|collection| CollectionPath {
                id: collection.id,
                names: names_from_root(collection, &by_id),
            })
            .collect();
        paths.sort_by_cached_key(|path| {
            path.names
                .iter()
                .map(|name| comparable_name(name))
                .collect::<Vec<_>>()
        });
        Ok(paths)
    }
}

fn names_from_root(
    collection: &Collection,
    by_id: &HashMap<CollectionId, &Collection>,
) -> Vec<String> {
    let mut names = vec![collection.name.clone()];
    let mut parent = collection.parent;
    while let Some(ancestor) = parent.and_then(|id| by_id.get(&id)) {
        names.push(ancestor.name.clone());
        parent = ancestor.parent;
    }
    names.reverse();
    names
}

pub fn is_usable_collection(
    connection: &Connection,
    id: CollectionId,
) -> Result<bool, LibraryError> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM collections WHERE id = ?1 AND trashed_at_unix_ms IS NULL",
            [id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub fn insert_collection(
    connection: &Connection,
    name: &str,
    parent: Option<CollectionId>,
) -> Result<CollectionId, LibraryError> {
    let collection = Collection {
        id: CollectionId::generate(),
        name: name.to_owned(),
        parent,
        position: next_position(connection, parent)?,
        created_at_unix_ms: clock::now_unix_ms(),
        look: CollectionLook::default(),
        skip_duplicates: false,
    };
    insert(connection, &collection)?;
    Ok(collection.id)
}

pub fn insert(connection: &Connection, collection: &Collection) -> Result<(), LibraryError> {
    connection.execute(
        "INSERT INTO collections
             (id, parent_id, name, position, created_at_unix_ms, icon, color, skip_duplicates)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            collection.id,
            collection.parent,
            collection.name,
            collection.position,
            collection.created_at_unix_ms,
            collection.look.icon,
            collection.look.color,
            collection.skip_duplicates
        ],
    )?;
    Ok(())
}

pub fn next_position(
    connection: &Connection,
    parent: Option<CollectionId>,
) -> Result<i64, LibraryError> {
    Ok(connection.query_row(
        "SELECT coalesce(max(position) + 1, 0) FROM collections
         WHERE parent_id IS ?1 AND trashed_at_unix_ms IS NULL",
        [parent],
        |row| row.get(0),
    )?)
}

pub fn valid_name(name: &str) -> Result<&str, CollectionError> {
    let name = name.trim();
    if name.is_empty() {
        Err(CollectionError::InvalidName)
    } else {
        Ok(name)
    }
}

pub fn ensure_name_is_free(
    connection: &Connection,
    parent: Option<CollectionId>,
    name: &str,
    renamed: Option<CollectionId>,
) -> Result<(), CollectionError> {
    match find_child_named(connection, parent, name)? {
        Some(existing) if Some(existing) != renamed => {
            Err(CollectionError::NameTaken(name.to_owned()))
        }
        _ => Ok(()),
    }
}

pub(super) fn collection_from_row(row: &Row) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: row.get("id")?,
        name: row.get("name")?,
        parent: row.get("parent_id")?,
        position: row.get("position")?,
        created_at_unix_ms: row.get("created_at_unix_ms")?,
        look: CollectionLook {
            icon: row.get("icon")?,
            color: row.get("color")?,
        },
        skip_duplicates: row.get("skip_duplicates")?,
    })
}

pub fn find_child_named(
    connection: &Connection,
    parent: Option<CollectionId>,
    name: &str,
) -> Result<Option<CollectionId>, LibraryError> {
    let wanted = comparable_name(name);
    let mut statement = connection.prepare(
        "SELECT id, name FROM collections
         WHERE parent_id IS ?1 AND trashed_at_unix_ms IS NULL
         ORDER BY created_at_unix_ms, id",
    )?;
    let mut siblings = statement.query([parent])?;
    while let Some(row) = siblings.next()? {
        let sibling_name: String = row.get(1)?;
        if comparable_name(&sibling_name) == wanted {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

#[must_use]
pub fn is_the_same_collection_name(name: &str, other: &str) -> bool {
    comparable_name(name) == comparable_name(other)
}

pub fn comparable_name(name: &str) -> String {
    name.trim().nfc().collect::<String>().to_lowercase()
}

pub(super) fn ids_as_json(assets: &[AssetId]) -> String {
    let quoted: Vec<String> = assets.iter().map(|asset| format!("\"{asset}\"")).collect();
    format!("[{}]", quoted.join(","))
}

const IDS_PER_QUERY: usize = 500;

pub(super) fn id_batches(assets: &[AssetId]) -> Vec<Vec<AssetId>> {
    let mut seen = HashSet::new();
    let distinct: Vec<AssetId> = assets
        .iter()
        .copied()
        .filter(|asset| seen.insert(*asset))
        .collect();
    distinct
        .chunks(IDS_PER_QUERY)
        .map(<[AssetId]>::to_vec)
        .collect()
}

pub(super) fn distinct_count(assets: &[AssetId]) -> usize {
    assets.iter().collect::<HashSet<_>>().len()
}
