use super::{
    backup::{write_setting, Record, Table, SETTINGS, TABLES},
    migrate, timestamp, Database, DatabaseMode,
};
use crate::{
    error::{AppError, Result},
    integrations::secrets::{SecretStore, TURSO_AUTH_TOKEN},
};
use chrono::Utc;
use libsql::{Builder, Connection, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::time::timeout;

const URL: &str = "integrations.turso.url";
const LAST_SYNC: &str = "integrations.turso.lastSyncedAt";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TursoStatus {
    pub configured: bool,
    pub connected: bool,
    pub mode: DatabaseMode,
    pub url: Option<String>,
    pub last_synced_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TursoSyncSummary {
    pub synced_at: String,
    pub mode: DatabaseMode,
}

pub fn validate_turso_url(raw: &str) -> Result<String> {
    let invalid = || {
        AppError::Validation(
            "Informe o endereço do banco Turso com libsql:// ou https://, sem credenciais.".into(),
        )
    };
    let host = raw
        .strip_prefix("libsql://")
        .or_else(|| raw.strip_prefix("https://"))
        .ok_or_else(invalid)?;
    let host = host.strip_suffix('/').unwrap_or(host);
    if host.is_empty()
        || host.contains(['/', '\\', '@', '?', '#', '%'])
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
        || host.ends_with(':')
    {
        return Err(invalid());
    }
    // https força a validação DNS/IP inclusive para o esquema não especial libsql.
    let url = url::Url::parse(&format!("https://{host}")).map_err(|_| invalid())?;
    if let Some(domain) = url.domain() {
        if domain.len() > 253
            || domain.split('.').any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(invalid());
        }
    }
    Ok(format!(
        "{}://{}",
        raw.split_once(':').ok_or_else(invalid)?.0,
        url.authority()
    ))
}

fn check_token(token: &str) -> Result<()> {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(AppError::Validation(
            "Informe um token válido do Turso.".into(),
        ));
    }
    Ok(())
}

fn connection_error() -> AppError {
    AppError::Validation("Não foi possível sincronizar o Turso. Confira a conexão, o endereço e o token. Seus dados locais continuam disponíveis.".into())
}

// Uma réplica libSQL encaminha as escritas ao servidor. Seu WAL nunca deve
// substituir o banco de trabalho, que continua gravável inclusive sem rede.
pub(super) struct Replica {
    db: libsql::Database,
    _dir: tempfile::TempDir,
}

impl Replica {
    async fn open(path: &Path, url: &str, token: &str) -> Result<Arc<Self>> {
        check_token(token)?;
        let dir = tempfile::Builder::new()
            .prefix(".turso-")
            .tempdir_in(path.parent().ok_or(AppError::Schema)?)?;
        let db =
            Builder::new_remote_replica(dir.path().join("replica.db"), url.into(), token.into())
                .read_your_writes(false)
                .build()
                .await?;
        db.sync().await?;
        let conn = db.connect()?;
        migrate(&conn).await?;
        db.sync().await?;
        Ok(Arc::new(Self { db, _dir: dir }))
    }
}

async fn read_string(conn: &Connection, key: &str) -> Result<Option<String>> {
    let mut rows = conn
        .query("SELECT value_json FROM app_settings WHERE key=?", [key])
        .await?;
    match rows.next().await? {
        Some(row) => Ok(Some(serde_json::from_str(&row.get::<String>(0)?)?)),
        None => Ok(None),
    }
}

// O marcador local contém apenas hashes. Uma ausência após uma sincronização
// bem-sucedida representa exclusão, inclusive se ocorreu durante o uso offline.
type Baseline = BTreeMap<String, String>;
type Records = BTreeMap<String, Record>;
type Snapshot = Vec<Records>;

fn tables() -> impl Iterator<Item = &'static Table> {
    TABLES.iter().chain([&SETTINGS])
}

async fn snapshot(conn: &Connection) -> Result<Snapshot> {
    let mut result = Vec::new();
    for table in tables() {
        let records = table.read(conn).await?;
        table.validate(&records)?;
        result.push(
            records
                .into_iter()
                .map(|row| (table.identity(&row), row))
                .collect(),
        );
    }
    Ok(result)
}

