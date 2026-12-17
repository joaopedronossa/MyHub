use super::{parse_time, patch, required, timestamp, Database};
use crate::error::{AppError, Result};
use libsql::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CALENDAR_ID: &str = "integrations.google.calendarId";
pub const SYNC_TOKEN: &str = "integrations.google.syncToken";
pub const LAST_SYNC: &str = "integrations.google.lastSyncedAt";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub id: String,
    pub external_id: Option<String>,
    pub source: String,
    pub calendar_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub start_at: String,
    pub end_at: String,
    pub all_day: bool,
    pub color: Option<String>,
    pub synced_at: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCalendarEventInput {
    pub title: String,
    pub description: Option<String>,
    pub start_at: String,
    pub end_at: String,
    #[serde(default)]
    pub all_day: bool,
    pub color: Option<String>,
    #[serde(default)]
    pub sync_to_google: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCalendarEventInput {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "patch")]
    pub description: Option<Option<String>>,
    pub start_at: Option<String>,
    pub end_at: Option<String>,
    pub all_day: Option<bool>,
    #[serde(default, deserialize_with = "patch")]
    pub color: Option<Option<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncSummary {
    pub upserted_count: usize,
    pub deleted_count: usize,
    pub synced_at: String,
    pub full_sync: bool,
}

fn interval(start: &str, end: &str) -> Result<(String, String)> {
    let start = timestamp(parse_time(start)?);
    let end = timestamp(parse_time(end)?);
    if end <= start {
        return Err(AppError::Validation(
            "Escolha um término após o início.".into(),
        ));
    }
    Ok((start, end))
}

impl CalendarEvent {
    pub fn new(input: CreateCalendarEventInput) -> Result<Self> {
        let (start_at, end_at) = interval(&input.start_at, &input.end_at)?;
        Ok(Self {
            id: Uuid::new_v4().to_string(),
            external_id: None,
            source: "local".into(),
            calendar_id: None,
            title: required(&input.title, "Informe um título para o evento.")?,
            description: input.description,
            start_at,
            end_at,
            all_day: input.all_day,
            color: input.color,
            synced_at: None,
        })
    }

    pub fn patched(mut self, input: UpdateCalendarEventInput) -> Result<Self> {
        if let Some(title) = input.title {
            self.title = required(&title, "Informe um título para o evento.")?
        }
        self.description = input.description.unwrap_or(self.description);
        self.color = input.color.unwrap_or(self.color);
        self.all_day = input.all_day.unwrap_or(self.all_day);
        (self.start_at, self.end_at) = interval(
            input.start_at.as_deref().unwrap_or(&self.start_at),
            input.end_at.as_deref().unwrap_or(&self.end_at),
        )?;
        Ok(self)
    }

    fn read(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            external_id: row.get(1)?,
            source: row.get(2)?,
            calendar_id: row.get(3)?,
            title: row.get(4)?,
            description: row.get(5)?,
            start_at: row.get(6)?,
            end_at: row.get(7)?,
            all_day: row.get::<i64>(8)? != 0,
            color: row.get(9)?,
            synced_at: row.get(10)?,
        })
    }
}

const FIELDS: &str =
    "id,external_id,source,calendar_id,title,description,start_at,end_at,all_day,color,synced_at";

