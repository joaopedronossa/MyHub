use super::{changed, Entity};
use crate::{
    db::{
        notes::{CreateNoteInput, Note, PromoteNoteInput, PromotedNoteResult, UpdateNoteInput},
        Database,
    },
    error::Result,
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_notes(
    db: State<'_, Database>,
    include_archived: Option<bool>,
    search: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<Note>> {
    db.list_notes(include_archived.unwrap_or(false), search, limit)
        .await
}

#[tauri::command]
pub async fn create_note(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateNoteInput,
) -> Result<Note> {
    let note = db.create_note(input).await?;
    changed(&app, Entity::Notes);
    Ok(note)
}

#[tauri::command]
pub async fn update_note(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    input: UpdateNoteInput,
) -> Result<Note> {
    let note = db.update_note(&id, input).await?;
    changed(&app, Entity::Notes);
    Ok(note)
}

#[tauri::command]
pub async fn delete_note(app: AppHandle, db: State<'_, Database>, id: String) -> Result<()> {
    db.delete_note(&id).await?;
    changed(&app, Entity::Notes);
    Ok(())
}

#[tauri::command]
pub async fn promote_note_to_task(
    app: AppHandle,
    db: State<'_, Database>,
    note_id: String,
    input: Option<PromoteNoteInput>,
) -> Result<PromotedNoteResult> {
    let result = db
        .promote_note_to_task(&note_id, input.unwrap_or_default())
        .await?;
    changed(&app, Entity::Notes);
    changed(&app, Entity::Tasks);
    Ok(result)
}
