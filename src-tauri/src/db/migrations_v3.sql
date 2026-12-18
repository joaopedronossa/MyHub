-- Versão 3. Biblioteca de jogos (Steam, Xbox e registro manual).
CREATE TABLE games (
    id TEXT PRIMARY KEY NOT NULL,
    source TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual', 'steam', 'xbox')),
    external_id TEXT,
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    platform TEXT,
    status TEXT NOT NULL DEFAULT 'queue' CHECK (status IN ('active', 'queue', 'paused', 'done')),
    status_manual INTEGER NOT NULL DEFAULT 0 CHECK (status_manual IN (0, 1)),
    cover_url TEXT,
    external_url TEXT,
    playtime_minutes INTEGER NOT NULL DEFAULT 0 CHECK (playtime_minutes >= 0),
    playtime_recent_minutes INTEGER NOT NULL DEFAULT 0 CHECK (playtime_recent_minutes >= 0),
    achievements_unlocked INTEGER CHECK (achievements_unlocked >= 0),
    achievements_total INTEGER CHECK (achievements_total >= 0),
    gamerscore_current INTEGER CHECK (gamerscore_current >= 0),
    gamerscore_total INTEGER CHECK (gamerscore_total >= 0),
    rating REAL CHECK (rating >= 0 AND rating <= 5),
    last_played_at TEXT,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (source, external_id)
);
CREATE INDEX games_listing ON games(status, last_played_at DESC, playtime_recent_minutes DESC, updated_at DESC);
