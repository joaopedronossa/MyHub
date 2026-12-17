use super::*;

#[test]
fn pages_dates_cancelled_and_expired_cursor() -> Result<()> {
    let first = json!({
        "kind":"calendar#events","nextPageToken":"page2","items":[
            {"id":"timed","kind":"calendar#event","status":"confirmed","summary":"Aula","colorId":"5",
            "start":{"dateTime":"2026-12-17T15:00:00-03:00","timeZone":"America/Sao_Paulo"},
            "end":{"dateTime":"2026-12-17T16:00:00-03:00"}},
            {"id":"day","status":"confirmed","start":{"date":"2026-12-18"},"end":{"date":"2026-12-19"}},
            {"id":"gone","status":"cancelled"}
        ]
    });
    let mut sync = Sync {
        cursor: Some("expired".into()),
        ..Default::default()
    };
    assert_eq!(
        sync.append("primary", serde_json::from_value(first.clone())?)?,
        None
    );
    assert_eq!(sync.page.as_deref(), Some("page2"));
    assert_eq!(sync.deleted, ["gone"]);
    assert_eq!(sync.upserts.len(), 2);
    assert_eq!(sync.upserts[0].start_at, "2026-12-17T18:00:00.000Z");
    assert_eq!(
        payload(&sync.upserts[0])?["start"]["dateTime"],
        "2026-12-17T18:00:00.000Z"
    );
    assert_eq!(payload(&sync.upserts[0])?["colorId"], "5");
    assert!(sync.upserts[1].all_day);
    assert_eq!(
        payload(&sync.upserts[1])?["start"],
        json!({"date":"2026-12-18"})
    );
    assert_eq!(
        payload(&sync.upserts[1])?["end"],
        json!({"date":"2026-12-19"})
    );
    assert!(!sync.reset_if_gone(StatusCode::FORBIDDEN));
    assert!(sync.reset_if_gone(StatusCode::GONE));
    assert!(
        sync.upserts.is_empty()
            && sync.deleted.is_empty()
            && sync.page.is_none()
            && sync.cursor.is_none()
    );
    assert!(!sync.reset_if_gone(StatusCode::GONE));
    sync.append("primary", serde_json::from_value(first)?)?;
    let last = json!({"kind":"calendar#events","nextSyncToken":"new","items":[]});
    assert_eq!(
        sync.append("primary", serde_json::from_value(last)?)?
            .as_deref(),
        Some("new")
    );
    assert!(sync
        .append("primary", serde_json::from_value(json!({}))?)
        .is_err());
    assert!(events_url("a/b@example.org", Some("c/d"))?
        .path()
        .ends_with("/a%2Fb@example.org/events/c%2Fd"));
    Ok(())
}
