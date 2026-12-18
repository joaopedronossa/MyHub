use crate::{
    db::{
        turso::{TursoStatus, TursoSyncSummary},
        Database,
    },
    error::Result,
    integrations::IntegrationsState,
};
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn turso_status(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<TursoStatus> {
    db.turso_status(state.secrets.as_ref()).await
}

#[tauri::command]
pub async fn turso_connect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    url: String,
    auth_token: String,
) -> Result<TursoStatus> {
    let status = db
        .turso_connect(&url, &auth_token, state.secrets.as_ref())
        .await?;
    super::changed_all(&app);
    Ok(status)
}

#[tauri::command]
pub async fn turso_sync(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<TursoSyncSummary> {
    let summary = db.turso_sync(state.secrets.as_ref()).await?;
    super::changed_all(&app);
    Ok(summary)
}

#[tauri::command]
pub async fn turso_disconnect(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<()> {
    db.turso_disconnect(state.secrets.as_ref()).await
}

pub async fn scheduled_sync(app: &AppHandle) -> Result<()> {
    let state = app.state::<IntegrationsState>();
    let db = app.state::<Database>();
    if db.turso_status(state.secrets.as_ref()).await?.configured {
        db.turso_sync(state.secrets.as_ref()).await?;
        super::changed_all(app);
    }
    Ok(())
}
