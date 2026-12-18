mod core;
mod games;
mod media;
mod phase4;
mod phase5;

use super::*;
use serde_json::json;
use tempfile::{tempdir, TempDir};

async fn fixture() -> Result<(TempDir, Database)> {
    let dir = tempdir()?;
    let db = Database::open_local(dir.path().join("MyHub/myhub.db")).await?;
    Ok((dir, db))
}

async fn scalar(db: &Database, sql: &str) -> Result<i64> {
    let mut rows = db.conn.lock().await.query(sql, ()).await?;
    Ok(rows.next().await?.unwrap().get(0)?)
}

#[tokio::test]
async fn upgrade_from_v1_preserves_existing_media() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v1.db");
    {
        let conn = Builder::new_local(&path).build().await?.connect()?;
        conn.execute_batch(include_str!("migrations.sql")).await?;
        conn.execute_batch(
            "CREATE TABLE _migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
             INSERT INTO _migrations(version) VALUES (1);
             INSERT INTO media_items(id, kind, title, progress_current) VALUES ('a', 'book', 'Duna', 42);"
        ).await?;
    }
    let db = Database::open_local(path).await?;
    assert_eq!(db.health_info().await?.schema_version, 3);
    let items = db.list_media(Default::default()).await?;
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(
        (&*item.id, &*item.title, item.progress_current),
        ("a", "Duna", 42)
    );
    assert!(!item.rewatch);
    assert!(item.year.is_none() && item.watched_at.is_none() && item.external_url.is_none());
    Ok(())
}

#[tokio::test]
async fn reopening_preserves_data_and_applies_migration_once() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let path = db.path.clone();
    assert!(path.is_file());
    db.conn
        .lock()
        .await
        .execute("INSERT INTO tasks (id, title) VALUES ('1', 'Estudar')", ())
        .await?;
    drop(db);
    let db = Database::open_local(path.clone()).await?;
    assert_eq!(scalar(&db, "SELECT count(*) FROM _migrations").await?, 3);
    assert_eq!(db.search_fts("estudar", 5).await?.len(), 1);
    assert_eq!(
        serde_json::to_value(db.health_info().await?)?,
        json!({
            "ok": true, "appVersion": env!("CARGO_PKG_VERSION"), "schemaVersion": 3,
            "dbPath": path, "mode": "local"
        })
    );
    Ok(())
}

