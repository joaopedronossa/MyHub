use chrono::Utc;
use libsql::{params, Connection, Row, TransactionBehavior};
use serde::Serialize;
use uuid::Uuid;

use super::{
    sql_limit,
    tasks::{get_task, Task},
    timestamp, Database,
};
use crate::error::{AppError, Result};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSession {
    pub id: String,
    pub task_id: Option<String>,
    pub planned_min: Option<i64>,
    pub actual_min: i64,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub completed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishedFocusResult {
    pub session: FocusSession,
    pub task: Option<Task>,
}

const COLUMNS: &str = "id, task_id, planned_min, actual_min, started_at, ended_at, completed";

impl FocusSession {
    fn from_row(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            task_id: row.get(1)?,
            planned_min: row.get(2)?,
            actual_min: row.get(3)?,
            started_at: row.get(4)?,
            ended_at: row.get(5)?,
            completed: row.get(6)?,
        })
    }
}

async fn get_session(conn: &Connection, id: &str) -> Result<FocusSession> {
    let mut rows = conn
        .query(
            &format!("SELECT {COLUMNS} FROM focus_sessions WHERE id = ?"),
            [id],
        )
        .await?;
    FocusSession::from_row(
        rows.next()
            .await?
            .ok_or(AppError::NotFound("Sessão de foco"))?,
    )
}

impl Database {
    pub async fn start_focus_session(
        &self,
        task_id: Option<String>,
        planned_min: Option<i64>,
    ) -> Result<FocusSession> {
        if planned_min.is_some_and(|n| n < 0) {
            return Err(AppError::Validation(
                "Use zero ou mais minutos para o planejamento.".into(),
            ));
        }
        let id = Uuid::new_v4().to_string();
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        if let Some(task_id) = task_id.as_deref() {
            if get_task(&tx, task_id).await?.status == "todo" {
                tx.execute("UPDATE tasks SET status = 'doing' WHERE id = ?", [task_id])
                    .await?;
            }
        }
        tx.execute(
            "INSERT INTO focus_sessions (id, task_id, planned_min) VALUES (?, ?, ?)",
            params![id.as_str(), task_id, planned_min],
        )
        .await?;
        let session = get_session(&tx, &id).await?;
        tx.commit().await?;
        Ok(session)
    }

    pub async fn finish_focus_session(
        &self,
        id: &str,
        actual_min: i64,
        completed: bool,
    ) -> Result<FinishedFocusResult> {
        if actual_min < 0 {
            return Err(AppError::Validation(
                "Use zero ou mais minutos de foco.".into(),
            ));
        }
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let changed = tx
            .execute(
                "UPDATE focus_sessions SET actual_min = ?, completed = ?, ended_at = ?
            WHERE id = ? AND ended_at IS NULL",
                params![actual_min, completed, timestamp(Utc::now()), id],
            )
            .await?;
        let session = get_session(&tx, id).await?;
        if changed == 0 {
            return Err(AppError::Validation(
                "Esta sessão de foco já terminou.".into(),
            ));
        }
        let task = if let Some(task_id) = session.task_id.as_deref() {
            let mut task = get_task(&tx, task_id).await?;
            if actual_min > 0 {
                task.focus_minutes_spent = task
                    .focus_minutes_spent
                    .checked_add(actual_min)
                    .ok_or_else(|| {
                        AppError::Validation("O total de minutos excede o limite permitido.".into())
                    })?;
                tx.execute(
                    "UPDATE tasks SET focus_minutes_spent = ? WHERE id = ?",
                    params![task.focus_minutes_spent, task_id],
                )
                .await?;
            }
            Some(task)
        } else {
            None
        };
        tx.commit().await?;
        Ok(FinishedFocusResult { session, task })
    }

    pub async fn list_focus_sessions(&self, limit: Option<usize>) -> Result<Vec<FocusSession>> {
        let conn = self.conn.lock().await;
        let mut rows = conn.query(&format!("SELECT {COLUMNS} FROM focus_sessions ORDER BY started_at DESC, rowid DESC LIMIT ?"),
            [sql_limit(limit)]).await?;
        let mut sessions = Vec::new();
        while let Some(row) = rows.next().await? {
            sessions.push(FocusSession::from_row(row)?);
        }
        Ok(sessions)
    }
}
