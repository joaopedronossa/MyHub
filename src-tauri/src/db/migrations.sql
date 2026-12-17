-- Versão 1. Datas e horários em UTC (ISO 8601).
CREATE TABLE tasks (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    next_action TEXT,
    context TEXT NOT NULL DEFAULT 'pessoal' CHECK (context IN ('faculdade', 'trabalho', 'pessoal')),
    subject TEXT,
    kind TEXT NOT NULL DEFAULT 'tarefa' CHECK (kind IN ('tarefa', 'entrega', 'prova')),
    priority TEXT NOT NULL DEFAULT 'media' CHECK (priority IN ('alta', 'media', 'baixa')),
    status TEXT NOT NULL DEFAULT 'todo' CHECK (status IN ('todo', 'doing', 'done')),
    due_at TEXT,
    estimate_min INTEGER CHECK (estimate_min >= 0),
    focus_minutes_spent INTEGER NOT NULL DEFAULT 0 CHECK (focus_minutes_spent >= 0),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    completed_at TEXT
);
CREATE INDEX tasks_status_due ON tasks(status, due_at);
CREATE INDEX tasks_context_status ON tasks(context, status);

CREATE TABLE calendar_events (
    id TEXT PRIMARY KEY NOT NULL,
    external_id TEXT,
    source TEXT NOT NULL DEFAULT 'local' CHECK (source IN ('local', 'google')),
    calendar_id TEXT,
    title TEXT NOT NULL,
    description TEXT,
    start_at TEXT NOT NULL,
    end_at TEXT NOT NULL,
    all_day INTEGER NOT NULL DEFAULT 0 CHECK (all_day IN (0, 1)),
    color TEXT,
    synced_at TEXT,
    UNIQUE (source, calendar_id, external_id)
);
CREATE INDEX calendar_events_range ON calendar_events(start_at, end_at);

CREATE TABLE media_items (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('book', 'series', 'movie')),
    status TEXT NOT NULL DEFAULT 'queue' CHECK (status IN ('active', 'queue', 'done', 'paused')),
    title TEXT NOT NULL,
    creator TEXT,
    external_id TEXT,
    cover_url TEXT,
    progress_current INTEGER NOT NULL DEFAULT 0,
    progress_total INTEGER,
    season_current INTEGER,
    rating REAL,
    source TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual', 'letterboxd')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (source, kind, external_id)
);
CREATE INDEX media_items_recent ON media_items(kind, status, updated_at DESC);

CREATE TABLE spotify_tracks (
    played_at TEXT PRIMARY KEY NOT NULL,
    track_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT,
    cover_url TEXT,
    duration_ms INTEGER
);

CREATE TABLE notes (
    id TEXT PRIMARY KEY NOT NULL,
    content TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags_json)),
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    promoted_task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX notes_feed ON notes(archived, pinned DESC, created_at DESC);
CREATE INDEX notes_promoted ON notes(promoted_task_id);

CREATE TABLE focus_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
    planned_min INTEGER,
    actual_min INTEGER NOT NULL DEFAULT 0,
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ended_at TEXT,
    completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1))
);
CREATE INDEX focus_sessions_task ON focus_sessions(task_id, started_at DESC);

CREATE TABLE app_settings (
    key TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL CHECK (json_valid(value_json)),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE notification_log (
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    reminder_key TEXT NOT NULL,
    fired_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (entity_type, entity_id, reminder_key)
);

CREATE VIRTUAL TABLE search_index USING fts5(
    entity_type UNINDEXED, entity_id UNINDEXED, title, body, subject,
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER tasks_search_insert AFTER INSERT ON tasks BEGIN
    INSERT INTO search_index(entity_type, entity_id, title, body, subject)
    VALUES ('task', NEW.id, NEW.title, NEW.next_action, NEW.subject);
END;
CREATE TRIGGER tasks_search_update AFTER UPDATE OF id, title, next_action, subject ON tasks BEGIN
    DELETE FROM search_index WHERE entity_type = 'task' AND entity_id = OLD.id;
    INSERT INTO search_index(entity_type, entity_id, title, body, subject)
    VALUES ('task', NEW.id, NEW.title, NEW.next_action, NEW.subject);
END;
CREATE TRIGGER tasks_search_delete AFTER DELETE ON tasks BEGIN
    DELETE FROM search_index WHERE entity_type = 'task' AND entity_id = OLD.id;
END;

CREATE TRIGGER notes_search_insert AFTER INSERT ON notes BEGIN
    INSERT INTO search_index(entity_type, entity_id, body) VALUES ('note', NEW.id, NEW.content);
END;
CREATE TRIGGER notes_search_update AFTER UPDATE OF id, content ON notes BEGIN
    DELETE FROM search_index WHERE entity_type = 'note' AND entity_id = OLD.id;
    INSERT INTO search_index(entity_type, entity_id, body) VALUES ('note', NEW.id, NEW.content);
END;
CREATE TRIGGER notes_search_delete AFTER DELETE ON notes BEGIN
    DELETE FROM search_index WHERE entity_type = 'note' AND entity_id = OLD.id;
END;
