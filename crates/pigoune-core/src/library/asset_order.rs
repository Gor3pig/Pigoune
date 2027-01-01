use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use super::collection::is_usable_collection;
use super::collection_command::CollectionCommand;
use super::view::AssetView;
use super::{AssetId, CollectionError, CollectionId, Library, LibraryError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    Before(AssetId),
    After(AssetId),
}

impl Library {
    pub fn hand_order(
        &self,
        collection: CollectionId,
    ) -> Result<Option<Vec<AssetId>>, LibraryError> {
        let is_active: Option<bool> = self
            .connection
            .query_row(
                "SELECT hand_ordered FROM collections WHERE id = ?1",
                [collection],
                |row| row.get(0),
            )
            .optional()?;
        if is_active != Some(true) {
            return Ok(None);
        }
        let mut order = stored_order(&self.connection, collection)?;
        let placed: HashSet<AssetId> = order.iter().copied().collect();
        let mut newcomers = self.ages_in(AssetView::Collection(collection))?;
        newcomers.retain(|(_, id)| !placed.contains(id));
        newcomers.sort_unstable();
        order.extend(newcomers.into_iter().map(|(_, id)| id));
        Ok(Some(order))
    }

    pub fn start_hand_order(
        &mut self,
        collection: CollectionId,
        shown: &[AssetId],
    ) -> Result<(), CollectionError> {
        let transaction = self.connection.transaction()?;
        ensure_is_usable(&transaction, collection)?;
        let stored: HashSet<AssetId> = stored_order(&transaction, collection)?
            .into_iter()
            .collect();
        let says_nothing = !shown.is_empty() && shown.iter().all(|id| !stored.contains(id));
        if stored.is_empty() || says_nothing {
            write_order(&transaction, collection, shown)?;
        }
        set_active(&transaction, collection, true)?;
        transaction.commit()?;
        Ok(())
    }

    pub fn stop_hand_order(&mut self, collection: CollectionId) -> Result<(), CollectionError> {
        set_active(&self.connection, collection, false)?;
        Ok(())
    }
}

#[must_use]
pub fn placed_beside(order: &[AssetId], moved: &[AssetId], place: Beside) -> Vec<AssetId> {
    let (Beside::Before(anchor) | Beside::After(anchor)) = place;
    let moving: HashSet<AssetId> = moved.iter().copied().collect();
    let Some(anchor_index) = order.iter().position(|id| *id == anchor) else {
        return order.to_vec();
    };
    let split = match place {
        Beside::Before(_) => anchor_index,
        Beside::After(_) => anchor_index + 1,
    };
    let staying = |ids: &[AssetId]| -> Vec<AssetId> {
        ids.iter()
            .copied()
            .filter(|id| !moving.contains(id))
            .collect()
    };
    let mut arranged = staying(&order[..split]);
    arranged.extend(order.iter().copied().filter(|id| moving.contains(id)));
    arranged.extend(staying(&order[split..]));
    arranged
}

pub(super) fn arrange(
    connection: &Connection,
    collection: CollectionId,
    order: &[AssetId],
) -> Result<CollectionCommand, CollectionError> {
    ensure_is_usable(connection, collection)?;
    let previous = stored_order(connection, collection)?;
    write_order(connection, collection, order)?;
    Ok(CollectionCommand::ArrangeAssets {
        collection,
        order: previous,
    })
}

fn ensure_is_usable(
    connection: &Connection,
    collection: CollectionId,
) -> Result<(), CollectionError> {
    if is_usable_collection(connection, collection)? {
        Ok(())
    } else {
        Err(CollectionError::NotFound(collection))
    }
}

fn set_active(
    connection: &Connection,
    collection: CollectionId,
    active: bool,
) -> Result<(), LibraryError> {
    connection.execute(
        "UPDATE collections SET hand_ordered = ?2 WHERE id = ?1",
        params![collection, active],
    )?;
    Ok(())
}

fn stored_order(
    connection: &Connection,
    collection: CollectionId,
) -> Result<Vec<AssetId>, LibraryError> {
    let mut statement = connection.prepare(
        "SELECT asset_id FROM collection_orders WHERE collection_id = ?1
         ORDER BY position, asset_id",
    )?;
    let order = statement
        .query_map([collection], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(order)
}

fn write_order(
    connection: &Connection,
    collection: CollectionId,
    order: &[AssetId],
) -> Result<(), LibraryError> {
    let mut present: HashMap<AssetId, i64> = connection
        .prepare("SELECT asset_id, position FROM collection_orders WHERE collection_id = ?1")?
        .query_map([collection], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut place = connection.prepare(
        "INSERT INTO collection_orders (collection_id, asset_id, position)
         SELECT ?1, id, ?3 FROM assets WHERE id = ?2
         ON CONFLICT (collection_id, asset_id) DO UPDATE SET position = excluded.position",
    )?;
    for (position, asset) in (0_i64..).zip(order) {
        if present.remove(asset) != Some(position) {
            place.execute(params![collection, asset, position])?;
        }
    }
    let mut forget = connection
        .prepare("DELETE FROM collection_orders WHERE collection_id = ?1 AND asset_id = ?2")?;
    for asset in present.keys() {
        forget.execute(params![collection, asset])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Beside, placed_beside};
    use crate::library::AssetId;

    fn ids(count: usize) -> Vec<AssetId> {
        (0..count).map(|_| AssetId::generate()).collect()
    }

    #[test]
    fn assets_are_placed_beside_another_in_the_order_they_had() {
        let ids = ids(5);
        let named = |order: Vec<AssetId>| -> Vec<usize> {
            order
                .iter()
                .filter_map(|id| ids.iter().position(|known| known == id))
                .collect()
        };
        let moved = [ids[3], ids[1]];
        let before = placed_beside(&ids, &moved, Beside::Before(ids[0]));
        assert_eq!(named(before), [1, 3, 0, 2, 4]);
        let after = placed_beside(&ids, &moved, Beside::After(ids[4]));
        assert_eq!(named(after), [0, 2, 4, 1, 3]);
        let on_itself = placed_beside(&ids, &moved, Beside::Before(ids[1]));
        assert_eq!(named(on_itself), [0, 1, 3, 2, 4]);
        let nowhere = placed_beside(&ids, &moved, Beside::After(AssetId::generate()));
        assert_eq!(named(nowhere), [0, 1, 2, 3, 4]);
    }
}
