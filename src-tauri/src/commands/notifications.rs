use crate::{
    db::{notifications::NotificationConfig, Database},
    error::{AppError, Result},
};
use tauri::{AppHandle, State};
use tauri_plugin_notification::NotificationExt;

#[tauri::command]
pub async fn get_notification_settings(db: State<'_, Database>) -> Result<NotificationConfig> {
    db.notification_settings().await
}

#[tauri::command]
pub async fn update_notification_settings(
    db: State<'_, Database>,
    config: NotificationConfig,
) -> Result<NotificationConfig> {
    db.update_notification_settings(config).await
}

pub fn notify(app: &AppHandle, title: &str, body: &str) -> Result<()> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|_| AppError::Validation("Não foi possível enviar a notificação.".into()))
}

#[tauri::command]
pub fn send_test_notification(app: AppHandle) -> Result<()> {
    notify(
        &app,
        "MyHub",
        "Notificações nativas ativas neste computador.",
    )
}
