use super::{
    contains_credentials, notifications, parse_time, schema_version, sensitive_key, timestamp,
    Database, MIGRATIONS,
};
use crate::error::{AppError, Result};
use chrono::{Local, Utc};
use heck::ToLowerCamelCase;
use libsql::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

const MAX_BYTES: usize = 25 * 1024 * 1024;
pub(super) type Record = BTreeMap<String, Value>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCounts {
    tasks: usize,
    calendar_events: usize,
    media_items: usize,
    games: usize,
    spotify_tracks: usize,
    notes: usize,
    focus_sessions: usize,
    settings: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportResult {
    pub json: String,
    pub suggested_filename: String,
    pub counts: BackupCounts,
    pub exported_at: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupImportMode {
    Merge,
    Replace,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportSummary {
    pub mode: BackupImportMode,
    pub counts: BackupCounts,
    pub imported_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupPayload {
    format_version: u32,
    app_version: String,
    schema_version: i64,
    exported_at: String,
    tasks: Vec<Record>,
    calendar_events: Vec<Record>,
    media_items: Vec<Record>,
    games: Vec<Record>,
    spotify_tracks: Vec<Record>,
    notes: Vec<Record>,
    focus_sessions: Vec<Record>,
    settings: BTreeMap<String, Value>,
}

impl BackupPayload {
    fn counts(&self) -> BackupCounts {
        BackupCounts {
            tasks: self.tasks.len(),
            calendar_events: self.calendar_events.len(),
            media_items: self.media_items.len(),
            games: self.games.len(),
            spotify_tracks: self.spotify_tracks.len(),
            notes: self.notes.len(),
            focus_sessions: self.focus_sessions.len(),
            settings: self.settings.len(),
        }
    }
}

fn invalid() -> AppError {
    AppError::Validation("Confira se o arquivo é um backup JSON completo do MyHub.".into())
}

fn check_size(json: &str) -> Result<()> {
    if json.len() > MAX_BYTES {
        return Err(AppError::Validation(
            "O backup excede o limite de 25 MiB.".into(),
        ));
    }
    Ok(())
}

fn portable(key: &str, value: &Value) -> bool {
    let key = key.trim().to_ascii_lowercase();
    !key.is_empty()
        && (!key.starts_with("integrations.") || key == super::media::USERNAME)
        && !sensitive_key(&key)
        && !contains_credentials(value)
}

pub(super) async fn settings(conn: &Connection) -> Result<BTreeMap<String, Value>> {
    let mut rows = conn
        .query("SELECT key,value_json FROM app_settings ORDER BY key", ())
        .await?;
    let mut out = BTreeMap::new();
    while let Some(row) = rows.next().await? {
        let key: String = row.get(0)?;
        let value = serde_json::from_str(&row.get::<String>(1)?)?;
        if portable(&key, &value) {
            out.insert(key, value);
        }
    }
    Ok(out)
}

pub(super) async fn write_setting(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings(key,value_json,updated_at) VALUES (?,?,?)
         ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
        params![key, value.to_string(), timestamp(Utc::now())],
    ).await?;
    Ok(())
}

// A primeira coluna é a chave primária. Somente estes identificadores estáticos
// entram no SQL. Nomes e valores vindos do arquivo nunca são interpolados.
pub(super) struct Table {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub external: &'static [&'static str],
    validate_types: fn(&Record) -> bool,
}

macro_rules! table {
    ($name:ident, [$($external:ident),*], { $($field:ident: $ty:ty),+ $(,)? }) => {
        Table {
            name: stringify!($name),
            columns: &[$(stringify!($field)),+],
            external: &[$(stringify!($external)),*],
            validate_types: |row| {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                #[allow(dead_code)]
                struct Fields { $($field: $ty),+ }
                serde_json::from_value::<Fields>(serde_json::json!(row)).is_ok()
            },
        }
    };
}

type Text = Option<String>;
type Number = Option<i64>;
pub(super) const TABLES: [Table; 7] = [
    table!(tasks, [], {
        id: String, title: String, next_action: Text, context: String, subject: Text,
        kind: String, priority: String, status: String, due_at: Text, estimate_min: Number,
        focus_minutes_spent: i64, created_at: String, completed_at: Text
    }),
    table!(calendar_events, [source, calendar_id, external_id], {
        id: String, external_id: Text, source: String, calendar_id: Text, title: String,
        description: Text, start_at: String, end_at: String, all_day: bool, color: Text, synced_at: Text
    }),
    table!(media_items, [source, kind, external_id], {
        id: String, kind: String, status: String, title: String, creator: Text, external_id: Text,
        cover_url: Text, progress_current: i64, progress_total: Number, season_current: Number,
        rating: Option<f64>, source: String, updated_at: String, year: Number, watched_at: Text,
        rewatch: bool, external_url: Text
    }),
    table!(games, [source, external_id], {
        id: String, source: String, external_id: Text, title: String, platform: Text, status: String,
        status_manual: bool, cover_url: Text, external_url: Text, playtime_minutes: i64,
        playtime_recent_minutes: i64, achievements_unlocked: Number, achievements_total: Number,
        gamerscore_current: Number, gamerscore_total: Number, rating: Option<f64>, last_played_at: Text,
        updated_at: String
    }),
    table!(spotify_tracks, [], {
        played_at: String, track_id: String, title: String, artist: String, album: Text,
        cover_url: Text, duration_ms: Number
    }),
    table!(notes, [], {
        id: String, content: String, tags_json: String, pinned: bool, archived: bool,
        promoted_task_id: Text, created_at: String, updated_at: String
    }),
    table!(focus_sessions, [], {
        id: String, task_id: Text, planned_min: Number, actual_min: i64,
        started_at: String, ended_at: Text, completed: bool
    }),
];

pub(super) const SETTINGS: Table = table!(app_settings, [], {key: String, value_json: String});

impl Table {
    pub fn primary(&self) -> String {
        self.columns[0].to_lower_camel_case()
    }

    pub fn identity(&self, row: &Record) -> String {
        let parts: Vec<_> = self
            .external
            .iter()
            .map(|k| &row[&k.to_lower_camel_case()])
            .collect();
        if parts.is_empty() || parts.iter().any(|v| v.is_null()) {
            row[&self.primary()].to_string()
        } else {
            serde_json::json!(parts).to_string()
        }
    }

    pub fn validate(&self, records: &[Record]) -> Result<()> {
        let primary = self.primary();
        let mut ids = HashSet::new();
        let mut identities = HashSet::new();
        for row in records {
            if row.len() != self.columns.len()
                || !(self.validate_types)(row)
                || row[&primary].as_str().is_none_or(|id| id.trim().is_empty())
                || !ids.insert(&row[&primary])
                || !identities.insert(self.identity(row))
            {
                return Err(invalid());
            }
            if let Some(Value::String(tags)) = row.get("tagsJson") {
                serde_json::from_str::<Vec<String>>(tags).map_err(|_| invalid())?;
            }
        }
        Ok(())
    }

    pub async fn read(&self, conn: &Connection) -> Result<Vec<Record>> {
        if self.name == SETTINGS.name {
            return Ok(settings(conn)
                .await?
                .into_iter()
                .map(|(key, value)| {
                    Record::from([
                        ("key".into(), Value::String(key)),
                        ("valueJson".into(), Value::String(value.to_string())),
                    ])
                })
                .collect());
        }
        let sql = format!(
            "SELECT {} FROM {} ORDER BY {}",
            self.columns.join(","),
            self.name,
            self.columns[0]
        );
        let mut rows = conn.query(&sql, ()).await?;
        let mut records = Vec::new();
        let names: Vec<_> = self
            .columns
            .iter()
            .map(|c| c.to_lower_camel_case())
            .collect();
        while let Some(row) = rows.next().await? {
            let mut record = Record::new();
            for (i, name) in names.iter().enumerate() {
                let value = match row.get_value(i as i32)? {
                    libsql::Value::Null => Value::Null,
                    libsql::Value::Text(s) => Value::String(s),
                    libsql::Value::Integer(n)
                        if matches!(
                            self.columns[i],
                            "pinned"
                                | "archived"
                                | "all_day"
                                | "completed"
                                | "rewatch"
                                | "status_manual"
                        ) =>
                    {
                        Value::Bool(n != 0)
                    }
                    libsql::Value::Integer(n) => n.into(),
                    libsql::Value::Real(x) => x.into(),
                    libsql::Value::Blob(_) => return Err(invalid()),
                };
                record.insert(name.clone(), value);
            }
            records.push(record);
        }
        Ok(records)
    }

    pub async fn insert(&self, conn: &Connection, records: &[Record], merge: bool) -> Result<()> {
        if records.is_empty() {
            return Ok(());
        }
        let select = self
            .columns
            .iter()
            .map(|c| format!("json_extract(value,'$.{}')", c.to_lower_camel_case()))
            .collect::<Vec<_>>()
            .join(",");
        let mut sql = format!(
            "INSERT INTO {} ({}) SELECT {select} FROM json_each(?) WHERE 1",
            self.name,
            self.columns.join(",")
        );
        if merge {
            let updates = self.columns[1..]
                .iter()
                .map(|c| format!("{c}=excluded.{c}"))
                .collect::<Vec<_>>()
                .join(",");
            // Se o provedor identifica a mesma entrada com outro UUID, manter o UUID local.
            if !self.external.is_empty() {
                sql.push_str(&format!(
                    " ON CONFLICT({}) DO UPDATE SET {updates}",
                    self.external.join(",")
                ));
            }
            sql.push_str(&format!(
                " ON CONFLICT({}) DO UPDATE SET {updates}",
                self.columns[0]
            ));
        }
        for batch in records.chunks(100) {
            conn.execute(&sql, [serde_json::to_string(batch)?]).await?;
        }
        Ok(())
    }
}

impl Database {
    pub async fn export_backup_json(&self) -> Result<BackupExportResult> {
        let now = Utc::now();
        let payload = {
            let handle = self.conn.lock().await;
            let tx = handle.transaction().await?;
            let payload = BackupPayload {
                format_version: 1,
                app_version: env!("CARGO_PKG_VERSION").into(),
                schema_version: schema_version(&tx).await?,
                exported_at: timestamp(now),
                tasks: TABLES[0].read(&tx).await?,
                calendar_events: TABLES[1].read(&tx).await?,
                media_items: TABLES[2].read(&tx).await?,
                games: TABLES[3].read(&tx).await?,
                spotify_tracks: TABLES[4].read(&tx).await?,
                notes: TABLES[5].read(&tx).await?,
                focus_sessions: TABLES[6].read(&tx).await?,
                settings: settings(&tx).await?,
            };
            tx.commit().await?;
            payload
        };
        let json = serde_json::to_string_pretty(&payload)?;
        check_size(&json)?;
        Ok(BackupExportResult {
            json,
            suggested_filename: format!(
                "myhub-backup-{}.json",
                now.with_timezone(&Local).date_naive()
            ),
            counts: payload.counts(),
            exported_at: payload.exported_at,
        })
    }

    pub async fn import_backup_json(
        &self,
        json: &str,
        mode: BackupImportMode,
    ) -> Result<BackupImportSummary> {
        check_size(json)?;
        let data: BackupPayload = serde_json::from_str(json).map_err(|_| invalid())?;
        if data.format_version != 1 || Some(data.schema_version) != MIGRATIONS.last().map(|m| m.0) {
            return Err(AppError::Validation(
                "Esta versão de backup não é compatível com o MyHub.".into(),
            ));
        }
        parse_time(&data.exported_at)?;
        for (key, value) in &data.settings {
            if !portable(key, value) {
                return Err(AppError::InvalidSetting);
            }
            if key == notifications::CONFIG {
                serde_json::from_value::<notifications::NotificationConfig>(value.clone())
                    .map_err(|_| AppError::InvalidSetting)?
                    .validate()?;
            }
        }
        let groups = [
            &data.tasks,
            &data.calendar_events,
            &data.media_items,
            &data.games,
            &data.spotify_tracks,
            &data.notes,
            &data.focus_sessions,
        ];
        for (table, rows) in TABLES.iter().zip(groups) {
            table.validate(rows)?;
        }

        let handle = self.conn.lock().await;
        let tx = handle
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        if mode == BackupImportMode::Replace {
            tx.execute_batch(
                "DELETE FROM focus_sessions; DELETE FROM notes; DELETE FROM tasks;
                DELETE FROM calendar_events; DELETE FROM media_items; DELETE FROM games;
                DELETE FROM spotify_tracks; DELETE FROM search_index;",
            )
            .await?;
            for key in settings(&tx).await?.keys() {
                tx.execute("DELETE FROM app_settings WHERE key=?", [key.as_str()])
                    .await?;
            }
        }
        // As triggers da migração 1 atualizam o FTS na própria transação.
        for (table, rows) in TABLES.iter().zip(groups) {
            table
                .insert(&tx, rows, mode == BackupImportMode::Merge)
                .await?;
        }
        if mode == BackupImportMode::Merge {
            // As triggers não alcançam itens locais ausentes do arquivo. Reconstruir
            // aqui também elimina entradas órfãs ou repetidas de uma base antiga.
            tx.execute_batch(
                "DELETE FROM search_index;
                 INSERT INTO search_index(entity_type, entity_id, title, body, subject)
                    SELECT 'task', id, title, next_action, subject FROM tasks;
                 INSERT INTO search_index(entity_type, entity_id, body)
                    SELECT 'note', id, content FROM notes;",
            )
            .await?;
        }
        for (key, value) in &data.settings {
            write_setting(&tx, key, value).await?;
        }
        tx.commit().await?;
        Ok(BackupImportSummary {
            mode,
            counts: data.counts(),
            imported_at: timestamp(Utc::now()),
        })
    }
}
