ALTER TABLE media_items ADD COLUMN year INTEGER;
ALTER TABLE media_items ADD COLUMN watched_at TEXT;
ALTER TABLE media_items ADD COLUMN rewatch INTEGER NOT NULL DEFAULT 0 CHECK (rewatch IN (0, 1));
ALTER TABLE media_items ADD COLUMN external_url TEXT;
