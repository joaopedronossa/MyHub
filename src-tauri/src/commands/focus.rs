use super::{changed, Entity};
use crate::{
    db::{
        focus::{FinishedFocusResult, FocusSession},
        Database,
    },
    error::Result,
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn start_focus_session(
    app: AppHandle,
    db: State<'_, Database>,
    task_id: Option<String>,
    planned_min: Option<i64>,
) -> Result<FocusSession> {
    let session = db.start_focus_session(task_id, planned_min).await?;
    changed(&app, Entity::Focus);
    if session.task_id.is_some() {
        changed(&app, Entity::Tasks);
    }
    Ok(session)
}

#[tauri::command]
pub async fn finish_focus_session(
    app: AppHandle,
    db: State<'_, Database>,
    session_id: String,
    actual_min: i64,
    completed: bool,
) -> Result<FinishedFocusResult> {
    let result = db
        .finish_focus_session(&session_id, actual_min, completed)
        .await?;
    changed(&app, Entity::Focus);
    if result.task.is_some() && actual_min > 0 {
        changed(&app, Entity::Tasks);
    }
    Ok(result)
}

#[tauri::command]
pub async fn list_focus_sessions(
    db: State<'_, Database>,
    limit: Option<usize>,
) -> Result<Vec<FocusSession>> {
    db.list_focus_sessions(limit).await
}
