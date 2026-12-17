use super::*;
use crate::db::{calendar::*, notifications::NotificationConfig, spotify::SpotifyTrack};
use chrono::Duration;
use serde_json::from_value;

fn event(title: &str, start: &str, end: &str) -> CreateCalendarEventInput {
    CreateCalendarEventInput {
        title: title.into(),
        start_at: start.into(),
        end_at: end.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn calendar_crud_intersection_sort_and_nullable_patch() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let (a, b, c, d) = (
        "2026-12-17T12:00:00Z",
        "2026-12-17T13:00:00Z",
        "2026-12-17T14:00:00Z",
        "2026-12-17T15:00:00Z",
    );
    assert!(db.create_local_event(event(" ", a, b)).await.is_err());
    assert!(db.create_local_event(event("Teste", a, a)).await.is_err());
    db.create_local_event(event("Antes", a, b)).await?;
    db.create_local_event(event("Depois", c, d)).await?;
    let mut input = event(" Aula ", a, d);
    input.color = Some("5".into());
    input.description = Some("Sala 1".into());
    let saved = db.create_local_event(input).await?;
    let mut day = event("Dia", b, c);
    day.all_day = true;
    db.create_local_event(day).await?;
    let events = db.list_calendar_events(b, c).await?;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].title, "Dia");
    assert_eq!(events[1].title, "Aula");
    assert_eq!(events[1].start_at, "2026-12-17T12:00:00.000Z");
    let edit = saved.patched(from_value(json!({"description":null,"title":"Revisão"}))?)?;
    assert!(edit.description.is_none() && edit.color.is_some());
    let edit = edit.patched(from_value(json!({"color":null}))?)?;
    let saved = db.update_calendar_event_record(edit).await?;
    let found = db.calendar_event(&saved.id).await?;
    assert_eq!(found.title, "Revisão");
    assert!(found.color.is_none() && found.description.is_none());
    assert!(found.patched(from_value(json!({"endAt":a}))?).is_err());
    db.delete_calendar_event_record(&saved.id).await?;
    assert_eq!(db.list_calendar_events(b, c).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn google_batch_incremental_full_rollback_and_disconnect() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let (a, b) = ("2026-12-17T12:00:00Z", "2026-12-17T13:00:00Z");
    let local = db.create_local_event(event("Local", a, b)).await?;
    let remote = |id: &str| {
        let mut e = CalendarEvent::new(event("Aula", a, b)).unwrap();
        e.source = "google".into();
        e.external_id = Some(id.into());
        e.calendar_id = Some("primary".into());
        e
    };
    db.apply_google_sync_batch(
        "primary",
        vec![remote("1"), remote("2")],
        vec![],
        "one",
        a,
        true,
    )
    .await?;
    let mut updated = remote("1");
    let old_id = db
        .list_calendar_events(a, b)
        .await?
        .into_iter()
        .find(|e| e.external_id == updated.external_id)
        .unwrap()
        .id;
    updated.title = "Nova".into();
    let summary = db
        .apply_google_sync_batch("primary", vec![updated], vec!["2".into()], "two", b, false)
        .await?;
    assert_eq!((summary.upserted_count, summary.deleted_count), (1, 1));
    assert_eq!(db.calendar_event(&old_id).await?.title, "Nova");
    assert_eq!(db.list_calendar_events(a, b).await?.len(), 2);
    assert!(db
        .apply_google_sync_batch(
            "primary",
            vec![remote("3"), local.clone()],
            vec![],
            "bad",
            a,
            true
        )
        .await
        .is_err());
    assert_eq!(db.calendar_event(&old_id).await?.title, "Nova");
    assert_eq!(db.setting_string(SYNC_TOKEN).await?.as_deref(), Some("two"));
    assert_eq!(db.setting_string(LAST_SYNC).await?.as_deref(), Some(b));
    let summary = db
        .apply_google_sync_batch("primary", vec![remote("3")], vec![], "next", a, true)
        .await?;
    assert_eq!(summary.deleted_count, 1);
    db.clear_google_calendar().await?;
    assert!(
        db.get_setting(SYNC_TOKEN).await?.is_none() && db.get_setting(LAST_SYNC).await?.is_none()
    );
    assert_eq!(db.list_calendar_events(a, b).await?[0].id, local.id);
    Ok(())
}

