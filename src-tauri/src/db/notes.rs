use chrono::Utc;
use libsql::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    fts_pattern, required, sql_limit,
    tasks::{insert_task, CreateTaskInput, Task, TaskContext, TaskKind, TaskPriority},
    timestamp, Database,
};
use crate::error::{AppError, Result};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub content: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub archived: bool,
    pub promoted_task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteInput {
    pub content: String,
    pub tags: Option<Vec<String>>,
    pub pinned: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteInput {
    pub content: Option<String>,
    pub tags: Option<Vec<String>>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PromoteNoteInput {
    pub title: Option<String>,
    pub next_action: Option<String>,
    pub context: Option<TaskContext>,
    pub subject: Option<String>,
    pub kind: Option<TaskKind>,
    pub priority: Option<TaskPriority>,
    pub due_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotedNoteResult {
    pub note: Note,
    pub task: Task,
}

const COLUMNS: &str =
    "id, content, tags_json, pinned, archived, promoted_task_id, created_at, updated_at";
const MISSING: AppError = AppError::NotFound("Nota");

impl Note {
    fn from_row(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            content: row.get(1)?,
            tags: serde_json::from_str(&row.get::<String>(2)?)?,
            pinned: row.get(3)?,
            archived: row.get(4)?,
            promoted_task_id: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    }
}

async fn get_note(conn: &Connection, id: &str) -> Result<Note> {
    let mut rows = conn
        .query(&format!("SELECT {COLUMNS} FROM notes WHERE id = ?"), [id])
        .await?;
    Note::from_row(rows.next().await?.ok_or(MISSING)?)
}

impl Database {
    pub async fn list_notes(
        &self,
        include_archived: bool,
        search: Option<String>,
        limit: Option<usize>,
    ) -> Result<Vec<Note>> {
        let conn = self.conn.lock().await;
        let sql = format!("SELECT {COLUMNS} FROM notes WHERE (?1 OR archived = 0)");
        let order = "ORDER BY pinned DESC, created_at DESC, rowid DESC LIMIT ?2";
        let mut rows = match search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(query) => {
                let pattern = fts_pattern(query);
                if pattern.is_empty() {
                    return Ok(Vec::new());
                }
                conn.query(
                    &format!(
                        "{sql} AND id IN (SELECT entity_id FROM search_index
                    WHERE search_index MATCH ?3 AND entity_type = 'note') {order}"
                    ),
                    params![include_archived, sql_limit(limit), pattern],
                )
                .await?
            }
            None => {
                conn.query(
                    &format!("{sql} {order}"),
                    params![include_archived, sql_limit(limit)],
                )
                .await?
            }
        };
        let mut notes = Vec::new();
        while let Some(row) = rows.next().await? {
            notes.push(Note::from_row(row)?);
        }
        Ok(notes)
    }

    pub async fn create_note(&self, input: CreateNoteInput) -> Result<Note> {
        let content = required(&input.content, "Escreva algo para salvar a nota.")?;
        let id = Uuid::new_v4().to_string();
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO notes (id, content, tags_json, pinned) VALUES (?, ?, ?, ?)",
            params![
                id.as_str(),
                content,
                serde_json::to_string(&input.tags.unwrap_or_default())?,
                input.pinned.unwrap_or(false)
            ],
        )
        .await?;
        get_note(&conn, &id).await
    }

    pub async fn update_note(&self, id: &str, input: UpdateNoteInput) -> Result<Note> {
        let content = input
            .content
            .map(|s| required(&s, "Escreva algo para salvar a nota."))
            .transpose()?;
        let tags = input.tags.as_ref().map(serde_json::to_string).transpose()?;
        let conn = self.conn.lock().await;
        let changed = conn.execute("UPDATE notes SET content = coalesce(?, content), tags_json = coalesce(?, tags_json),
            pinned = coalesce(?, pinned), archived = coalesce(?, archived), updated_at = ? WHERE id = ?",
            params![content, tags, input.pinned, input.archived, timestamp(Utc::now()), id]).await?;
        if changed == 0 {
            return Err(MISSING);
        }
        get_note(&conn, id).await
    }

    pub async fn delete_note(&self, id: &str) -> Result<()> {
        if self
            .conn
            .lock()
            .await
            .execute("DELETE FROM notes WHERE id = ?", [id])
            .await?
            == 0
        {
            return Err(MISSING);
        }
        Ok(())
    }

    pub async fn promote_note_to_task(
        &self,
        id: &str,
        input: PromoteNoteInput,
    ) -> Result<PromotedNoteResult> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let note = get_note(&tx, id).await?;
        if note.promoted_task_id.is_some() {
            return Err(AppError::Validation(
                "Esta nota já está vinculada a uma tarefa.".into(),
            ));
        }
        let title = input.title.unwrap_or_else(|| {
            note.content
                .trim()
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(120)
                .collect()
        });
        let task = insert_task(
            &tx,
            CreateTaskInput {
                title,
                next_action: input.next_action,
                context: input.context,
                subject: input.subject,
                kind: input.kind,
                priority: input.priority,
                due_at: input.due_at,
                ..Default::default()
            },
        )
        .await?;
        tx.execute(
            "UPDATE notes SET promoted_task_id = ?, updated_at = ? WHERE id = ?",
            params![task.id.as_str(), timestamp(Utc::now()), id],
        )
        .await?;
        let note = get_note(&tx, id).await?;
        tx.commit().await?;
        Ok(PromotedNoteResult { note, task })
    }
}
