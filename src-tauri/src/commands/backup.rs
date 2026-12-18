use crate::{
    db::{
        backup::{BackupExportResult, BackupImportMode, BackupImportSummary},
        Database,
    },
    error::Result,
};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn export_backup_json(db: State<'_, Database>) -> Result<BackupExportResult> {
    db.export_backup_json().await
}

#[tauri::command]
pub async fn import_backup_json(
    app: AppHandle,
    db: State<'_, Database>,
    json: String,
    mode: BackupImportMode,
) -> Result<BackupImportSummary> {
    let summary = db.import_backup_json(&json, mode).await?;
    super::changed_all(&app);
    Ok(summary)
}
