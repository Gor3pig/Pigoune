CREATE TEMP TABLE tag_heirs AS
SELECT slashed.id AS tag_id, (
    SELECT heir.id FROM tags AS heir
    WHERE heir.normalized_name = replace(slashed.normalized_name, '/', '-')
        OR (instr(heir.name, '/') > 0
            AND replace(heir.normalized_name, '/', '-') = replace(slashed.normalized_name, '/', '-'))
    ORDER BY instr(heir.name, '/') > 0, heir.id
    LIMIT 1
) AS heir_id
FROM tags AS slashed
WHERE instr(slashed.name, '/') > 0;

DELETE FROM tag_heirs WHERE heir_id = tag_id;

INSERT OR IGNORE INTO asset_tags (asset_id, tag_id)
SELECT asset_tags.asset_id, tag_heirs.heir_id
FROM asset_tags
JOIN tag_heirs ON tag_heirs.tag_id = asset_tags.tag_id;

DELETE FROM asset_tags WHERE tag_id IN (SELECT tag_id FROM tag_heirs);

DELETE FROM tags WHERE id IN (SELECT tag_id FROM tag_heirs);

DROP TABLE tag_heirs;

UPDATE tags SET name = replace(name, '/', '-'), normalized_name = replace(normalized_name, '/', '-')
WHERE instr(name, '/') > 0;

CREATE TABLE tags_v9 (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    parent_id TEXT REFERENCES tags_v9 (id) ON DELETE CASCADE
) STRICT;

INSERT INTO tags_v9 (id, name, normalized_name) SELECT id, name, normalized_name FROM tags;

CREATE TABLE asset_tags_v9 (
    asset_id TEXT NOT NULL REFERENCES assets (id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags_v9 (id) ON DELETE CASCADE,
    PRIMARY KEY (asset_id, tag_id)
) STRICT, WITHOUT ROWID;

INSERT INTO asset_tags_v9 (asset_id, tag_id) SELECT asset_id, tag_id FROM asset_tags;

DROP TABLE asset_tags;
DROP TABLE tags;

ALTER TABLE tags_v9 RENAME TO tags;
ALTER TABLE asset_tags_v9 RENAME TO asset_tags;

CREATE UNIQUE INDEX tags_by_parent_and_name ON tags (ifnull(parent_id, ''), normalized_name);
CREATE INDEX tags_by_parent ON tags (parent_id);
CREATE INDEX asset_tags_by_tag ON asset_tags (tag_id);
