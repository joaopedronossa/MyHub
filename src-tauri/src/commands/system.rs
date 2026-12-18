use std::collections::BTreeMap;

use serde_json::Value;
use tauri::State;

use crate::{
    db::{
        calendar::SYNC_TOKEN, media::USERNAME, notifications::CONFIG, Database, HealthInfo,
        SearchResult,
    },
    error::Result,
    integrations::MediaClients,
};

#[tauri::command]
pub async fn health_check(db: State<'_, Database>) -> Result<HealthInfo> {
    db.health_info().await
}

#[tauri::command]
pub async fn get_setting(db: State<'_, Database>, key: String) -> Result<Option<Value>> {
    if key == SYNC_TOKEN {
        return Ok(None);
    }
    db.get_setting(&key).await
}

#[tauri::command]
pub async fn set_setting(
    db: State<'_, Database>,
    clients: State<'_, MediaClients>,
    key: String,
    value: Value,
) -> Result<()> {
    if key.starts_with("integrations.turso.")
        || key.starts_with("integrations.google.")
        || key.starts_with("integrations.spotify.")
        || key.starts_with("integrations.steam.")
        || key.starts_with("integrations.xbox.")
        || key == CONFIG
    {
        return Err(crate::error::AppError::InvalidSetting);
    }
    // Não trocar o perfil entre a leitura do feed e o commit da sincronização.
    let _sync = if key == USERNAME {
        Some(clients.letterboxd_sync.lock().await)
    } else {
        None
    };
    db.set_setting(&key, &value).await
}

#[tauri::command]
pub async fn list_settings(db: State<'_, Database>) -> Result<BTreeMap<String, Value>> {
    let mut settings = db.list_settings().await?;
    settings.remove(SYNC_TOKEN);
    Ok(settings)
}

#[tauri::command]
pub async fn search_local(
    db: State<'_, Database>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResult>> {
    db.search_fts(&query, limit.unwrap_or(20)).await
}
