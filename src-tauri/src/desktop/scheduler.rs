use crate::{
    commands::{changed, notifications::notify, turso, Entity},
    db::{timestamp, Database},
    error::Result,
    integrations::{
        google_calendar::GOOGLE,
        secrets::{STEAM_API_KEY, XBOX_API_KEY},
        spotify::SPOTIFY,
        IntegrationsState,
    },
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

async fn steam(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let _guard = state.steam.lock().await;
    if state.secrets.get(STEAM_API_KEY)?.is_some() {
        let summary = state.sync_steam(&app.state::<Database>()).await?;
        if summary.fetched_count > 0 {
            changed(app, Entity::Games)
        }
    }
    Ok(())
}

async fn xbox(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let _guard = state.xbox.lock().await;
    if state.secrets.get(XBOX_API_KEY)?.is_some() {
        let summary = state.sync_xbox(&app.state::<Database>()).await?;
        if summary.fetched_count > 0 {
            changed(app, Entity::Games)
        }
    }
    Ok(())
}

async fn game_covers(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let db = app.state::<Database>();
    let updated = state.enrich_missing_game_covers(&db, false).await?;
    if updated > 0 {
        changed(app, Entity::Games);
    }
    Ok(())
}

const XBOX_SYNC_INTERVAL: Duration = Duration::from_secs(60 * 60);

pub fn start(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if game_covers(&handle).await.is_err() {
            tracing::warn!("Não foi possível preencher capas ausentes dos jogos.");
        }
    });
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
        let mut timer = interval(XBOX_SYNC_INTERVAL);
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            if xbox(&handle).await.is_err() {
                tracing::warn!("Não foi possível sincronizar os jogos do Xbox.");
            }
        }
    });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut timer = interval(Duration::from_secs(600));
        timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            timer.tick().await;
            let (calendar, music, steam_res, replica) = tokio::join!(
                google(&handle),
                spotify(&handle),
                steam(&handle),
                turso::scheduled_sync(&handle)
            );
            if replica.is_err() {
                tracing::warn!(
                    "Não foi possível sincronizar o Turso. Os dados locais continuam disponíveis."
                );
            }
            if calendar.is_err() {
                tracing::warn!("Não foi possível sincronizar a agenda.")
            }
            if music.is_err() {
                tracing::warn!("Não foi possível atualizar as faixas recentes.")
            }
            if steam_res.is_err() {
                tracing::warn!("Não foi possível sincronizar os jogos da Steam.")
            }
            if xbox_res.is_err() {
                tracing::warn!("Não foi possível sincronizar os jogos do Xbox.")
            }
            if game_covers(&handle).await.is_err() {
                tracing::warn!("Não foi possível preencher capas ausentes dos jogos.")
            }
        }
    });
}
