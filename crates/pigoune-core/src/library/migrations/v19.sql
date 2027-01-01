CREATE TABLE IF NOT EXISTS collection_orders (
    collection_id TEXT NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    asset_id TEXT NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (collection_id, asset_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS collection_orders_by_asset ON collection_orders (asset_id);
