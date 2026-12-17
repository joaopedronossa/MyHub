use super::fixture;
use crate::{
    db::media::*,
    error::{AppError, Result},
    integrations::letterboxd::parse_letterboxd_rss,
};
use serde_json::{from_value, json, to_value};

#[tokio::test]
async fn media_crud_and_null_patches() -> Result<()> {
    let (_dir, db) = fixture().await?;
    for kind in ["book", "series", "movie"] {
        let input = json!({"kind":kind,"title":"  Teste ","creator":"Ana","externalId":"abc",
            "progressTotal":100,"seasonCurrent":2,"rating":4.5,"year":2000,"rewatch":true,
            "watchedAt":"2026-01-01T10:00:00-03:00","coverUrl":"https://example.org/a","externalUrl":"https://example.org"});
        let item = db.create_media(from_value(input.clone())?).await?;
        assert_eq!(item.title, "Teste");
        assert_eq!(item.watched_at.as_deref(), Some("2026-01-01T13:00:00.000Z"));
        assert_eq!(
            db.create_media(from_value(input)?)
                .await
                .unwrap_err()
                .to_string(),
            "Este item já está na sua biblioteca."
        );
        let edited = db
            .update_media(
                &item.id,
                from_value(json!({"title":"Novo","status":"paused"}))?,
            )
            .await?;
        assert_eq!(edited.rating, Some(4.5));
        assert_eq!(edited.title, "Novo");
        let cleared = db.update_media(&item.id, from_value(json!({
            "creator":null,"coverUrl":null,"progressTotal":null,"seasonCurrent":null,"rating":null,
            "year":null,"watchedAt":null,"externalUrl":null
        }))?).await?;
        let list = db
            .list_media(from_value(json!({"kind":kind,"status":"paused"}))?)
            .await?;
        assert_eq!(to_value(list)?, json!([cleared]));
        let value = to_value(cleared)?;
        for field in [
            "creator",
            "coverUrl",
            "progressTotal",
            "seasonCurrent",
            "rating",
            "year",
            "watchedAt",
            "externalUrl",
        ] {
            assert_eq!(value.get(field), Some(&serde_json::Value::Null));
        }
        assert_eq!(value["externalId"], "abc");
        assert_eq!(value["source"], "manual");
    }
    for item in db.list_media(Default::default()).await? {
        db.delete_media(&item.id).await?;
        assert!(db.delete_media(&item.id).await.is_err());
    }
    assert!(db.list_media(Default::default()).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn strict_types_and_validation_on_insert_and_patch() -> Result<()> {
    assert!(from_value::<MediaKind>(json!("Book")).is_err());
    assert!(from_value::<MediaStatus>(json!("open")).is_err());
    assert!(from_value::<MediaSource>(json!("tvmaze")).is_err());
    let (_dir, db) = fixture().await?;
    let base = json!({"kind":"book","title":"Livro"});
    let item = db.create_media(from_value(base.clone())?).await?;
    for fields in [
        json!({"title":"  "}),
        json!({"progressCurrent":-1}),
        json!({"progressTotal":0}),
        json!({"seasonCurrent":0}),
        json!({"rating":-0.5}),
        json!({"rating":5.1}),
        json!({"watchedAt":"ontem"}),
    ] {
        let mut input = base.clone();
        input
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        assert!(matches!(
            db.create_media(from_value(input)?).await,
            Err(AppError::Validation(_))
        ));
        assert!(matches!(
            db.update_media(&item.id, from_value(fields)?).await,
            Err(AppError::Validation(_))
        ));
    }
    assert_eq!(
        to_value(db.list_media(Default::default()).await?)?,
        json!([item])
    );
    Ok(())
}

#[tokio::test]
async fn progress_is_atomic_and_reversible() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let book = db
        .create_media(from_value(
            json!({"kind":"book","title":"Livro","progressTotal":17,"status":"active"}),
        )?)
        .await?;
    for (delta, pages, status) in [
        (10, 10, MediaStatus::Active),
        (25, 17, MediaStatus::Done),
        (-100, 0, MediaStatus::Active),
    ] {
        let item = db
            .advance_media_progress(&book.id, from_value(json!({"deltaPages":delta}))?)
            .await?;
        assert_eq!((item.progress_current, item.status), (pages, status));
    }
    let (a, b) = tokio::join!(
        db.advance_media_progress(&book.id, from_value(json!({"deltaPages":3}))?),
        db.advance_media_progress(&book.id, from_value(json!({"deltaPages":4}))?)
    );
    a?;
    b?;
    assert_eq!(db.get_media_now().await?.book.unwrap().progress_current, 7);
    let series = db
        .create_media(from_value(json!({"kind":"series","title":"Série"}))?)
        .await?;
    assert_eq!(
        (series.season_current, series.status),
        (Some(1), MediaStatus::Queue)
    );
    let episode = db
        .advance_media_progress(&series.id, from_value(json!({"deltaEpisodes":1}))?)
        .await?;
    assert_eq!(
        (episode.progress_current, episode.status),
        (1, MediaStatus::Active)
    );
    db.update_media(
        &series.id,
        from_value(json!({"status":"queue","progressCurrent":8}))?,
    )
    .await?;
    let season = db
        .advance_media_progress(&series.id, from_value(json!({"nextSeason":true}))?)
        .await?;
    assert_eq!(
        (
            season.season_current,
            season.progress_current,
            season.status
        ),
        (Some(2), 1, MediaStatus::Active)
    );
    assert!(db
        .advance_media_progress(
            &series.id,
            from_value(json!({"nextSeason":true,"deltaEpisodes":1}))?
        )
        .await
        .is_err());
    let back = db
        .advance_media_progress(&series.id, from_value(json!({"deltaEpisodes":-2}))?)
        .await?;
    assert_eq!(back.progress_current, 0);
    assert_eq!(back.season_current, Some(2));
    Ok(())
}

#[tokio::test]
async fn media_now_prefers_active_items_and_latest_completed_movie() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let empty = db.get_media_now().await?;
    assert!(empty.book.is_none() && empty.series.is_none() && empty.movie.is_none());
    db.create_media(from_value(json!({"kind":"movie","title":"Fila"}))?)
        .await?;
    assert_eq!(db.get_media_now().await?.movie.unwrap().title, "Fila");
    for kind in ["book", "series"] {
        for status in ["done", "paused", "queue", "active", "active"] {
            db.create_media(from_value(
                json!({"kind":kind,"title":status,"status":status}),
            )?)
            .await?;
        }
        let items = db.list_media(from_value(json!({"kind":kind}))?).await?;
        assert_eq!(
            items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            ["active", "active", "queue", "paused", "done"]
        );
        db.update_media(&items[0].id, from_value(json!({"title":kind}))?)
            .await?;
    }
    for (title, date) in [("Recente", "2026-02-01"), ("Antigo", "2026-01-01")] {
        db.create_media(from_value(json!({"kind":"movie","title":title,"watchedAt":format!("{date}T12:00:00Z"),"status":"done"}))?).await?;
    }
    let now = db.get_media_now().await?;
    assert_eq!(now.book.unwrap().title, "book");
    assert_eq!(now.series.unwrap().title, "series");
    assert_eq!(now.movie.unwrap().title, "Recente");
    let movies = db
        .list_media(from_value(json!({"kind":"movie","status":"done"}))?)
        .await?;
    assert_eq!(movies[0].title, "Recente");
    Ok(())
}

