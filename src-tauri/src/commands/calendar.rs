use super::{changed, Entity};
use crate::{
    db::{calendar::*, Database},
    error::Result,
    integrations::{
        google_calendar::{GoogleCalendarStatus, GOOGLE},
        oauth,
        secrets::GOOGLE_SECRET,
        IntegrationsState,
    },
};
use serde_json::json;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_calendar_events(
    db: State<'_, Database>,
    start_at: String,
    end_at: String,
) -> Result<Vec<CalendarEvent>> {
    db.list_calendar_events(&start_at, &end_at).await
}

#[tauri::command]
pub async fn create_calendar_event(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    input: CreateCalendarEventInput,
) -> Result<CalendarEvent> {
    let event = if input.sync_to_google {
        let _guard = state.google.lock().await;
        if state.tokens(&GOOGLE)?.is_some() {
            let event = state
                .create_remote_event(&db, &CalendarEvent::new(input)?)
                .await?;
            db.create_calendar_event_record(event).await?
        } else {
            db.create_local_event(input).await?
        }
    } else {
        db.create_local_event(input).await?
    };
    changed(&app, Entity::Calendar);
    Ok(event)
}

#[tauri::command]
pub async fn update_calendar_event(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    id: String,
    input: UpdateCalendarEventInput,
) -> Result<CalendarEvent> {
    let _guard = state.google.lock().await;
    let mut event = db.calendar_event(&id).await?.patched(input)?;
    if event.source == "google" {
        event = state.update_remote_event(&db, &event).await?
    }
    let event = db.update_calendar_event_record(event).await?;
    changed(&app, Entity::Calendar);
    Ok(event)
}

#[tauri::command]
pub async fn delete_calendar_event(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    id: String,
) -> Result<()> {
    let _guard = state.google.lock().await;
    let event = db.calendar_event(&id).await?;
    if event.source == "google" {
        state.delete_remote_event(&db, &event).await?
    }
    db.delete_calendar_event_record(&id).await?;
    changed(&app, Entity::Calendar);
    Ok(())
}

#[tauri::command]
pub async fn google_calendar_status(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<GoogleCalendarStatus> {
    let _guard = state.google.lock().await;
    state.google_status(&db).await
}

#[tauri::command]
pub async fn google_calendar_connect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    client_id: String,
    client_secret: Option<String>,
    calendar_id: Option<String>,
) -> Result<GoogleCalendarStatus> {
    let client = oauth::client_id(&client_id)?;
    let calendar = calendar_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("primary");
    let secret = client_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (tokens, _guard) = state.authorize(&app, &GOOGLE, client, secret).await?;
    state.disconnect_google(&db).await?;
    db.set_setting(GOOGLE.client, &json!(client)).await?;
    db.set_setting(CALENDAR_ID, &json!(calendar)).await?;
    if let Some(secret) = secret {
        state.secrets.set(GOOGLE_SECRET, secret)?
    }
    state.save_tokens(&GOOGLE, &tokens)?;
    let result = state.sync_google(&db).await;
    changed(&app, Entity::Calendar);
    result?;
    state.google_status(&db).await
}

#[tauri::command]
pub async fn google_calendar_sync(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<CalendarSyncSummary> {
    let _guard = state.google.lock().await;
    let summary = state.sync_google(&db).await?;
    changed(&app, Entity::Calendar);
    Ok(summary)
}

#[tauri::command]
pub async fn google_calendar_disconnect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<()> {
    state.flow.cancel(&GOOGLE).await;
    let _guard = state.google.lock().await;
    state.disconnect_google(&db).await?;
    changed(&app, Entity::Calendar);
    Ok(())
}
