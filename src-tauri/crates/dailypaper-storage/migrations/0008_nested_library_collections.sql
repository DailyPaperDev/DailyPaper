ALTER TABLE library_collections
    ADD COLUMN parent_id TEXT REFERENCES library_collections(id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS ix_library_collections_parent_id
    ON library_collections(parent_id);
