use super::{timestamp, Database};
use crate::error::{AppError, Result};
use chrono::{DateTime, Duration, Utc};
use libsql::params;
use serde::{Deserialize, Serialize};

pub const CONFIG: &str = "notifications.config";

#[derive(Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationConfig {
    pub enabled: bool,
    pub task_reminders: bool,
    pub event_lead_min: i64,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            task_reminders: true,
            event_lead_min: 15,
        }
    }
}

impl NotificationConfig {
    pub(super) fn validate(&self) -> Result<()> {
        if !(5..=120).contains(&self.event_lead_min) {
            return Err(AppError::Validation(
                "Escolha uma antecedência de 5 a 120 minutos.".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DueReminder {
    pub entity_type: String,
    pub entity_id: String,
    pub reminder_key: String,
    pub title: String,
    pub body: String,
}

impl Database {
    pub async fn notification_settings(&self) -> Result<NotificationConfig> {
        let config: NotificationConfig = self
            .get_setting(CONFIG)
            .await?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        config.validate()?;
        Ok(config)
    }

    pub async fn update_notification_settings(
        &self,
        config: NotificationConfig,
    ) -> Result<NotificationConfig> {
        config.validate()?;
        self.set_setting(CONFIG, &serde_json::to_value(&config)?)
            .await?;
        Ok(config)
    }

    pub async fn collect_due_reminders(
        &self,
        now: DateTime<Utc>,
        config: &NotificationConfig,
    ) -> Result<Vec<DueReminder>> {
        if !config.enabled {
            return Ok(Vec::new());
        }
        config.validate()?;
        let conn = self.conn.lock().await;
        let sql = "WITH due(entity_type,entity_id,reminder_key,title,body) AS (
            SELECT 'task',id,CASE WHEN due_at<=?2 THEN '2h' ELSE '24h' END,
                CASE WHEN due_at<=?2 THEN 'Em menos de 2 horas'
                     WHEN kind='entrega' THEN 'Entrega amanhã' ELSE 'Prova amanhã' END,title
            FROM tasks WHERE ?4 AND status!='done' AND kind IN ('entrega','prova') AND due_at>?1 AND due_at<=?3
            UNION ALL
            SELECT 'calendar_event',id,?5,'Compromisso em breve',title
            FROM calendar_events WHERE all_day=0 AND start_at>?1 AND start_at<=?6
        ) SELECT * FROM due WHERE NOT EXISTS (
            SELECT 1 FROM notification_log log WHERE log.entity_type=due.entity_type
            AND log.entity_id=due.entity_id AND log.reminder_key=due.reminder_key
        )";
        let mut rows = conn
            .query(
                sql,
                params![
                    timestamp(now),
                    timestamp(now + Duration::hours(2)),
                    timestamp(now + Duration::hours(24)),
                    config.task_reminders,
                    format!("{}m", config.event_lead_min),
                    timestamp(now + Duration::minutes(config.event_lead_min))
                ],
            )
            .await?;
        let mut due = Vec::new();
        while let Some(row) = rows.next().await? {
            due.push(DueReminder {
                entity_type: row.get(0)?,
                entity_id: row.get(1)?,
                reminder_key: row.get(2)?,
                title: row.get(3)?,
                body: row.get(4)?,
            })
        }
        Ok(due)
    }

    pub async fn mark_reminder_fired(
        &self,
        entity_type: &str,
        entity_id: &str,
        reminder_key: &str,
        fired_at: &str,
    ) -> Result<bool> {
        let inserted = self.conn.lock().await.execute(
            "INSERT OR IGNORE INTO notification_log(entity_type,entity_id,reminder_key,fired_at)
             VALUES (?,?,?,?)",
            params![entity_type, entity_id, reminder_key, fired_at],
        ).await?;
        Ok(inserted == 1)
    }
}
