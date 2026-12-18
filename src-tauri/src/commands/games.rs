use super::{changed, Entity};
use crate::{
    db::{games::*, Database},
    error::Result,
    integrations::{steam::SteamStatus, xbox::XboxStatus, IntegrationsState},
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_games(
    db: State<'_, Database>,
    filter: Option<GameFilter>,
) -> Result<Vec<GameItem>> {
    db.list_games(filter.unwrap_or_default()).await
}

#[tauri::command]
pub async fn get_game_now(db: State<'_, Database>) -> Result<Option<GameItem>> {
    db.get_game_now().await
}

#[tauri::command]
pub async fn create_game(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateGameInput,
) -> Result<GameItem> {
    let item = db.create_game(input).await?;
    changed(&app, Entity::Games);
    Ok(item)
}

#[tauri::command]
pub async fn update_game(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    input: UpdateGameInput,
) -> Result<GameItem> {
    let item = db.update_game(&id, input).await?;
    changed(&app, Entity::Games);
    Ok(item)
}

#[tauri::command]
pub async fn delete_game(app: AppHandle, db: State<'_, Database>, id: String) -> Result<()> {
    db.delete_game(&id).await?;
    changed(&app, Entity::Games);
    Ok(())
}

#[tauri::command]
pub async fn games_now_playing(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<Vec<GameNowPlaying>> {
    let (steam, xbox) = tokio::join!(state.steam_now_playing(&db), state.xbox_now_playing(&db));
    let mut active = Vec::new();
    if let Ok(Some(item)) = steam {
        active.push(item);
    }
    if let Ok(Some(item)) = xbox {
        active.push(item);
    }
    Ok(active)
}

#[tauri::command]
pub async fn steam_status(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<SteamStatus> {
    state.steam_status(&db).await
}

#[tauri::command]
pub async fn steam_connect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    api_key: String,
    steam_id_or_vanity: String,
) -> Result<SteamStatus> {
    let _guard = state.steam.lock().await;
    let status = state
        .connect_steam(&db, &api_key, &steam_id_or_vanity)
        .await?;
    changed(&app, Entity::Games);
    Ok(status)
}

#[tauri::command]
pub async fn steam_sync(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<GameSyncSummary> {
    let _guard = state.steam.lock().await;
    let summary = state.sync_steam(&db).await?;
    changed(&app, Entity::Games);
    Ok(summary)
}

#[tauri::command]
pub async fn steam_disconnect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<()> {
    let _guard = state.steam.lock().await;
    state.disconnect_steam(&db).await?;
    changed(&app, Entity::Games);
    Ok(())
}

#[tauri::command]
pub async fn xbox_status(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<XboxStatus> {
    state.xbox_status(&db).await
}

#[tauri::command]
pub async fn xbox_connect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    api_key: String,
) -> Result<XboxStatus> {
    let _guard = state.xbox.lock().await;
    let status = state.connect_xbox(&db, &api_key).await?;
    changed(&app, Entity::Games);
    Ok(status)
}

#[tauri::command]
pub async fn xbox_sync(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<GameSyncSummary> {
    let _guard = state.xbox.lock().await;
    let summary = state.sync_xbox(&db).await?;
    changed(&app, Entity::Games);
    Ok(summary)
}

#[tauri::command]
pub async fn xbox_disconnect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<()> {
    let _guard = state.xbox.lock().await;
    state.disconnect_xbox(&db).await?;
    changed(&app, Entity::Games);
    Ok(())
}
