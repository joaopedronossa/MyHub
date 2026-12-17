use super::{changed, Entity};
use crate::{
    db::{media::*, Database},
    error::Result,
    integrations::{
        letterboxd::validate_username, open_library::BookSearchHit, tvmaze::SeriesSearchHit,
        MediaClients,
    },
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_media(
    db: State<'_, Database>,
    filter: Option<MediaFilter>,
) -> Result<Vec<MediaItem>> {
    db.list_media(filter.unwrap_or_default()).await
}

#[tauri::command]
pub async fn get_media_now(db: State<'_, Database>) -> Result<MediaNowSummary> {
    db.get_media_now().await
}

#[tauri::command]
pub async fn create_media(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateMediaInput,
) -> Result<MediaItem> {
    let item = db.create_media(input).await?;
    changed(&app, Entity::Media);
    Ok(item)
}

#[tauri::command]
pub async fn update_media(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    input: UpdateMediaInput,
) -> Result<MediaItem> {
    let item = db.update_media(&id, input).await?;
    changed(&app, Entity::Media);
    Ok(item)
}

#[tauri::command]
pub async fn advance_media_progress(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    input: AdvanceMediaInput,
) -> Result<MediaItem> {
    let item = db.advance_media_progress(&id, input).await?;
    changed(&app, Entity::Media);
    Ok(item)
}

#[tauri::command]
pub async fn delete_media(app: AppHandle, db: State<'_, Database>, id: String) -> Result<()> {
    db.delete_media(&id).await?;
    changed(&app, Entity::Media);
    Ok(())
}

#[tauri::command]
pub async fn search_books(
    clients: State<'_, MediaClients>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<BookSearchHit>> {
    clients.search_books(&query, limit.unwrap_or(10)).await
}

#[tauri::command]
pub async fn search_series(
    clients: State<'_, MediaClients>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SeriesSearchHit>> {
    clients.search_series(&query, limit.unwrap_or(10)).await
}

#[tauri::command]
pub async fn sync_letterboxd(
    app: AppHandle,
    db: State<'_, Database>,
    clients: State<'_, MediaClients>,
    username: Option<String>,
) -> Result<LetterboxdSyncSummary> {
    // Serializa apenas os feeds, sem manter o banco bloqueado durante o HTTP.
    let _sync = clients.letterboxd_sync.lock().await;
    let username = match username {
        Some(name) => {
            validate_username(&name)?;
            db.set_setting(USERNAME, &serde_json::json!(name)).await?;
            name
        }
        None => db.letterboxd_username().await?,
    };
    let entries = clients.fetch_letterboxd(&username).await?;
    let summary = db.upsert_letterboxd_movies(entries).await?;
    changed(&app, Entity::Media);
    Ok(summary)
}
