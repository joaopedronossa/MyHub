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

#[tokio::test]
async fn deduplicates_steam_over_xbox_and_upgrades_http_covers() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let recent_iso = timestamp(Utc::now() - Duration::days(1));

    db.upsert_synced_games(
        GameSource::Steam,
        vec![
            SyncedGameEntry {
                external_id: "346900".into(),
                title: "AdVenture Capitalist".into(),
                platform: Some("Steam".into()),
                cover_url: Some(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/346900/library_600x900.jpg"
                        .into(),
                ),
                external_url: Some("https://store.steampowered.com/app/346900".into()),
                playtime_minutes: 475,
                playtime_recent_minutes: 30,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: Some(recent_iso.clone()),
            },
            SyncedGameEntry {
                external_id: "444090".into(),
                title: "Paladins".into(),
                platform: Some("Steam".into()),
                cover_url: Some(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/444090/library_600x900.jpg"
                        .into(),
                ),
                external_url: None,
                playtime_minutes: 872,
                playtime_recent_minutes: 0,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "2694490".into(),
                title: "Path of Exile 2".into(),
                platform: Some("Steam".into()),
                cover_url: Some(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/2694490/library_600x900.jpg"
                        .into(),
                ),
                external_url: None,
                playtime_minutes: 26,
                playtime_recent_minutes: 0,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: None,
            },
        ],
        STEAM_LAST_SYNC,
        &[],
    )
    .await?;

    db.upsert_synced_games(
        GameSource::Xbox,
        vec![
            SyncedGameEntry {
                external_id: "2136800832".into(),
                title: "AdVenture Capitalist!".into(),
                platform: Some("Xbox PC".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(0),
                achievements_total: Some(0),
                gamerscore_current: Some(0),
                gamerscore_total: Some(0),
                last_played_at: Some(recent_iso.clone()),
            },
            SyncedGameEntry {
                external_id: "1621625795".into(),
                title: "Paladins: Champions of the Realm".into(),
                platform: Some("Xbox PC".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(0),
                achievements_total: Some(0),
                gamerscore_current: Some(0),
                gamerscore_total: Some(0),
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "999001".into(),
                title: "Path of Exile".into(),
                platform: Some("Xbox PC".into()),
                cover_url: Some("http://store-images.s-microsoft.com/image/poe.jpg".into()),
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(0),
                achievements_total: Some(0),
                gamerscore_current: Some(0),
                gamerscore_total: Some(0),
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "1885819086".into(),
                title: "ARK: Survival Evolved".into(),
                platform: Some("Xbox PC".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(0),
                achievements_total: Some(0),
                gamerscore_current: Some(0),
                gamerscore_total: Some(0),
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "983730484".into(),
                title: "ARK: Survival Evolved".into(),
                platform: Some("Xbox One · Xbox Series X|S".into()),
                cover_url: Some("http://images-eds.xboxlive.com/image?url=ark".into()),
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(4),
                achievements_total: Some(32),
                gamerscore_current: Some(80),
                gamerscore_total: Some(1000),
                last_played_at: None,
            },
        ],
        XBOX_LAST_SYNC,
        &[],
    )
    .await?;

    let all = db.list_games(GameFilter::default()).await?;
    let titles: Vec<(&str, GameSource)> = all.iter().map(|g| (g.title.as_str(), g.source)).collect();
    // Steam tem 3 jogos; Xbox deve mostrar apenas Path of Exile (distinto de PoE 2) e o ARK real (não o fantasma).
    assert_eq!(all.len(), 5);
    assert!(titles.contains(&("AdVenture Capitalist", GameSource::Steam)));
    assert!(!titles.contains(&("AdVenture Capitalist!", GameSource::Xbox)));
    assert!(!titles.contains(&("Paladins: Champions of the Realm", GameSource::Xbox)));
    assert!(titles.contains(&("Path of Exile", GameSource::Xbox)));
    assert!(titles.contains(&("Path of Exile 2", GameSource::Steam)));
    let ark = all.iter().find(|g| g.title == "ARK: Survival Evolved").unwrap();
    assert_eq!(ark.external_id.as_deref(), Some("983730484"));
    assert_eq!(
        ark.cover_url.as_deref(),
        Some("https://images-eds-ssl.xboxlive.com/image?url=ark")
    );
    let poe = all.iter().find(|g| g.title == "Path of Exile").unwrap();
    assert_eq!(
        poe.cover_url.as_deref(),
        Some("https://store-images.s-microsoft.com/image/poe.jpg")
    );

    // Filtrando por Xbox também oculta jogos jogados na Steam.
    let xbox_only = db
        .list_games(GameFilter {
            source: Some(GameSource::Xbox),
            status: None,
        })
        .await?;
    assert_eq!(xbox_only.len(), 2);

    // Capa Steam resolvida (ex.: header.jpg) não é sobrescrita por library_600x900.jpg em nova sync.
    let adv_id = all
        .iter()
        .find(|g| g.title == "AdVenture Capitalist")
        .unwrap()
        .id
        .clone();
    db.set_game_cover(
        &adv_id,
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/346900/hash/header.jpg",
    )
    .await?;
    db.upsert_synced_games(
        GameSource::Steam,
        vec![SyncedGameEntry {
            external_id: "346900".into(),
            title: "AdVenture Capitalist".into(),
            platform: Some("Steam".into()),
            cover_url: Some(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/346900/library_600x900.jpg"
                    .into(),
            ),
            external_url: None,
            playtime_minutes: 490,
            playtime_recent_minutes: 45,
            achievements_unlocked: None,
            achievements_total: None,
            gamerscore_current: None,
            gamerscore_total: None,
            last_played_at: Some(recent_iso),
        }],
        STEAM_LAST_SYNC,
        &[],
    )
    .await?;
    let updated_adv = db
        .list_games(GameFilter {
            source: Some(GameSource::Steam),
            status: None,
        })
        .await?
        .into_iter()
        .find(|g| g.id == adv_id)
        .unwrap();
    assert_eq!(
        updated_adv.cover_url.as_deref(),
        Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/346900/hash/header.jpg")
    );
    Ok(())
}

#[tokio::test]
async fn filters_out_steam_games_up_to_ten_minutes_and_preserves_xbox_zero_playtime() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let recent_iso = timestamp(Utc::now() - Duration::days(1));

    // Insere jogos Steam com 10 min (deve ser ocultado e removido na sync), 11 min (mantido)
    // e um com 5 min marcado manualmente (ocultado na leitura e não suprime título igual do Xbox).
    db.upsert_synced_games(
        GameSource::Steam,
        vec![
            SyncedGameEntry {
                external_id: "100".into(),
                title: "Steam Dez Minutos".into(),
                platform: Some("Steam".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 10,
                playtime_recent_minutes: 10,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: Some(recent_iso.clone()),
            },
            SyncedGameEntry {
                external_id: "101".into(),
                title: "Steam Onze Minutos".into(),
                platform: Some("Steam".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 11,
                playtime_recent_minutes: 11,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: Some(recent_iso.clone()),
            },
            SyncedGameEntry {
                external_id: "102".into(),
                title: "Shared Title".into(),
                platform: Some("Steam".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 5,
                playtime_recent_minutes: 5,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: Some(recent_iso.clone()),
            },
        ],
        STEAM_LAST_SYNC,
        &[],
    )
    .await?;

    // Marca "Shared Title" da Steam como status_manual = 1.
    db.conn
        .lock()
        .await
        .execute(
            "UPDATE games SET status_manual = 1 WHERE source = 'steam' AND external_id = '102'",
            (),
        )
        .await?;

    db.upsert_synced_games(
        GameSource::Xbox,
        vec![
            SyncedGameEntry {
                external_id: "200".into(),
                title: "Xbox Sem Tempo".into(),
                platform: Some("Xbox Series X|S".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(5),
                achievements_total: Some(50),
                gamerscore_current: Some(100),
                gamerscore_total: Some(1000),
                last_played_at: Some(recent_iso.clone()),
            },
            SyncedGameEntry {
                external_id: "201".into(),
                title: "Shared Title".into(),
                platform: Some("Xbox Series X|S".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 0,
                playtime_recent_minutes: 0,
                achievements_unlocked: Some(1),
                achievements_total: Some(20),
                gamerscore_current: Some(15),
                gamerscore_total: Some(500),
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "202".into(),
                title: "Xbox Dez Minutos".into(),
                platform: Some("Xbox PC".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 10,
                playtime_recent_minutes: 0,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: None,
            },
            SyncedGameEntry {
                external_id: "203".into(),
                title: "Xbox Onze Minutos".into(),
                platform: Some("Xbox PC".into()),
                cover_url: None,
                external_url: None,
                playtime_minutes: 11,
                playtime_recent_minutes: 0,
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: None,
            },
        ],
        XBOX_LAST_SYNC,
        &[],
    )
    .await?;

    let manual = db
        .create_game(CreateGameInput {
            title: "Manual Backlog".into(),
            platform: Some("PC".into()),
            status: Some(MediaStatus::Queue),
            cover_url: None,
            external_url: None,
            playtime_minutes: Some(0),
            rating: None,
            last_played_at: None,
        })
        .await?;

    // Na leitura, Steam <= 10 já é ocultado imediatamente e não suprime o Xbox de mesmo título.
    let all = db.list_games(GameFilter::default()).await?;
    let titles: Vec<(&str, GameSource)> = all.iter().map(|g| (g.title.as_str(), g.source)).collect();
    assert!(!titles.contains(&("Steam Dez Minutos", GameSource::Steam)));
    assert!(!titles.contains(&("Shared Title", GameSource::Steam)));
    assert!(titles.contains(&("Steam Onze Minutos", GameSource::Steam)));
    assert!(titles.contains(&("Xbox Sem Tempo", GameSource::Xbox)));
    assert!(titles.contains(&("Shared Title", GameSource::Xbox)));
    assert!(!titles.contains(&("Xbox Dez Minutos", GameSource::Xbox)));
    assert!(titles.contains(&("Xbox Onze Minutos", GameSource::Xbox)));
    assert!(titles.contains(&(manual.title.as_str(), GameSource::Manual)));

    // get_game_now também ignora Steam <= 10 min.
    let now = db.get_game_now().await?.unwrap();
    assert_eq!(now.title, "Steam Onze Minutos");

    // Nova sync Steam remove registros automáticos com playtime_minutes <= 10 do SQLite,
    // preservando o registro com status_manual = 1 (embora continue oculto na leitura).
    db.upsert_synced_games(GameSource::Steam, vec![], STEAM_LAST_SYNC, &[])
        .await?;
    let mut rows = db
        .conn
        .lock()
        .await
        .query(
            "SELECT external_id FROM games WHERE source = 'steam' ORDER BY external_id",
            (),
        )
        .await?;
    let mut remaining_ids = Vec::new();
    while let Some(row) = rows.next().await? {
        remaining_ids.push(row.get::<String>(0)?);
    }
    assert_eq!(remaining_ids, vec!["101", "102"]);
    Ok(())
}
