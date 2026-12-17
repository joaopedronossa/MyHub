use super::{changed, Entity};
use crate::{
    db::{spotify::SpotifyTrack, Database},
    error::Result,
    integrations::{
        oauth,
        spotify::{SpotifyNowPlaying, SpotifyStatus, SPOTIFY},
        IntegrationsState,
    },
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn spotify_status(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<SpotifyStatus> {
    let _guard = state.spotify.lock().await;
    state.spotify_status(&db).await
}

#[tauri::command]
pub async fn spotify_connect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
    client_id: String,
) -> Result<SpotifyStatus> {
    let client = oauth::client_id(&client_id)?;
    let (tokens, _guard) = state.authorize(&app, &SPOTIFY, client, None).await?;
    state.disconnect_spotify(&db).await?;
    db.set_setting(SPOTIFY.client, &serde_json::json!(client))
        .await?;
    state.save_tokens(&SPOTIFY, &tokens)?;
    if state.sync_recent(&db).await.is_err() {
        tracing::warn!("Não foi possível atualizar as faixas recentes ao conectar.")
    }
    changed(&app, Entity::Spotify);
    state.spotify_status(&db).await
}

#[tauri::command]
pub async fn spotify_disconnect(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<()> {
    state.flow.cancel(&SPOTIFY).await;
    let _guard = state.spotify.lock().await;
    state.disconnect_spotify(&db).await?;
    changed(&app, Entity::Spotify);
    Ok(())
}

#[tauri::command]
pub async fn spotify_now_playing(
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<Option<SpotifyNowPlaying>> {
    let _guard = state.spotify.lock().await;
    state.fetch_now_playing(&db).await
}

#[tauri::command]
pub async fn spotify_sync_recent(
    app: AppHandle,
    db: State<'_, Database>,
    state: State<'_, IntegrationsState>,
) -> Result<Vec<SpotifyTrack>> {
    let _guard = state.spotify.lock().await;
    let (tracks, _) = state.sync_recent(&db).await?;
    changed(&app, Entity::Spotify);
    Ok(tracks)
}

#[tauri::command]
pub async fn list_recent_tracks(
    db: State<'_, Database>,
    limit: Option<usize>,
) -> Result<Vec<SpotifyTrack>> {
    db.list_recent_tracks(limit).await
}
