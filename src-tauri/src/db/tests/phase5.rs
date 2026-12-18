use super::*;
use crate::{
    db::{
        backup::BackupImportMode::{Merge, Replace},
        turso::validate_turso_url,
    },
    integrations::secrets::{MemorySecretStore, SecretStore, TURSO_AUTH_TOKEN},
};

const SEED: &str = r#"
INSERT INTO tasks(id,title,next_action,subject) VALUES ('t','Revisão','Abrir slides','Física');
INSERT INTO calendar_events(id,external_id,source,calendar_id,title,start_at,end_at,all_day)
    VALUES ('c','ext','google','primary','Evento','2026-12-01T10:00:00Z','2026-12-01T11:00:00Z',1);
INSERT INTO media_items(id,kind,title,external_id,source,year,rewatch,rating,external_url)
    VALUES ('m','movie','Filme','film','letterboxd',2025,1,4.5,'https://example.org/film');
INSERT INTO games(id,source,external_id,title,status_manual,playtime_minutes)
    VALUES ('g','steam','game','Jogo',1,55);
INSERT INTO spotify_tracks(played_at,track_id,title,artist,duration_ms)
    VALUES ('2026-11-01T10:00:00Z','track','Música','Artista',123);
INSERT INTO notes(id,content,tags_json,pinned,promoted_task_id) VALUES ('n','Revisão amanhã','["teste"]',1,'t');
INSERT INTO focus_sessions(id,task_id,planned_min,actual_min,completed) VALUES ('s','t',25,25,1);
INSERT INTO app_settings(key,value_json) VALUES ('focus','{"minutes":25}'),
    ('integrations.google.syncToken','"privado"'), ('integrations.turso.url','"libsql://privado.example"'),
    ('integrations.turso.lastSyncedAt','"privado"'),('nested','[{"apiKey":"privado"}]'),('some.password','"privado"');
"#;

async fn payload(db: &Database) -> Result<Value> {
    let mut json: Value = serde_json::from_str(&db.export_backup_json().await?.json)?;
    json.as_object_mut().unwrap().remove("exportedAt");
    Ok(json)
}

