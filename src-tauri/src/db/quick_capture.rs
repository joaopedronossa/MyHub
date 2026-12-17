use chrono::{Duration, Local, Timelike};
use libsql::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    notes::{CreateNoteInput, Note},
    parse_time, required,
    tasks::{CreateTaskInput, Task, TaskContext, TaskKind, TaskPriority},
    timestamp, Database,
};
use crate::error::{AppError, Result};

#[derive(Debug, Default)]
pub struct ParsedQuickTask {
    pub title: String,
    pub context: Option<TaskContext>,
    pub priority: Option<TaskPriority>,
    pub subject: Option<String>,
    pub kind: Option<TaskKind>,
}

pub fn parse_quick_task(raw: &str) -> ParsedQuickTask {
    let mut task = ParsedQuickTask::default();
    let mut words = Vec::new();
    for token in raw.split_whitespace() {
        match token.to_lowercase().as_str() {
            "@faculdade" => task.context = Some(TaskContext::Faculdade),
            "@trabalho" => task.context = Some(TaskContext::Trabalho),
            "@pessoal" => task.context = Some(TaskContext::Pessoal),
            "!alta" => task.priority = Some(TaskPriority::Alta),
            "!media" | "!média" => task.priority = Some(TaskPriority::Media),
            "!baixa" => task.priority = Some(TaskPriority::Baixa),
            "/tarefa" => task.kind = Some(TaskKind::Tarefa),
            "/prova" => task.kind = Some(TaskKind::Prova),
            "/entrega" => task.kind = Some(TaskKind::Entrega),
            _ => match token.strip_prefix('#') {
                Some(tag)
                    if !tag.is_empty()
                        && tag
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) =>
                {
                    task.subject = Some(tag.to_owned());
                }
                _ => words.push(token),
            },
        }
    }
    task.title = words.join(" ");
    task
}

#[derive(Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum QuickCaptureInput {
    Task {
        text: String,
        next_action: Option<String>,
        due_at: Option<String>,
    },
    Note {
        text: String,
    },
    Event {
        text: String,
        start_at: Option<String>,
        end_at: Option<String>,
        all_day: Option<bool>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEvent {
    pub id: String,
    pub source: &'static str,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum QuickCaptureResult {
    Task { task: Task },
    Note { note: Note },
    Event { event: LocalEvent },
}

impl Database {
    pub async fn quick_capture_submit(
        &self,
        input: QuickCaptureInput,
    ) -> Result<QuickCaptureResult> {
        match input {
            QuickCaptureInput::Task {
                text,
                next_action,
                due_at,
            } => {
                let parsed = parse_quick_task(&text);
                let task = self
                    .create_task(CreateTaskInput {
                        title: parsed.title,
                        next_action,
                        due_at,
                        context: parsed.context,
                        priority: parsed.priority,
                        kind: parsed.kind,
                        subject: parsed.subject,
                        ..Default::default()
                    })
                    .await?;
                Ok(QuickCaptureResult::Task { task })
            }
            QuickCaptureInput::Note { text } => {
                let note = self
                    .create_note(CreateNoteInput {
                        content: text,
                        ..Default::default()
                    })
                    .await?;
                Ok(QuickCaptureResult::Note { note })
            }
            QuickCaptureInput::Event {
                text,
                start_at,
                end_at,
                all_day,
            } => {
                let title = required(&text, "Informe um título para o evento.")?;
                let start = match start_at {
                    Some(value) => parse_time(&value)?,
                    None => {
                        let now = Local::now();
                        now.to_utc()
                            + Duration::seconds(
                                3600 - i64::from(now.num_seconds_from_midnight() % 3600),
                            )
                            - Duration::nanoseconds(i64::from(now.nanosecond()))
                    }
                };
                let end = match end_at {
                    Some(value) => parse_time(&value)?,
                    None => start
                        .checked_add_signed(Duration::hours(1))
                        .ok_or_else(|| AppError::Validation("Data de término inválida.".into()))?,
                };
                if end.timestamp_millis() <= start.timestamp_millis() {
                    return Err(AppError::Validation(
                        "Escolha um término após o início do evento.".into(),
                    ));
                }
                let event = LocalEvent {
                    id: Uuid::new_v4().to_string(),
                    source: "local",
                    title,
                    start_at: timestamp(start),
                    end_at: timestamp(end),
                    all_day: all_day.unwrap_or(false),
                };
                self.conn
                    .lock()
                    .await
                    .execute(
                        "INSERT INTO calendar_events (id, source, title, start_at, end_at, all_day)
                    VALUES (?, ?, ?, ?, ?, ?)",
                        params![
                            event.id.as_str(),
                            event.source,
                            event.title.as_str(),
                            event.start_at.as_str(),
                            event.end_at.as_str(),
                            event.all_day
                        ],
                    )
                    .await?;
                Ok(QuickCaptureResult::Event { event })
            }
        }
    }
}