#[tokio::test]
async fn schema_and_connection_pragmas_are_ready() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert_eq!(db.health_info().await?.schema_version, 3);
    for name in [
        "_migrations",
        "tasks",
        "calendar_events",
        "media_items",
        "games",
        "spotify_tracks",
        "notes",
        "focus_sessions",
        "app_settings",
        "notification_log",
        "search_index",
    ] {
        let mut rows = db
            .conn
            .lock()
            .await
            .query(
                "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?",
                [name],
            )
            .await?;
        assert!(rows.next().await?.is_some(), "{name}");
    }
    assert_eq!(scalar(&db, "PRAGMA foreign_keys").await?, 1);
    assert_eq!(scalar(&db, "PRAGMA busy_timeout").await?, 5000);
    assert_eq!(
        scalar(&db, "SELECT journal_mode = 'wal' FROM pragma_journal_mode").await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn foreign_keys_reject_missing_tasks_and_preserve_linked_records() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(db
        .conn
        .lock()
        .await
        .execute(
            "INSERT INTO focus_sessions (id, task_id) VALUES ('f', 't')",
            ()
        )
        .await
        .is_err());
    db.conn
        .lock()
        .await
        .execute_batch(
            "
        INSERT INTO tasks (id, title) VALUES ('t', 'Estudar');
        INSERT INTO notes (id, content, promoted_task_id) VALUES ('n', 'Estudar', 't');
        INSERT INTO focus_sessions (id, task_id) VALUES ('f', 't');
        DELETE FROM tasks;
    ",
        )
        .await?;
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM notes WHERE promoted_task_id IS NULL"
        )
        .await?,
        1
    );
    assert_eq!(
        scalar(
            &db,
            "SELECT count(*) FROM focus_sessions WHERE task_id IS NULL"
        )
        .await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn tasks_index_title_action_and_subject_without_duplicates() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let id = uuid::Uuid::new_v4().to_string();
    db.conn
        .lock()
        .await
        .execute(
            "INSERT INTO tasks (id, title, next_action, subject)
        VALUES (?, 'Prova de Matemática', 'Abrir exercícios', 'Álgebra')",
            [id.as_str()],
        )
        .await?;
    let hits = db.search_fts("matematica exerc* alg", 5).await?;
    assert_eq!(hits.len(), 1);
    assert_eq!(
        serde_json::to_value(&hits[0])?,
        json!({
            "entityType": "task", "entityId": id, "title": "Prova de Matemática",
            "body": "Abrir exercícios", "subject": "Álgebra"
        })
    );
    db.conn
        .lock()
        .await
        .execute(
            "UPDATE tasks SET title = 'Prova de Física', next_action = NULL, subject = NULL",
            (),
        )
        .await?;
    for old in ["matematica", "abrir", "algebra"] {
        assert!(db.search_fts(old, 5).await?.is_empty());
    }
    assert_eq!(db.search_fts("prova", 5).await?.len(), 1);
    db.conn
        .lock()
        .await
        .execute("DELETE FROM tasks", ())
        .await?;
    assert!(db.search_fts("fisica", 5).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn notes_preserve_task_with_same_id() -> Result<()> {
    let (_dir, db) = fixture().await?;
    db.conn
        .lock()
        .await
        .execute_batch(
            "
        INSERT INTO tasks (id, title) VALUES ('1', 'Revisão');
        INSERT INTO notes (id, content) VALUES ('1', 'Revisão de Matemática');
    ",
        )
        .await?;
    assert_eq!(db.search_fts("matematica", 5).await?[0].entity_type, "note");
    db.conn
        .lock()
        .await
        .execute("UPDATE notes SET content = 'Revisão de português'", ())
        .await?;
    assert!(db.search_fts("matematica", 5).await?.is_empty());
    assert_eq!(db.search_fts("revisao", 5).await?.len(), 2);
    assert_eq!(db.search_fts("revisao", 1).await?.len(), 1);
    assert_eq!(db.search_fts("portugues", 5).await?.len(), 1);
    db.conn
        .lock()
        .await
        .execute("DELETE FROM notes", ())
        .await?;
    let remaining = db.search_fts("rev", 5).await?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].entity_type, "task");
    Ok(())
}

#[tokio::test]
async fn search_treats_user_input_as_literal_prefixes() -> Result<()> {
    let (_dir, db) = fixture().await?;
    db.conn
        .lock()
        .await
        .execute(
            "INSERT INTO notes (id, content) VALUES ('1', 'Reunião OR revisão')",
            (),
        )
        .await?;
    for text in [
        "",
        "*",
        "?!",
        ")",
        "AND OR NOT",
        "NEAR(foo, 3)",
        "title:^+a-b",
        "\0",
        "'; DROP TABLE notes;--",
        "\"",
    ] {
        db.search_fts(text, usize::MAX).await?;
    }
    assert_eq!(db.search_fts("  \"reuni* OR #rev!", 10).await?.len(), 1);
    assert!(db.search_fts("reuni", 0).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn settings_round_trip_and_update_json() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert_eq!(db.get_setting("focus").await?, None);
    db.set_setting("focus", &json!({"minutes": 25})).await?;
    assert_eq!(db.get_setting("focus").await?, Some(json!({"minutes": 25})));
    let focus = json!({"minutes": 45, "break": 10});
    db.set_setting("focus", &focus).await?;
    db.set_setting("notifications", &json!(true)).await?;
    assert_eq!(db.get_setting("focus").await?, Some(focus.clone()));
    assert_eq!(
        serde_json::to_value(db.list_settings().await?)?,
        json!({"focus": focus, "notifications": true})
    );
    Ok(())
}

#[tokio::test]
async fn settings_reject_credentials_including_nested_keys() -> Result<()> {
    let (_dir, db) = fixture().await?;
    for key in [
        "spotify.refreshToken",
        "google_client_secret",
        "turso-auth-token",
        "api_key",
    ] {
        assert!(db.set_setting(key, &json!("x")).await.is_err());
    }
    assert!(db
        .set_setting("accounts", &json!([{"access_token": "x"}]))
        .await
        .is_err());
    assert!(db.list_settings().await?.is_empty());
    Ok(())
}
