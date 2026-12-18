use super::*;
use crate::db::{
    games::{
        CreateGameInput, GameFilter, GameSource, SyncedGameEntry, UpdateGameInput, STEAM_ID,
        STEAM_LAST_SYNC, XBOX_GAMERTAG, XBOX_LAST_SYNC,
    },
    media::MediaStatus,
};
use chrono::{Duration, Utc};

#[tokio::test]
async fn upgrade_from_v2_adds_games_table_and_preserves_media() -> Result<()> {
    let dir = tempdir()?;
    let path = dir.path().join("v2.db");
    {
        let conn = Builder::new_local(&path).build().await?.connect()?;
        conn.execute_batch(include_str!("../migrations.sql"))
            .await?;
        conn.execute_batch(include_str!("../migrations_v2.sql"))
            .await?;
        conn.execute_batch(
            "CREATE TABLE _migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
             INSERT INTO _migrations(version) VALUES (1), (2);
             INSERT INTO media_items(id, kind, title, year) VALUES ('m1', 'movie', 'Cidade de Deus', 2002);",
        )
        .await?;
    }
    let db = Database::open_local(path).await?;
    assert_eq!(db.health_info().await?.schema_version, 3);
    assert_eq!(db.list_media(Default::default()).await?.len(), 1);
    assert!(db.list_games(Default::default()).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn game_crud_validation_and_get_now() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(db.get_game_now().await?.is_none());
    assert!(db
        .create_game(CreateGameInput {
            title: "   ".into(),
            platform: None,
            status: None,
            cover_url: None,
            external_url: None,
            playtime_minutes: None,
            rating: None,
            last_played_at: None,
        })
        .await
        .is_err());

    let hollow = db
        .create_game(CreateGameInput {
            title: " Hollow Knight ".into(),
            platform: Some("PC".into()),
            status: Some(MediaStatus::Active),
            cover_url: Some("https://example.com/hk.jpg".into()),
            external_url: None,
            playtime_minutes: Some(900),
            rating: Some(5.0),
            last_played_at: Some("2026-12-10T18:00:00-03:00".into()),
        })
        .await?;
    assert_eq!(hollow.title, "Hollow Knight");
    assert_eq!(hollow.source, GameSource::Manual);
    assert_eq!(hollow.playtime_minutes, 900);
    assert_eq!(db.get_game_now().await?.unwrap().id, hollow.id);

    let updated = db
        .update_game(
            &hollow.id,
            UpdateGameInput {
                title: None,
                status: Some(MediaStatus::Done),
                playtime_minutes: Some(1200),
                platform: Some(None),
                cover_url: None,
                external_url: None,
                rating: Some(None),
                last_played_at: None,
            },
        )
        .await?;
    assert_eq!(updated.status, MediaStatus::Done);
    assert!(updated.platform.is_none());
    assert!(updated.rating.is_none());
    assert_eq!(updated.playtime_minutes, 1200);

    db.delete_game(&hollow.id).await?;
    assert!(db.list_games(Default::default()).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn synced_games_upsert_preserves_manual_status_and_clears_by_source() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let recent_iso = timestamp(Utc::now() - Duration::days(2));
    let old_iso = timestamp(Utc::now() - Duration::days(45));

    let steam_summary = db
        .upsert_synced_games(
            GameSource::Steam,
            vec![
                SyncedGameEntry {
                    external_id: "1245620".into(),
                    title: "Elden Ring".into(),
                    platform: Some("Steam".into()),
                    cover_url: Some("https://example.com/er.jpg".into()),
                    external_url: Some("https://store.steampowered.com/app/1245620".into()),
                    playtime_minutes: 3200,
                    playtime_recent_minutes: 120,
                    achievements_unlocked: Some(25),
                    achievements_total: Some(42),
                    gamerscore_current: None,
                    gamerscore_total: None,
                    last_played_at: Some(recent_iso.clone()),
                },
                SyncedGameEntry {
                    external_id: "413150".into(),
                    title: "Stardew Valley".into(),
                    platform: Some("Steam".into()),
                    cover_url: None,
                    external_url: None,
                    playtime_minutes: 600,
                    playtime_recent_minutes: 0,
                    achievements_unlocked: None,
                    achievements_total: None,
                    gamerscore_current: None,
                    gamerscore_total: None,
                    last_played_at: Some(old_iso),
                },
            ],
            STEAM_LAST_SYNC,
            &[(STEAM_ID, Some(json!("76561198012345678")))],
        )
        .await?;
    assert_eq!(
        (
            steam_summary.fetched_count,
            steam_summary.inserted_count,
            steam_summary.updated_count
        ),
        (2, 2, 0)
    );

    let xbox_summary = db
        .upsert_synced_games(
            GameSource::Xbox,
            vec![SyncedGameEntry {
                external_id: "1452924331".into(),
                title: "Halo Infinite".into(),
                platform: Some("Xbox Series X|S".into()),
                cover_url: Some("https://example.com/halo.jpg".into()),
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(30),
                achievements_total: Some(120),
                gamerscore_current: Some(450),
                gamerscore_total: Some(1600),
                last_played_at: Some(recent_iso.clone()),
            }],
            XBOX_LAST_SYNC,
            &[(XBOX_GAMERTAG, Some(json!("JoaoXbox")))],
        )
        .await?;
    assert_eq!(xbox_summary.inserted_count, 1);

    let steam_games = db
        .list_games(GameFilter {
            source: Some(GameSource::Steam),
            status: None,
        })
        .await?;
    assert_eq!(steam_games.len(), 2);
    assert_eq!(steam_games[0].title, "Elden Ring");
    assert_eq!(steam_games[0].status, MediaStatus::Active);
    assert_eq!(steam_games[1].status, MediaStatus::Paused);

    // Usuário marca Elden Ring como Zerado com nota 5. Nova sincronização preserva ambos.
    db.update_game(
        &steam_games[0].id,
        UpdateGameInput {
            title: None,
            status: Some(MediaStatus::Done),
            playtime_minutes: None,
            platform: None,
            cover_url: None,
            external_url: None,
            rating: Some(Some(5.0)),
            last_played_at: None,
        },
    )
    .await?;

    let second = db
        .upsert_synced_games(
            GameSource::Steam,
            vec![SyncedGameEntry {
                external_id: "1245620".into(),
                title: "Elden Ring".into(),
                platform: Some("Steam".into()),
                cover_url: Some("https://example.com/er.jpg".into()),
                external_url: Some("https://store.steampowered.com/app/1245620".into()),
                playtime_minutes: 3400,
                playtime_recent_minutes: 200,
                achievements_unlocked: Some(30),
                achievements_total: Some(42),
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: Some(recent_iso),
            }],
            STEAM_LAST_SYNC,
            &[],
        )
        .await?;
    assert_eq!((second.inserted_count, second.updated_count), (0, 1));

    let refreshed = db
        .list_games(GameFilter {
            source: Some(GameSource::Steam),
            status: Some(MediaStatus::Done),
        })
        .await?;
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].playtime_minutes, 3400);
    assert_eq!(refreshed[0].achievements_unlocked, Some(30));
    assert_eq!(refreshed[0].rating, Some(5.0));

    // Desconectar Steam remove jogos e ajustes da Steam, mantendo Xbox intacto.
    db.clear_game_source(GameSource::Steam, "integrations.steam.")
        .await?;
    assert!(db
        .list_games(GameFilter {
            source: Some(GameSource::Steam),
            status: None,
        })
        .await?
        .is_empty());
    assert!(db.get_setting(STEAM_ID).await?.is_none());
    assert_eq!(
        db.list_games(GameFilter {
            source: Some(GameSource::Xbox),
            status: None,
        })
        .await?
        .len(),
        1
    );
    assert_eq!(
        db.setting_string(XBOX_GAMERTAG).await?.as_deref(),
        Some("JoaoXbox")
    );
    Ok(())
}