async fn insert(conn: &Connection, e: &CalendarEvent) -> Result<()> {
    let sql = format!("INSERT INTO calendar_events ({FIELDS}) VALUES (?,?,?,?,?,?,?,?,?,?,?)
        ON CONFLICT(source,calendar_id,external_id) DO UPDATE SET
        title=excluded.title,description=excluded.description,start_at=excluded.start_at,
        end_at=excluded.end_at,all_day=excluded.all_day,color=excluded.color,synced_at=excluded.synced_at");
    conn.execute(
        &sql,
        params![
            e.id.as_str(),
            e.external_id.as_deref(),
            e.source.as_str(),
            e.calendar_id.as_deref(),
            e.title.as_str(),
            e.description.as_deref(),
            e.start_at.as_str(),
            e.end_at.as_str(),
            e.all_day,
            e.color.as_deref(),
            e.synced_at.as_deref()
        ],
    )
    .await?;
    Ok(())
}

impl Database {
    pub async fn list_calendar_events(
        &self,
        start_at: &str,
        end_at: &str,
    ) -> Result<Vec<CalendarEvent>> {
        let (start, end) = interval(start_at, end_at)?;
        let conn = self.conn.lock().await;
        let sql = format!(
            "SELECT {FIELDS} FROM calendar_events
             WHERE end_at > ?1 AND start_at < ?2 ORDER BY all_day DESC,start_at ASC,id"
        );
        let mut rows = conn.query(&sql, params![start, end]).await?;
        let mut events = Vec::new();
        while let Some(row) = rows.next().await? {
            events.push(CalendarEvent::read(row)?)
        }
        Ok(events)
    }

    pub async fn calendar_event(&self, id: &str) -> Result<CalendarEvent> {
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query(
                &format!("SELECT {FIELDS} FROM calendar_events WHERE id=?"),
                [id],
            )
            .await?;
        CalendarEvent::read(
            rows.next()
                .await?
                .ok_or(AppError::NotFound("Entrada da agenda"))?,
        )
    }

    pub async fn create_local_event(
        &self,
        input: CreateCalendarEventInput,
    ) -> Result<CalendarEvent> {
        self.create_calendar_event_record(CalendarEvent::new(input)?)
            .await
    }

    pub async fn create_calendar_event_record(
        &self,
        event: CalendarEvent,
    ) -> Result<CalendarEvent> {
        insert(&*self.conn.lock().await, &event).await?;
        Ok(event)
    }

    pub async fn update_calendar_event_record(&self, e: CalendarEvent) -> Result<CalendarEvent> {
        let sql = "UPDATE calendar_events SET title=?,description=?,start_at=?,end_at=?,
                   all_day=?,color=?,synced_at=? WHERE id=?";
        let changed = self
            .conn
            .lock()
            .await
            .execute(
                sql,
                params![
                    e.title.as_str(),
                    e.description.as_deref(),
                    e.start_at.as_str(),
                    e.end_at.as_str(),
                    e.all_day,
                    e.color.as_deref(),
                    e.synced_at.as_deref(),
                    e.id.as_str()
                ],
            )
            .await?;
        if changed == 0 {
            return Err(AppError::NotFound("Entrada da agenda"));
        }
        Ok(e)
    }

    pub async fn delete_calendar_event_record(&self, id: &str) -> Result<()> {
        if self
            .conn
            .lock()
            .await
            .execute("DELETE FROM calendar_events WHERE id=?", [id])
            .await?
            == 0
        {
            return Err(AppError::NotFound("Entrada da agenda"));
        }
        Ok(())
    }

    pub async fn apply_google_sync_batch(
        &self,
        calendar_id: &str,
        mut upserts: Vec<CalendarEvent>,
        deleted_external_ids: Vec<String>,
        next_sync_token: &str,
        synced_at: &str,
        full_sync: bool,
    ) -> Result<CalendarSyncSummary> {
        let conn = self.conn.lock().await;
        let tx = conn.transaction().await?;
        let mut deleted = 0;
        if full_sync {
            // Preserva IDs e deduplicação dos eventos ainda existentes após um 410.
            let ids = upserts
                .iter()
                .filter_map(|e| e.external_id.as_deref())
                .collect::<Vec<_>>();
            deleted += tx
                .execute(
                    "DELETE FROM calendar_events WHERE source='google' AND calendar_id=?
                 AND external_id NOT IN (SELECT value FROM json_each(?))",
                    params![calendar_id, serde_json::to_string(&ids)?],
                )
                .await?;
        }
        for event in &mut upserts {
            if event.source != "google"
                || event.calendar_id.as_deref() != Some(calendar_id)
                || event.external_id.is_none()
            {
                return Err(AppError::Validation("Evento de outra agenda.".into()));
            }
            event.synced_at = Some(synced_at.into());
            insert(&tx, event).await?;
        }
        for id in deleted_external_ids {
            deleted += tx.execute(
                "DELETE FROM calendar_events WHERE source='google' AND calendar_id=? AND external_id=?",
                params![calendar_id, id],
            ).await?;
        }
        // O cursor do Calendar não é uma credencial OAuth. Apenas esta transação pode gravá-lo.
        for (key, value) in [(SYNC_TOKEN, next_sync_token), (LAST_SYNC, synced_at)] {
            tx.execute(
                "INSERT OR REPLACE INTO app_settings(key,value_json,updated_at) VALUES (?,?,?)",
                params![key, serde_json::to_string(value)?, synced_at],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(CalendarSyncSummary {
            upserted_count: upserts.len(),
            deleted_count: deleted as usize,
            synced_at: synced_at.into(),
            full_sync,
        })
    }

    pub async fn clear_google_calendar(&self) -> Result<()> {
        let conn = self.conn.lock().await;
        let tx = conn.transaction().await?;
        tx.execute("DELETE FROM calendar_events WHERE source='google'", ())
            .await?;
        tx.execute(
            "DELETE FROM app_settings WHERE key IN (?,?)",
            [SYNC_TOKEN, LAST_SYNC],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
