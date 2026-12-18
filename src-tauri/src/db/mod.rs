use std::{collections::BTreeMap, path::PathBuf, time::Duration};

use chrono::{DateTime, SecondsFormat, Utc};
use libsql::{params, Builder, Connection, TransactionBehavior};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use tauri::Manager;
use tokio::sync::Mutex;

use crate::error::{AppError, Result};

pub mod backup;
pub mod calendar;
pub mod focus;
pub mod games;
pub mod media;
pub mod notes;
pub mod notifications;
pub mod quick_capture;
pub mod spotify;
pub mod tasks;
pub mod turso;

#[cfg(test)]
mod tests;

const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("migrations.sql")),
    (2, include_str!("migrations_v2.sql")),
    (3, include_str!("migrations_v3.sql")),
];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseMode {
    Local,
    Replica,
}

struct DbHandle {
    conn: Connection,
    _db: libsql::Database,
    replica: Option<std::sync::Arc<turso::Replica>>,
}

impl DbHandle {
    fn mode(&self) -> DatabaseMode {
        if self.replica.is_some() {
            DatabaseMode::Replica
        } else {
            DatabaseMode::Local
        }
    }
}

impl std::ops::Deref for DbHandle {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

pub struct Database {
    // A transação pertence à conexão SQLite. Mantenha o lock até o fim da
    // operação, inclusive em leituras, para não observar dados sem commit.
    conn: Mutex<DbHandle>,
    path: PathBuf,
    turso_sync_lock: Mutex<()>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthInfo {
    pub ok: bool,
    pub app_version: &'static str,
    pub schema_version: i64,
    pub db_path: PathBuf,
    pub mode: DatabaseMode,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub entity_type: String,
    pub entity_id: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub subject: Option<String>,
}

pub fn appdata_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|s| !s.is_empty())
        .map(|base| PathBuf::from(base).join("MyHub").join("myhub.db"))
}

pub fn default_path(app: &tauri::AppHandle) -> tauri::Result<PathBuf> {
    if let Some(path) = appdata_path() {
        return Ok(path);
    }
    Ok(app.path().app_data_dir()?.join("myhub.db"))
}

async fn schema_version(conn: &Connection) -> Result<i64> {
    let mut rows = conn
        .query("SELECT coalesce(max(version), 0) FROM _migrations", ())
        .await?;
    Ok(rows.next().await?.ok_or(AppError::Schema)?.get(0)?)
}

async fn migrate(conn: &Connection) -> Result<()> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    tx.execute(
        "CREATE TABLE IF NOT EXISTS _migrations (
            version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
        (),
    )
    .await?;
    let current = schema_version(&tx).await?;
    if current > MIGRATIONS.last().map_or(0, |m| m.0) {
        return Err(AppError::Schema);
    }
    for &(version, sql) in MIGRATIONS {
        if version > current {
            tx.execute_batch(sql).await?;
            tx.execute("INSERT INTO _migrations(version) VALUES (?)", [version])
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

impl Database {
    pub async fn open_local(path: PathBuf) -> Result<Self> {
        Ok(Self {
            conn: Mutex::new(Self::local_handle(&path).await?),
            path,
            turso_sync_lock: Mutex::new(()),
        })
    }

    async fn local_handle(path: &std::path::Path) -> Result<DbHandle> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let db = Builder::new_local(path).build().await?;
        let conn = db.connect()?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .await?;
        migrate(&conn).await?;
        games::upgrade_insecure_game_covers(&conn).await?;
        Ok(DbHandle {
            conn,
            _db: db,
            replica: None,
        })
    }

    pub async fn health_info(&self) -> Result<HealthInfo> {
        let handle = self.conn.lock().await;
        Ok(HealthInfo {
            ok: true,
            app_version: env!("CARGO_PKG_VERSION"),
            schema_version: schema_version(&handle).await?,
            db_path: self.path.clone(),
            mode: handle.mode(),
        })
    }

    pub async fn get_setting(&self, key: &str) -> Result<Option<Value>> {
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query("SELECT value_json FROM app_settings WHERE key = ?", [key])
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some(serde_json::from_str(&row.get::<String>(0)?)?)),
            None => Ok(None),
        }
    }

    pub async fn setting_string(&self, key: &str) -> Result<Option<String>> {
        self.get_setting(key)
            .await?
            .map(serde_json::from_value)
            .transpose()
            .map_err(Into::into)
    }

    pub async fn set_setting(&self, key: &str, value: &Value) -> Result<()> {
        if key.trim().is_empty()
            || key.starts_with("integrations.turso.")
            || sensitive_key(key)
            || contains_credentials(value)
        {
            return Err(AppError::InvalidSetting);
        }
        let updated_at = timestamp(Utc::now());
        self.conn
            .lock()
            .await
            .execute(
                "INSERT INTO app_settings(key, value_json, updated_at) VALUES (?, ?, ?)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
                     updated_at = excluded.updated_at",
                params![key, serde_json::to_string(value)?, updated_at],
            )
            .await?;
        Ok(())
    }

    pub async fn list_settings(&self) -> Result<BTreeMap<String, Value>> {
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query("SELECT key, value_json FROM app_settings", ())
            .await?;
        let mut settings = BTreeMap::new();
        while let Some(row) = rows.next().await? {
            settings.insert(row.get(0)?, serde_json::from_str(&row.get::<String>(1)?)?);
        }
        Ok(settings)
    }

    pub async fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>> {
        let pattern = fts_pattern(query);
        if pattern.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query(
                "SELECT entity_type, entity_id, title, body, subject
                 FROM search_index WHERE search_index MATCH ? ORDER BY rank LIMIT ?",
                params![pattern, limit.min(100) as i64],
            )
            .await?;
        let mut results = Vec::new();
        while let Some(row) = rows.next().await? {
            results.push(SearchResult {
                entity_type: row.get(0)?,
                entity_id: row.get(1)?,
                title: row.get(2)?,
                body: row.get(3)?,
                subject: row.get(4)?,
            });
        }
        Ok(results)
    }
}

fn fts_pattern(query: &str) -> String {
    // Cada termo é um prefixo literal, inclusive AND, OR, NOT e NEAR.
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .take(32)
        .map(|term| format!(r#""{}"*"#, term.chars().take(128).collect::<String>()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn required(value: &str, message: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::Validation(message.into()));
    }
    Ok(value.to_owned())
}

// Ausente mantém o valor. Um null explícito limpa a coluna.
fn patch<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

pub(crate) fn timestamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_time(value: &str) -> Result<DateTime<Utc>> {
    value
        .parse()
        .map_err(|_| AppError::Validation("Informe a data e a hora com o fuso horário.".into()))
}

fn sql_limit(limit: Option<usize>) -> i64 {
    limit.and_then(|n| i64::try_from(n).ok()).unwrap_or(-1)
}

// Defesa adicional contra o envio acidental de credenciais via IPC.
// As integrações devem manter os segredos exclusivamente no keyring do Rust.
fn sensitive_key(key: &str) -> bool {
    let normalized = key
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "senha",
        "apikey",
        "tursokey",
        "credential",
        "authorization",
        "privatekey",
        "cursor",
        "integrationsturso",
    ]
    .iter()
    .any(|word| normalized.contains(word))
}

fn contains_credentials(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields
            .iter()
            .any(|(key, value)| sensitive_key(key) || contains_credentials(value)),
        Value::Array(values) => values.iter().any(contains_credentials),
        _ => false,
    }
}
