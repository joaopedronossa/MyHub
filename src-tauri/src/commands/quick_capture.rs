use super::{changed, Entity};
use crate::{
    db::{
        quick_capture::{QuickCaptureInput, QuickCaptureResult},
        Database,
    },
    desktop::quick_capture,
    error::Result,
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn quick_capture_submit(
    app: AppHandle,
    db: State<'_, Database>,
    input: QuickCaptureInput,
) -> Result<QuickCaptureResult> {
    let result = db.quick_capture_submit(input).await?;
    changed(
        &app,
        match result {
            QuickCaptureResult::Task { .. } => Entity::Tasks,
            QuickCaptureResult::Note { .. } => Entity::Notes,
            QuickCaptureResult::Event { .. } => Entity::Calendar,
        },
    );
    Ok(result)
}

#[tauri::command]
pub fn show_quick_capture(app: AppHandle) -> Result<()> {
    quick_capture::show(&app)
}

#[tauri::command]
pub fn hide_quick_capture(app: AppHandle) -> Result<()> {
    quick_capture::hide(&app)
}

#[tauri::command]
pub fn toggle_quick_capture(app: AppHandle) -> Result<()> {
    quick_capture::toggle(&app)
}