fn fingerprint(row: &Record, key: &str) -> Result<String> {
    // IDs gerados em máquinas diferentes podem representar o mesmo item externo.
    let mut hasher = Sha256::new();
    for (field, value) in row {
        if field == "id" && key.starts_with('[') {
            continue;
        }
        hasher.update(serde_json::to_vec(&(field, value))?);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[derive(Default)]
struct Changes {
    delete: Vec<String>,
    upsert: Vec<Record>,
}

struct Plan {
    upload: Vec<Changes>,
    download: Vec<Changes>,
    baseline: Baseline,
}

fn plan(local: Snapshot, remote: Snapshot, previous: &Baseline) -> Result<Plan> {
    let mut plan = Plan {
        upload: vec![],
        download: vec![],
        baseline: Baseline::new(),
    };
    for ((table, local), remote) in tables().zip(local).zip(remote) {
        let mut upload = Changes::default();
        let mut download = Changes::default();
        let primary = table.primary();
        for id in local.keys().chain(remote.keys()).collect::<BTreeSet<_>>() {
            let key = format!("{}:{id}", table.name);
            let left = local.get(id);
            let right = remote.get(id);
            let a = left.map(|r| fingerprint(r, id)).transpose()?;
            let b = right.map(|r| fingerprint(r, id)).transpose()?;
            let local_changed = a.as_ref() != previous.get(&key);
            let (winner, other, changes, hash) = if local_changed {
                (left, right, &mut upload, &a)
            } else {
                (right, left, &mut download, &b)
            };
            if a != b {
                if let Some(row) = winner {
                    changes.upsert.push(row.clone());
                } else if let Some(row) = other {
                    changes
                        .delete
                        .push(row[&primary].as_str().ok_or(AppError::Schema)?.into());
                }
            }
            if let Some(hash) = hash {
                plan.baseline.insert(key, hash.clone());
            }
        }
        plan.upload.push(upload);
        plan.download.push(download);
    }
    Ok(plan)
}

async fn apply(conn: &Connection, changes: &[Changes]) -> Result<()> {
    let tables: Vec<_> = tables().collect();
    for (table, change) in tables.iter().zip(changes).rev() {
        if !change.delete.is_empty() {
            let sql = format!(
                "DELETE FROM {} WHERE {} IN (SELECT value FROM json_each(?))",
                table.name, table.columns[0]
            );
            conn.execute(&sql, [serde_json::to_string(&change.delete)?])
                .await?;
        }
    }
    for (table, change) in tables.iter().zip(changes) {
        table.insert(conn, &change.upsert, true).await?;
    }
    Ok(())
}

async fn revision(conn: &Connection) -> Result<(i64, i64)> {
    let mut rows = conn
        .query(
            "SELECT total_changes(),data_version FROM pragma_data_version",
            (),
        )
        .await?;
    let row = rows.next().await?.ok_or(AppError::Schema)?;
    Ok((row.get(0)?, row.get(1)?))
}

async fn previous(conn: &Connection) -> Result<Baseline> {
    // Uma configuração já existente pode ainda não ter concluído o primeiro ciclo.
    let mut schema = conn
        .query(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='_turso_state'",
            (),
        )
        .await?;
    if schema.next().await?.is_none() {
        return Ok(Baseline::default());
    }
    let mut rows = conn
        .query("SELECT hashes FROM _turso_state WHERE id=1", ())
        .await?;
    match rows.next().await? {
        Some(row) => Ok(serde_json::from_str(&row.get::<String>(0)?)?),
        None => Ok(Baseline::default()),
    }
}

async fn persist(conn: &Connection, url: &str, synced: &str, plan: &Plan) -> Result<()> {
    apply(conn, &plan.download).await?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS _turso_state(id INTEGER PRIMARY KEY, hashes TEXT NOT NULL)",
        (),
    )
    .await?;
    conn.execute(
        "INSERT INTO _turso_state VALUES(1,?) ON CONFLICT(id) DO UPDATE SET hashes=excluded.hashes",
        [serde_json::to_string(&plan.baseline)?],
    )
    .await?;
    write_setting(conn, URL, &Value::from(url)).await?;
    write_setting(conn, LAST_SYNC, &Value::from(synced)).await
}

fn restore_token(secrets: &dyn SecretStore, old: Option<&str>) -> Result<()> {
    match old {
        Some(token) => secrets.set(TURSO_AUTH_TOKEN, token),
        None => secrets.delete(TURSO_AUTH_TOKEN),
    }
}

impl Database {
    pub async fn open_startup(path: PathBuf, secrets: &dyn SecretStore) -> Result<Self> {
        let db = Self::open_local(path).await?;
        let startup = async {
            if let Some(raw) = db.setting_string(URL).await? {
                let url = validate_turso_url(&raw)?;
                if let Some(token) = secrets.get(TURSO_AUTH_TOKEN)? {
                    let replica = Replica::open(&db.path, &url, &token).await?;
                    db.conn.lock().await.replica = Some(replica);
                }
            }
            Ok::<_, AppError>(())
        };
        if !matches!(timeout(Duration::from_secs(3), startup).await, Ok(Ok(()))) {
            tracing::warn!("O Turso está indisponível. O MyHub abriu no modo local.");
        }
        Ok(db)
    }

    pub async fn turso_status(&self, secrets: &dyn SecretStore) -> Result<TursoStatus> {
        let handle = self.conn.lock().await;
        let url = read_string(&handle, URL)
            .await?
            .map(|u| validate_turso_url(&u))
            .transpose()?;
        let configured = url.is_some()
            && secrets
                .get(TURSO_AUTH_TOKEN)?
                .is_some_and(|token| check_token(&token).is_ok());
        Ok(TursoStatus {
            configured,
            connected: handle.replica.is_some(),
            mode: handle.mode(),
            url,
            last_synced_at: read_string(&handle, LAST_SYNC).await?,
        })
    }

    pub async fn turso_connect(
        &self,
        url: &str,
        token: &str,
        secrets: &dyn SecretStore,
    ) -> Result<TursoStatus> {
        let url = validate_turso_url(url)?;
        check_token(token)?;
        let _sync = self.turso_sync_lock.lock().await;
        let summary = self.synchronize(&url, token, true, secrets).await?;
        Ok(TursoStatus {
            configured: true,
            connected: true,
            mode: summary.mode,
            url: Some(url),
            last_synced_at: Some(summary.synced_at),
        })
    }

    pub async fn turso_sync(&self, secrets: &dyn SecretStore) -> Result<TursoSyncSummary> {
        let _sync = self.turso_sync_lock.lock().await;
        let raw = self
            .setting_string(URL)
            .await?
            .ok_or(AppError::Authorization)?;
        let url = validate_turso_url(&raw)?;
        let token = secrets
            .get(TURSO_AUTH_TOKEN)?
            .ok_or(AppError::Authorization)?;
        self.synchronize(&url, &token, false, secrets).await
    }

    // Ordem dos locks: ciclo do Turso, depois conexão local. Nenhuma chamada
    // de rede mantém o lock da conexão nem uma transação SQLite local aberta.
    async fn synchronize(
        &self,
        url: &str,
        token: &str,
        connect: bool,
        secrets: &dyn SecretStore,
    ) -> Result<TursoSyncSummary> {
        let old = secrets.get(TURSO_AUTH_TOKEN)?;
        let existing = if connect {
            None
        } else {
            self.conn.lock().await.replica.clone()
        };
        let exchange = async {
            let replica = match existing {
                Some(replica) => {
                    replica.db.sync().await?;
                    replica
                }
                None => Replica::open(&self.path, url, token).await?,
            };
            let remote = replica.db.connect()?;
            let cloud = snapshot(&remote).await?;
            let (local, version, baseline) = {
                let handle = self.conn.lock().await;
                let tx = handle.transaction().await?;
                let version = revision(&tx).await?;
                let local = snapshot(&tx).await?;
                let baseline = if read_string(&tx, URL).await?.as_deref() == Some(url) {
                    previous(&tx).await?
                } else {
                    Baseline::default()
                };
                tx.commit().await?;
                (local, version, baseline)
            };
            let plan = plan(local, cloud, &baseline)?;
            if plan
                .upload
                .iter()
                .any(|c| !c.delete.is_empty() || !c.upsert.is_empty())
            {
                let tx = remote
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .await?;
                if let Err(error) = apply(&tx, &plan.upload).await {
                    let _ = tx.rollback().await;
                    return Err(error);
                }
                tx.commit().await?;
                replica.db.sync().await?;
            }
            Ok::<_, AppError>((replica, version, plan))
        };
        let (replica, version, plan) = timeout(Duration::from_secs(45), exchange)
            .await
            .map_err(|_| connection_error())?
            .map_err(|_| connection_error())?;
        let mut handle = self.conn.lock().await;
        let tx = handle
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        if revision(&tx).await? != version {
            return Err(AppError::Validation(
                "Houve alterações locais durante a sincronização. Tente sincronizar novamente."
                    .into(),
            ));
        }
        let synced_at = timestamp(Utc::now());
        persist(&tx, url, &synced_at, &plan).await?;
        if connect {
            secrets.set(TURSO_AUTH_TOKEN, token)?;
        }
        if let Err(error) = tx.commit().await {
            if connect {
                restore_token(secrets, old.as_deref())?;
            }
            return Err(error.into());
        }
        handle.replica = Some(replica);
        Ok(TursoSyncSummary {
            synced_at,
            mode: handle.mode(),
        })
    }

    pub async fn turso_disconnect(&self, secrets: &dyn SecretStore) -> Result<()> {
        let _sync = self.turso_sync_lock.lock().await;
        let mut handle = self.conn.lock().await;
        let local = Self::local_handle(&self.path).await?;
        let old = secrets.get(TURSO_AUTH_TOKEN)?;
        let tx = local
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        tx.execute(
            "DELETE FROM app_settings WHERE key IN (?,?)",
            [URL, LAST_SYNC],
        )
        .await?;
        tx.execute("DROP TABLE IF EXISTS _turso_state", ()).await?;
        secrets.delete(TURSO_AUTH_TOKEN)?;
        if let Err(error) = tx.commit().await {
            restore_token(secrets, old.as_deref())?;
            return Err(error.into());
        }
        *handle = local;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::secrets::MemorySecretStore;

    async fn exchange(local: &Connection, remote: &Connection, previous: &Baseline) -> Result<()> {
        let changes = plan(snapshot(local).await?, snapshot(remote).await?, previous)?;
        let tx = remote
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        apply(&tx, &changes.upload).await?;
        tx.commit().await?;
        let tx = local
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        persist(
            &tx,
            "libsql://example.org",
            &timestamp(Utc::now()),
            &changes,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    #[tokio::test]
    async fn two_databases_reconcile_offline_edits_and_deletions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Database::open_local(dir.path().join("working.db")).await?;
        let replica = Replica {
            db: Builder::new_local(":memory:").build().await?,
            _dir: tempfile::tempdir()?,
        };
        let remote = replica.db.connect()?;
        migrate(&remote).await?;
        remote
            .execute("INSERT INTO tasks(id,title) VALUES ('r','Remota')", ())
            .await?;
        let secrets = MemorySecretStore::default();
        secrets.set(TURSO_AUTH_TOKEN, "in-memory-test")?;
        {
            let mut local = db.conn.lock().await;
            local
                .execute_batch(
                    r#"INSERT INTO tasks(id,title) VALUES ('t','Local');
                INSERT INTO notes(id,content,promoted_task_id) VALUES ('n','Nota','t');
                INSERT INTO app_settings(key,value_json) VALUES ('focus','25'),
                ('integrations.google.syncToken','"privado"');"#,
                )
                .await?;
            exchange(&local, &remote, &previous(&local).await?).await?;
            let version = revision(&local).await?;
            assert_eq!(snapshot(&local).await?, snapshot(&remote).await?);
            assert_eq!(read_string(&remote, URL).await?, None);
            assert_eq!(
                read_string(&remote, super::super::calendar::SYNC_TOKEN).await?,
                None
            );
            remote
                .execute("UPDATE tasks SET title='Atualizada' WHERE id='r'", ())
                .await?;
            local.execute("DELETE FROM tasks WHERE id='t'", ()).await?;
            assert_ne!(revision(&local).await?, version);
            exchange(&local, &remote, &previous(&local).await?).await?;
            assert_eq!(snapshot(&local).await?, snapshot(&remote).await?);
            remote.execute("DELETE FROM notes", ()).await?;
            exchange(&local, &remote, &previous(&local).await?).await?;
            assert_eq!(snapshot(&local).await?, snapshot(&remote).await?);
            local.replica = Some(Arc::new(replica));
        }
        assert_eq!(db.health_info().await?.mode, DatabaseMode::Replica);
        let (disconnect, read) = tokio::join!(db.turso_disconnect(&secrets), db.health_info());
        disconnect?;
        read?;
        assert_eq!(db.health_info().await?.mode, DatabaseMode::Local);
        assert_eq!(db.search_fts("atualizada", 5).await?.len(), 1);
        assert!(db.search_fts("nota", 5).await?.is_empty());
        assert!(secrets.get(TURSO_AUTH_TOKEN)?.is_none());
        Ok(())
    }
}