#[tokio::test]
async fn spotify_history_idempotent_order_and_cleanup() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let mut first = SpotifyTrack {
        played_at: "2026-12-17T12:00:00.000Z".into(),
        track_id: "abc".into(),
        title: "Faixa".into(),
        artist: "Artista".into(),
        album: None,
        cover_url: None,
        duration_ms: Some(500),
    };
    let mut second = first.clone();
    second.played_at = "2026-12-17T13:00:00.000Z".into();
    assert_eq!(
        db.upsert_spotify_tracks(vec![first.clone(), second.clone()])
            .await?,
        2
    );
    assert_eq!(db.upsert_spotify_tracks(vec![first.clone()]).await?, 0);
    first.title = "Editada".into();
    assert_eq!(db.upsert_spotify_tracks(vec![first]).await?, 1);
    assert_eq!(
        db.list_recent_tracks(Some(1)).await?[0].played_at,
        second.played_at
    );
    let tracks = db.list_recent_tracks(None).await?;
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[1].title, "Editada");
    db.clear_spotify_tracks().await?;
    assert!(db.list_recent_tracks(None).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn reminders_exact_windows_preferences_and_deduplication() -> Result<()> {
    let (_dir, db) = fixture().await?;
    let now = parse_time("2026-12-17T12:00:00Z")?;
    let time = |mins| timestamp(now + Duration::minutes(mins));
    for (kind, mins, status) in [
        ("entrega", 1440, "todo"),
        ("prova", 120, "doing"),
        ("prova", 120, "done"),
        ("tarefa", 60, "todo"),
        ("prova", 0, "todo"),
        ("entrega", 1441, "todo"),
    ] {
        db.create_task(from_value(
            json!({"kind":kind,"dueAt":time(mins),"title":kind,"status":status}),
        )?)
        .await?;
    }
    for (mins, all_day) in [(15, false), (15, true), (0, false), (16, false)] {
        let mut input = event("Aula", &time(mins), &time(60));
        input.all_day = all_day;
        db.create_local_event(input).await?;
    }
    let mut config = db.notification_settings().await?;
    assert!(config.enabled && config.task_reminders && config.event_lead_min == 15);
    let due = db.collect_due_reminders(now, &config).await?;
    assert_eq!(due.len(), 3);
    for key in ["24h", "2h", "15m"] {
        assert!(due.iter().any(|d| d.reminder_key == key))
    }
    config.task_reminders = false;
    assert_eq!(db.collect_due_reminders(now, &config).await?.len(), 1);
    config.enabled = false;
    db.update_notification_settings(config).await?;
    assert!(db
        .collect_due_reminders(now, &db.notification_settings().await?)
        .await?
        .is_empty());
    for lead in [4, 121] {
        assert!(db
            .update_notification_settings(NotificationConfig {
                event_lead_min: lead,
                ..Default::default()
            })
            .await
            .is_err())
    }
    for d in &due {
        for expected in [true, false] {
            assert_eq!(
                db.mark_reminder_fired(&d.entity_type, &d.entity_id, &d.reminder_key, &time(0))
                    .await?,
                expected
            );
        }
    }
    assert!(db
        .collect_due_reminders(now, &NotificationConfig::default())
        .await?
        .is_empty());
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM notification_log").await?,
        3
    );
    let later = db
        .collect_due_reminders(now + Duration::hours(22), &NotificationConfig::default())
        .await?;
    assert!(later
        .iter()
        .any(|d| d.reminder_key == "2h" && d.body == "entrega"));
    Ok(())
}