#[tokio::test]
async fn letterboxd_upserts_and_rolls_back_whole_feed_on_error() -> Result<()> {
    let (_dir, db) = fixture().await?;
    assert!(db.letterboxd_username().await.is_err());
    db.set_setting(USERNAME, &json!("ana_1")).await?;
    let entries = parse_letterboxd_rss(
        r#"<rss xmlns:letterboxd="https://letterboxd.com"><channel>
        <item><guid>1</guid><letterboxd:filmTitle>Um</letterboxd:filmTitle></item>
        <item><guid>2</guid><letterboxd:filmTitle>Dois</letterboxd:filmTitle></item>
    </channel></rss>"#,
    )?;
    db.conn
        .lock()
        .await
        .execute_batch(
            "CREATE TRIGGER reject_second BEFORE INSERT ON media_items
        WHEN NEW.external_id = '2' BEGIN SELECT RAISE(ABORT,'falha simulada'); END;",
        )
        .await?;
    assert!(db.upsert_letterboxd_movies(entries.clone()).await.is_err());
    let key = "integrations.letterboxd.lastSyncedAt";
    assert!(db.get_setting(key).await?.is_none());
    assert!(db.list_media(Default::default()).await?.is_empty());
    db.conn
        .lock()
        .await
        .execute_batch("DROP TRIGGER reject_second;")
        .await?;
    let first = db.upsert_letterboxd_movies(entries.clone()).await?;
    assert_eq!(first.username, "ana_1");
    assert_eq!(
        (
            first.fetched_count,
            first.inserted_count,
            first.updated_count
        ),
        (2, 2, 0)
    );
    let id = db.list_media(Default::default()).await?.pop().unwrap().id;
    let second = db.upsert_letterboxd_movies(entries.clone()).await?;
    assert_eq!((second.inserted_count, second.updated_count), (0, 2));
    let mut changed = entries;
    changed[0].rating = Some(4.5);
    let third = db.upsert_letterboxd_movies(changed).await?;
    assert_eq!(db.get_setting(key).await?, Some(json!(third.synced_at)));
    let movies = db.list_media(Default::default()).await?;
    assert_eq!(movies.len(), 2);
    let movie = movies.iter().find(|i| i.id == id).unwrap();
    assert_eq!(
        (movie.source, movie.status, movie.rating),
        (MediaSource::Letterboxd, MediaStatus::Done, Some(4.5))
    );
    Ok(())
}
