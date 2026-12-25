DROP INDEX IF EXISTS ix_library_collections_parent_id;

ALTER TABLE library_collections DROP COLUMN parent_id;
