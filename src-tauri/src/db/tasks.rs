use chrono::{DateTime, Days, Local, NaiveDate, TimeZone, Utc};
use libsql::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{parse_time, patch, required, timestamp, Database};
use crate::error::{AppError, Result};

// Mesmos valores para o contrato IPC e os CHECKs do SQLite.
macro_rules! task_enum {
    ($name:ident { $($variant:ident => $value:literal),+ }) => {
        #[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
        pub enum $name {
            $(#[serde(rename = $value)] $variant),+
        }
        impl $name {
            fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
        }
    };
}
task_enum!(TaskContext { Faculdade => "faculdade", Trabalho => "trabalho", Pessoal => "pessoal" });
task_enum!(TaskKind { Tarefa => "tarefa", Entrega => "entrega", Prova => "prova" });
task_enum!(TaskPriority { Alta => "alta", Media => "media", Baixa => "baixa" });
task_enum!(TaskStatus { Todo => "todo", Doing => "doing", Done => "done" });

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub next_action: Option<String>,
    pub context: String,
    pub subject: Option<String>,
    pub kind: String,
    pub priority: String,
    pub status: String,
    pub due_at: Option<String>,
    pub estimate_min: Option<i64>,
    pub focus_minutes_spent: i64,
    pub created_at: String,
    pub completed_at: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub title: String,
    pub next_action: Option<String>,
    pub context: Option<TaskContext>,
    pub subject: Option<String>,
    pub kind: Option<TaskKind>,
    pub priority: Option<TaskPriority>,
    pub status: Option<TaskStatus>,
    pub due_at: Option<String>,
    pub estimate_min: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskInput {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "patch")]
    pub next_action: Option<Option<String>>,
    pub context: Option<TaskContext>,
    #[serde(default, deserialize_with = "patch")]
    pub subject: Option<Option<String>>,
    pub kind: Option<TaskKind>,
    pub priority: Option<TaskPriority>,
    pub status: Option<TaskStatus>,
    #[serde(default, deserialize_with = "patch")]
    pub due_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub estimate_min: Option<Option<i64>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaskFilter {
    pub view: Option<TaskView>,
    pub context: Option<TaskContext>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskView {
    Today,
    Upcoming,
    Overdue,
    All,
    Done,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodayFocusSummary {
    pub tasks: Vec<Task>,
    pub overdue_count: i64,
    pub today_total: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SweepTasksInput {
    pub task_ids: Vec<String>,
    pub action: SweepAction,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SweepAction {
    Today,
    Tomorrow,
    NextWeek,
    Done,
    Delete,
}

const COLUMNS: &str = "id, title, next_action, context, subject, kind, priority, status,
    due_at, estimate_min, focus_minutes_spent, created_at, completed_at";
const MISSING: AppError = AppError::NotFound("Tarefa");

impl Task {
    fn from_row(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            title: row.get(1)?,
            next_action: row.get(2)?,
            context: row.get(3)?,
            subject: row.get(4)?,
            kind: row.get(5)?,
            priority: row.get(6)?,
            status: row.get(7)?,
            due_at: row.get(8)?,
            estimate_min: row.get(9)?,
            focus_minutes_spent: row.get(10)?,
            created_at: row.get(11)?,
            completed_at: row.get(12)?,
        })
    }
}

pub(super) async fn get_task(conn: &Connection, id: &str) -> Result<Task> {
    let mut rows = conn
        .query(&format!("SELECT {COLUMNS} FROM tasks WHERE id = ?"), [id])
        .await?;
    Task::from_row(rows.next().await?.ok_or(MISSING)?)
}

fn validate_estimate(estimate: Option<i64>) -> Result<()> {
    if estimate.is_some_and(|min| min < 0) {
        return Err(AppError::Validation(
            "Use uma estimativa de zero ou mais minutos.".into(),
        ));
    }
    Ok(())
}

fn due_at(value: Option<String>) -> Result<Option<String>> {
    value.map(|s| parse_time(&s).map(timestamp)).transpose()
}

pub(super) async fn insert_task(conn: &Connection, input: CreateTaskInput) -> Result<Task> {
    let title = required(&input.title, "Informe um título para a tarefa.")?;
    validate_estimate(input.estimate_min)?;
    let status = input.status.unwrap_or(TaskStatus::Todo);
    let now = timestamp(Utc::now());
    let id = Uuid::new_v4().to_string();
    conn.execute("INSERT INTO tasks
        (id, title, next_action, context, subject, kind, priority, status, due_at, estimate_min, created_at, completed_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![id.as_str(), title, input.next_action, input.context.unwrap_or(TaskContext::Pessoal).as_str(),
            input.subject, input.kind.unwrap_or(TaskKind::Tarefa).as_str(),
            input.priority.unwrap_or(TaskPriority::Media).as_str(), status.as_str(),
            due_at(input.due_at)?, input.estimate_min, now.clone(), (status == TaskStatus::Done).then_some(now)]
    ).await?;
    get_task(conn, &id).await
}

// Os limites são calculados no calendário local, inclusive em dias de 23 ou
// 25 horas. Se a meia-noite não existir, usamos o primeiro minuto válido.
fn day_start(day: NaiveDate) -> Result<String> {
    (0..1440)
        .find_map(|minute| {
            let time = day.and_hms_opt(minute / 60, minute % 60, 0)?;
            Local.from_local_datetime(&time).earliest()
        })
        .map(|dt| timestamp(dt.to_utc()))
        .ok_or_else(|| AppError::Validation("Dia local indisponível.".into()))
}

// Um prazo vencido mais cedo hoje continua em Hoje. Só é atraso antes
// do início do dia local, mesmo para tarefas em andamento.
const TODAY: &str = "status != 'done' AND ((due_at >= ?1 AND due_at < ?2) OR (due_at IS NULL AND status = 'doing'))";
const OVERDUE: &str = "status != 'done' AND due_at < ?1";
const PRIORITY: &str = "CASE priority WHEN 'alta' THEN 0 WHEN 'media' THEN 1 ELSE 2 END";

async fn collect_tasks(mut rows: libsql::Rows) -> Result<Vec<Task>> {
    let mut tasks = Vec::new();
    while let Some(row) = rows.next().await? {
        tasks.push(Task::from_row(row)?);
    }
    Ok(tasks)
}

impl Database {
    pub async fn create_task(&self, input: CreateTaskInput) -> Result<Task> {
        let conn = self.conn.lock().await;
        insert_task(&conn, input).await
    }

    pub async fn update_task(&self, id: &str, input: UpdateTaskInput) -> Result<Task> {
        let title = input
            .title
            .map(|t| required(&t, "Informe um título para a tarefa."))
            .transpose()?;
        validate_estimate(input.estimate_min.flatten())?;
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let old = get_task(&tx, id).await?;
        let completed_at = match input.status {
            Some(TaskStatus::Done) => old.completed_at.or_else(|| Some(timestamp(Utc::now()))),
            Some(_) => None,
            None => old.completed_at,
        };
        tx.execute("UPDATE tasks SET title = ?, next_action = ?, context = ?, subject = ?,
            kind = ?, priority = ?, status = ?, due_at = ?, estimate_min = ?, completed_at = ? WHERE id = ?",
            params![title.unwrap_or(old.title), input.next_action.unwrap_or(old.next_action),
                input.context.map(TaskContext::as_str).unwrap_or(&old.context), input.subject.unwrap_or(old.subject),
                input.kind.map(TaskKind::as_str).unwrap_or(&old.kind),
                input.priority.map(TaskPriority::as_str).unwrap_or(&old.priority),
                input.status.map(TaskStatus::as_str).unwrap_or(&old.status),
                input.due_at.map(due_at).transpose()?.unwrap_or(old.due_at),
                input.estimate_min.unwrap_or(old.estimate_min), completed_at, id]
        ).await?;
        let task = get_task(&tx, id).await?;
        tx.commit().await?;
        Ok(task)
    }

    pub async fn delete_task(&self, id: &str) -> Result<()> {
        if self
            .conn
            .lock()
            .await
            .execute("DELETE FROM tasks WHERE id = ?", [id])
            .await?
            == 0
        {
            return Err(MISSING);
        }
        Ok(())
    }

    pub async fn list_tasks(&self, filter: TaskFilter, now: DateTime<Local>) -> Result<Vec<Task>> {
        let day = now.date_naive();
        let mut args = Vec::<libsql::Value>::new();
        let by_date = format!("due_at ASC NULLS LAST, {PRIORITY}, created_at DESC");
        let (predicate, order) = match filter.view.unwrap_or(TaskView::All) {
            TaskView::Today => {
                args.extend([
                    day_start(day)?.into(),
                    day_start(day + Days::new(1))?.into(),
                ]);
                (TODAY, format!("{PRIORITY}, due_at ASC, created_at DESC"))
            }
            TaskView::Upcoming => {
                args.extend([
                    day_start(day + Days::new(1))?.into(),
                    day_start(day + Days::new(8))?.into(),
                ]);
                ("status != 'done' AND due_at >= ?1 AND due_at < ?2", by_date)
            }
            TaskView::Overdue => {
                args.push(day_start(day)?.into());
                (OVERDUE, by_date)
            }
            TaskView::All => ("status != 'done'", by_date),
            TaskView::Done => ("status = 'done'", "completed_at DESC".into()),
        };
        let context = if let Some(context) = filter.context {
            args.push(context.as_str().into());
            "AND context = ?"
        } else {
            ""
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM tasks WHERE {predicate} {context} ORDER BY {order}, rowid DESC"
        );
        let conn = self.conn.lock().await;
        collect_tasks(conn.query(&sql, args).await?).await
    }

    pub async fn list_today_focus(
        &self,
        limit: Option<usize>,
        now: DateTime<Local>,
    ) -> Result<TodayFocusSummary> {
        let today = day_start(now.date_naive())?;
        let tomorrow = day_start(now.date_naive() + Days::new(1))?;
        let limit = limit.unwrap_or(5).clamp(3, 5) as i64;
        let conn = self.conn.lock().await;
        let sql = format!("SELECT {COLUMNS} FROM tasks WHERE {TODAY}
            ORDER BY status = 'doing' DESC, due_at IS NOT NULL DESC, {PRIORITY}, due_at, created_at DESC, rowid DESC LIMIT ?3");
        let tasks = collect_tasks(
            conn.query(&sql, params![today.as_str(), tomorrow.as_str(), limit])
                .await?,
        )
        .await?;
        let counts = format!(
            "SELECT count(*) FILTER (WHERE {OVERDUE}), count(*) FILTER (WHERE {TODAY}) FROM tasks"
        );
        let mut rows = conn.query(&counts, params![today, tomorrow]).await?;
        let row = rows.next().await?.ok_or(AppError::Schema)?;
        Ok(TodayFocusSummary {
            tasks,
            overdue_count: row.get(0)?,
            today_total: row.get(1)?,
        })
    }

    pub async fn sweep_overdue_tasks(
        &self,
        input: SweepTasksInput,
        now: DateTime<Local>,
    ) -> Result<Vec<Task>> {
        let day = now.date_naive();
        let today = day_start(day)?;
        let offset = match input.action {
            SweepAction::Today => Some(0),
            SweepAction::Tomorrow => Some(1),
            SweepAction::NextWeek => Some(7),
            _ => None,
        };
        let due = offset
            .map(|days| {
                let target = day + Days::new(days);
                Local
                    .from_local_datetime(&target.and_hms_opt(23, 59, 0).unwrap())
                    .latest()
                    .map(|dt| timestamp(dt.to_utc()))
                    .ok_or_else(|| AppError::Validation("Horário local indisponível.".into()))
            })
            .transpose()?;
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let mut tasks = Vec::new();
        for id in input.task_ids {
            let task = get_task(&tx, &id).await?;
            if task.status == "done" || task.due_at.as_ref().is_none_or(|d| d >= &today) {
                return Err(AppError::Validation(
                    "A lista de atrasadas mudou. Revise a seleção.".into(),
                ));
            }
            match input.action {
                SweepAction::Delete => {
                    tx.execute("DELETE FROM tasks WHERE id = ?", [id]).await?;
                    continue;
                }
                SweepAction::Done => {
                    tx.execute(
                        "UPDATE tasks SET status = 'done', completed_at = ? WHERE id = ?",
                        params![timestamp(now.to_utc()), id.as_str()],
                    )
                    .await?;
                }
                _ => {
                    tx.execute(
                        "UPDATE tasks SET due_at = ? WHERE id = ?",
                        params![due.as_deref(), id.as_str()],
                    )
                    .await?;
                }
            }
            tasks.push(get_task(&tx, &id).await?);
        }
        tx.commit().await?;
        Ok(tasks)
    }
}
