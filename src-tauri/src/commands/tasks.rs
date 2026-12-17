use super::{changed, Entity};
use crate::{
    db::{
        tasks::{
            CreateTaskInput, SweepAction, SweepTasksInput, Task, TaskFilter, TodayFocusSummary,
            UpdateTaskInput,
        },
        Database,
    },
    error::Result,
};
use chrono::Local;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_tasks(db: State<'_, Database>, filter: Option<TaskFilter>) -> Result<Vec<Task>> {
    db.list_tasks(filter.unwrap_or_default(), Local::now())
        .await
}

#[tauri::command]
pub async fn list_today_focus(
    db: State<'_, Database>,
    limit: Option<usize>,
) -> Result<TodayFocusSummary> {
    db.list_today_focus(limit, Local::now()).await
}

#[tauri::command]
pub async fn create_task(
    app: AppHandle,
    db: State<'_, Database>,
    input: CreateTaskInput,
) -> Result<Task> {
    let task = db.create_task(input).await?;
    changed(&app, Entity::Tasks);
    Ok(task)
}

#[tauri::command]
pub async fn update_task(
    app: AppHandle,
    db: State<'_, Database>,
    id: String,
    input: UpdateTaskInput,
) -> Result<Task> {
    let task = db.update_task(&id, input).await?;
    changed(&app, Entity::Tasks);
    Ok(task)
}

// ON DELETE SET NULL também pode alterar notas e sessões vinculadas.
fn task_deleted(app: &AppHandle) {
    changed(app, Entity::Tasks);
    changed(app, Entity::Notes);
    changed(app, Entity::Focus);
}

#[tauri::command]
pub async fn delete_task(app: AppHandle, db: State<'_, Database>, id: String) -> Result<()> {
    db.delete_task(&id).await?;
    task_deleted(&app);
    Ok(())
}

#[tauri::command]
pub async fn sweep_overdue_tasks(
    app: AppHandle,
    db: State<'_, Database>,
    input: SweepTasksInput,
) -> Result<Vec<Task>> {
    let deleting = input.action == SweepAction::Delete;
    let tasks = db.sweep_overdue_tasks(input, Local::now()).await?;
    if deleting {
        task_deleted(&app);
    } else {
        changed(&app, Entity::Tasks);
    }
    Ok(tasks)
}
