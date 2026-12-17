use crate::{
    commands::{changed, notifications::notify, Entity},
    db::{timestamp, Database},
    error::Result,
    integrations::{google_calendar::GOOGLE, spotify::SPOTIFY, IntegrationsState},
};
use chrono::Utc;
use tauri::{AppHandle, Manager};
use tokio::time::{interval, Duration, MissedTickBehavior};

async fn reminders(app: &AppHandle) -> Result<()> {
    let db = app.state::<Database>();
    let config = db.notification_settings().await?;
    let now = Utc::now();
    for reminder in db.collect_due_reminders(now, &config).await? {
        if db
            .mark_reminder_fired(
                &reminder.entity_type,
                &reminder.entity_id,
                &reminder.reminder_key,
                &timestamp(now),
            )
            .await?
            && notify(app, &reminder.title, &reminder.body).is_err()
        {
            tracing::warn!("Não foi possível exibir um lembrete.");
        }
    }
    Ok(())
}

async fn google(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let _guard = state.google.lock().await;
    if state.tokens(&GOOGLE)?.is_some() {
        let summary = state.sync_google(&app.state::<Database>()).await?;
        if summary.upserted_count > 0 || summary.deleted_count > 0 {
            changed(app, Entity::Calendar)
        }
    }
    Ok(())
}

async fn spotify(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let _guard = state.spotify.lock().await;
    if state.tokens(&SPOTIFY)?.is_some() {
        let (_, count) = state.sync_recent(&app.state::<Database>()).await?;
        if count > 0 {
            changed(app, Entity::Spotify)
        }
    }
    Ok(())
}

pub fn start(app: &AppHandle) {
    let handle = app.clone();
    // O setup é síncrono. O runtime do Tauri fornece o contexto Tokio.
    tauri::async_runtime::spawn(async move {
        let mut timer = interval(Duration::from_secs(60));
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            if reminders(&handle).await.is_err() {
                tracing::warn!("Não foi possível verificar os lembretes.")
            }
        }
    });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut timer = interval(Duration::from_secs(600));
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            let (calendar, music) = tokio::join!(google(&handle), spotify(&handle));
            if calendar.is_err() {
                tracing::warn!("Não foi possível sincronizar a agenda.")
            }
            if music.is_err() {
                tracing::warn!("Não foi possível atualizar as faixas recentes.")
            }
        }
    });
}