#[tokio::test]
async fn complete_backup_round_trip_with_links_and_fts() -> Result<()> {
    let (_dir, source) = fixture().await?;
    source.conn.lock().await.execute_batch(SEED).await?;
    let export = source.export_backup_json().await?;
    assert!(export.suggested_filename.starts_with("myhub-backup-"));
    assert!(!export.json.contains("privado"));
    assert_eq!(
        serde_json::to_value(&export.counts)?,
        json!({
            "tasks":1,"calendarEvents":1,"mediaItems":1,"games":1,"spotifyTracks":1,
            "notes":1,"focusSessions":1,"settings":1
        })
    );
    for mode in [Merge, Replace] {
        let (_dir, db) = fixture().await?;
        db.conn.lock().await.execute_batch(
            r#"INSERT INTO app_settings(key,value_json) VALUES ('integrations.google.syncToken','"local"');
               INSERT INTO tasks(id,title) VALUES ('other','Manter');
               INSERT INTO search_index(entity_type,entity_id,title) VALUES
                   ('task','other','Manter'),('task','orphan','Fantasma');"#).await?;
        db.set_setting("local", &json!(true)).await?;
        for _ in 0..2 {
            let summary = db.import_backup_json(&export.json, mode).await?;
            assert_eq!(
                serde_json::to_value(summary.counts)?,
                serde_json::to_value(&export.counts)?
            );
            assert!(db.search_fts("fantasma", 10).await?.is_empty());
            assert_eq!(db.search_fts("revisao", 10).await?.len(), 2);
            assert_eq!(
                db.search_fts("manter", 10).await?.len(),
                usize::from(mode == Merge)
            );
            assert_eq!(db.get_setting("local").await?.is_some(), mode == Merge);
            assert_eq!(
                db.setting_string(calendar::SYNC_TOKEN).await?.as_deref(),
                Some("local")
            );
        }
        db.conn
            .lock()
            .await
            .execute_batch(
                "DELETE FROM tasks WHERE id='other'; DELETE FROM app_settings WHERE key='local';",
            )
            .await?;
        assert_eq!(payload(&db).await?, payload(&source).await?);
        assert_eq!(scalar(&db,"SELECT count(*) FROM notes JOIN focus_sessions ON promoted_task_id=task_id WHERE task_id='t'").await?,1);
    }
    Ok(())
}

#[tokio::test]
async fn merge_preserves_local_ids_on_provider_conflicts() -> Result<()> {
    let (_dir, db) = fixture().await?;
    db.conn.lock().await.execute_batch(SEED).await?;
    let backup = db.export_backup_json().await?;
    db.conn
        .lock()
        .await
        .execute_batch(
            "UPDATE calendar_events SET id='cc',title='old'; UPDATE games SET id='gg',title='old';
         UPDATE media_items SET id='mm',title='old'; UPDATE tasks SET title='antiga';",
        )
        .await?;
    db.import_backup_json(&backup.json, Merge).await?;
    for (table, id) in [
        ("games", "gg"),
        ("calendar_events", "cc"),
        ("media_items", "mm"),
    ] {
        assert_eq!(
            scalar(&db, &format!("SELECT count(*) FROM {table}")).await?,
            1
        );
        assert_eq!(
            scalar(
                &db,
                &format!("SELECT count(*) FROM {table} WHERE id='{id}' AND title!='old'")
            )
            .await?,
            1
        );
    }
    assert!(db.search_fts("antiga", 5).await?.is_empty());
    assert_eq!(db.search_fts("revisao", 5).await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn malformed_private_and_orphaned_backups_leave_no_partial_changes() -> Result<()> {
    let (_dir, db) = fixture().await?;
    db.conn.lock().await.execute_batch(SEED).await?;
    let original = payload(&db).await?;
    let json: Value = serde_json::from_str(&db.export_backup_json().await?.json)?;
    let mut bad = vec!["{".into(), " ".repeat(25 * 1024 * 1024 + 1)];
    for (field, value) in [
        ("formatVersion", json!(2)),
        ("schemaVersion", json!(42)),
        (
            "settings",
            json!({"integrations.turso.url":"https://unexpected.example"}),
        ),
        ("settings", json!({"integrations.google.syncToken":"x"})),
        ("settings", json!({"nested":[{"accessToken":"x"}]})),
        ("settings", json!({"nested":[{"syncCursor":"x"}]})),
        ("settings", json!({"nested":{"integrations.turso.url":"x"}})),
        (
            "settings",
            json!({"notifications.config":{"eventLeadMin":0}}),
        ),
    ] {
        let mut corrupted = json.clone();
        corrupted[field] = value;
        bad.push(corrupted.to_string());
    }
    let mut orphan = json.clone();
    orphan["tasks"][0]["title"] = json!("Alterada");
    orphan["focusSessions"][0]["taskId"] = json!("missing");
    bad.push(orphan.to_string());
    for mode in [Replace, Merge] {
        for text in &bad {
            assert!(db.import_backup_json(text, mode).await.is_err());
            assert_eq!(payload(&db).await?, original);
            assert_eq!(db.search_fts("revisao", 5).await?.len(), 2);
            assert!(db.search_fts("alterada", 5).await?.is_empty());
        }
    }
    Ok(())
}

#[test]
fn turso_url_requires_a_clean_tls_origin() {
    for url in [
        "libsql://my-hub.turso.io",
        "https://my-hub.turso.io",
        "https://localhost:8443",
    ] {
        assert_eq!(validate_turso_url(url).unwrap(), url);
    }
    for url in [
        "",
        "http://example.org",
        "https://",
        "https:///fake",
        "https://bad host",
        "libsql://a..b",
        "libsql://me:pass@host",
        "https://@host",
        "https://a/b",
        "https://a?authToken=x",
        "libsql://a#key",
        "libsql://a\n",
        "https://host:bad",
        "https://host\\@elsewhere",
    ] {
        assert!(validate_turso_url(url).is_err(), "{url}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn offline_startup_failed_connect_and_disconnect_preserve_data() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let secrets = MemorySecretStore::default();
    for key in [
        "integrations.turso.url",
        "integrations.turso.lastSyncedAt",
        "integrations.turso.any",
        TURSO_AUTH_TOKEN,
    ] {
        assert!(db.set_setting(key, &json!("x")).await.is_err());
    }
    db.conn.lock().await.execute_batch(SEED).await?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let url = format!("https://{}", listener.local_addr()?);
    drop(listener);
    backup::write_setting(
        &*db.conn.lock().await,
        "integrations.turso.url",
        &json!(url),
    )
    .await?;
    secrets.set(TURSO_AUTH_TOKEN, "original-test-secret")?;
    let before = payload(&db).await?;
    let path = db.path.clone();
    drop(db);
    let db = Database::open_startup(path, &secrets).await?;
    let status = db.turso_status(&secrets).await?;
    assert!(status.configured && !status.connected);
    assert_eq!(status.mode, DatabaseMode::Local);
    assert!(db.turso_connect(&url, "  ", &secrets).await.is_err());
    assert!(db.turso_connect(&url, "new", &secrets).await.is_err());
    assert!(db.turso_sync(&secrets).await.is_err());
    assert_eq!(
        secrets.get(TURSO_AUTH_TOKEN)?.as_deref(),
        Some("original-test-secret")
    );
    assert!(!serde_json::to_string(&db.list_settings().await?)?.contains("original-test-secret"));
    db.turso_disconnect(&secrets).await?;
    assert!(secrets.get(TURSO_AUTH_TOKEN)?.is_none());
    let status = db.turso_status(&secrets).await?;
    assert!(
        !status.configured
            && !status.connected
            && status.url.is_none()
            && status.last_synced_at.is_none()
    );
    assert_eq!(db.health_info().await?.mode, DatabaseMode::Local);
    assert_eq!(payload(&db).await?, before);
    Ok(())
}
