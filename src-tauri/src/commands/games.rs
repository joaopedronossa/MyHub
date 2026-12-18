use super::{changed, Entity};
use crate::{
    db::{games::*, Database},
    error::Result,
    integrations::{steam::SteamStatus, xbox::XboxStatus, IntegrationsState},
};
use tauri::{AppHandle, Manager, State};

fn spawn_cover_enrichment(app: &AppHandle, force_audit: bool) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let db = handle.state::<Database>();
        let integrations = handle.state::<IntegrationsState>();
        match integrations.enrich_missing_game_covers(&db, force_audit).await {
            Ok(updated) if updated > 0 => changed(&handle, Entity::Games),
            _ => {}
        }
    });
}

pub(crate) fn merge_now_playing(
    steam: Option<GameNowPlaying>,
    xbox: Option<GameNowPlaying>,
) -> Vec<GameNowPlaying> {
    let mut active = Vec::new();
    if let Some(item) = steam {
        active.push(item);
    }
    if let Some(item) = xbox {
        let xbox_norm = normalize_game_title(&item.title);
        let xbox_canon = canonical_game_key(&item.title);
        let duplicate = active.iter().any(|existing| {
            (!xbox_norm.is_empty() && normalize_game_title(&existing.title) == xbox_norm)
                || (!xbox_canon.is_empty() && canonical_game_key(&existing.title) == xbox_canon)
        });
        if !duplicate {
            active.push(item);
        }
    }
    active
}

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
    Ok(merge_now_playing(
        steam.ok().flatten(),
        xbox.ok().flatten(),
    ))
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
    spawn_cover_enrichment(&app, true);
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
    spawn_cover_enrichment(&app, true);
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
    spawn_cover_enrichment(&app, false);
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
    spawn_cover_enrichment(&app, false);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_now_playing_prefers_steam_over_xbox_duplicate() {
        let steam = GameNowPlaying {
            source: GameSource::Steam,
            external_id: Some("730".into()),
            title: "Counter-Strike 2".into(),
            platform: Some("Steam".into()),
            detail: None,
            cover_url: Some("https://shared.fastly.steamstatic.com/cs2.jpg".into()),
        };
        let xbox_dup = GameNowPlaying {
            source: GameSource::Xbox,
            external_id: Some("2076696971".into()),
            title: "Counter-Strike 2".into(),
            platform: Some("Xbox PC".into()),
            detail: None,
            cover_url: None,
        };
        let merged = merge_now_playing(Some(steam.clone()), Some(xbox_dup));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].source, GameSource::Steam);

        let xbox_other = GameNowPlaying {
            source: GameSource::Xbox,
            external_id: Some("1452924331".into()),
            title: "Halo Infinite".into(),
            platform: Some("Xbox Series X|S".into()),
            detail: None,
            cover_url: None,
        };
        let both = merge_now_playing(Some(steam), Some(xbox_other));
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].source, GameSource::Steam);
    }
}
