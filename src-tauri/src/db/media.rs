use super::{parse_time, patch, required, timestamp, Database};
use crate::{
    error::{AppError, Result},
    integrations::letterboxd::{validate_username, LetterboxdEntry},
};
use chrono::Utc;
use libsql::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! media_enum {
    ($name:ident { $($variant:ident => $value:literal),+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $value)] $variant),+
        }
        impl $name {
            pub(crate) fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
            pub(crate) fn from_db(s: &str) -> Result<Self> {
                match s { $($value => Ok(Self::$variant),)+ _ => Err(AppError::Schema) }
            }
        }
    };
}
media_enum!(MediaKind { Book => "book", Series => "series", Movie => "movie" });
media_enum!(MediaStatus { Active => "active", Queue => "queue", Paused => "paused", Done => "done" });
media_enum!(MediaSource { Manual => "manual", Letterboxd => "letterboxd" });

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    pub kind: MediaKind,
    pub status: MediaStatus,
    pub title: String,
    pub creator: Option<String>,
    pub external_id: Option<String>,
    pub cover_url: Option<String>,
    pub progress_current: i64,
    pub progress_total: Option<i64>,
    pub season_current: Option<i64>,
    pub rating: Option<f64>,
    pub source: MediaSource,
    pub year: Option<i64>,
    pub watched_at: Option<String>,
    pub rewatch: bool,
    pub external_url: Option<String>,
    pub updated_at: String,
}

#[derive(Deserialize, Default)]
pub struct MediaFilter {
    pub kind: Option<MediaKind>,
    pub status: Option<MediaStatus>,
}

#[derive(Serialize)]
pub struct MediaNowSummary {
    pub book: Option<MediaItem>,
    pub series: Option<MediaItem>,
    pub movie: Option<MediaItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateMediaInput {
    pub kind: MediaKind,
    pub status: Option<MediaStatus>,
    pub title: String,
    pub creator: Option<String>,
    pub external_id: Option<String>,
    pub cover_url: Option<String>,
    pub progress_current: Option<i64>,
    pub progress_total: Option<i64>,
    pub season_current: Option<i64>,
    pub rating: Option<f64>,
    pub year: Option<i64>,
    pub watched_at: Option<String>,
    pub rewatch: Option<bool>,
    pub external_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateMediaInput {
    pub title: Option<String>,
    pub status: Option<MediaStatus>,
    pub progress_current: Option<i64>,
    pub rewatch: Option<bool>,
    #[serde(default, deserialize_with = "patch")]
    pub creator: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub cover_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub progress_total: Option<Option<i64>>,
    #[serde(default, deserialize_with = "patch")]
    pub season_current: Option<Option<i64>>,
    #[serde(default, deserialize_with = "patch")]
    pub rating: Option<Option<f64>>,
    #[serde(default, deserialize_with = "patch")]
    pub year: Option<Option<i64>>,
    #[serde(default, deserialize_with = "patch")]
    pub watched_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub external_url: Option<Option<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdvanceMediaInput {
    pub delta_pages: Option<i64>,
    pub delta_episodes: Option<i64>,
    #[serde(default)]
    pub next_season: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LetterboxdSyncSummary {
    pub username: String,
    pub fetched_count: usize,
    pub inserted_count: usize,
    pub updated_count: usize,
    pub synced_at: String,
}

pub const USERNAME: &str = "integrations.letterboxd.username";
const LAST_SYNC: &str = "integrations.letterboxd.lastSyncedAt";
const COLUMNS: &str = "id, kind, status, title, creator, external_id, cover_url, progress_current,
    progress_total, season_current, rating, source, year, watched_at, rewatch, external_url, updated_at";
const MISSING: AppError = AppError::NotFound("Mídia");

impl MediaItem {
    fn from_row(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            kind: MediaKind::from_db(&row.get::<String>(1)?)?,
            status: MediaStatus::from_db(&row.get::<String>(2)?)?,
            title: row.get(3)?,
            creator: row.get(4)?,
            external_id: row.get(5)?,
            cover_url: row.get(6)?,
            progress_current: row.get(7)?,
            progress_total: row.get(8)?,
            season_current: row.get(9)?,
            rating: row.get(10)?,
            source: MediaSource::from_db(&row.get::<String>(11)?)?,
            year: row.get(12)?,
            watched_at: row.get(13)?,
            rewatch: row.get::<i64>(14)? != 0,
            external_url: row.get(15)?,
            updated_at: row.get(16)?,
        })
    }

    fn validate(&mut self) -> Result<()> {
        self.title = required(&self.title, "Informe o título da mídia.")?;
        if self.progress_current < 0 || self.progress_total.is_some_and(|n| n <= 0) {
            return Err(AppError::Validation(
                "Use progresso a partir de zero e total maior que zero.".into(),
            ));
        }
        if self.season_current.is_some_and(|n| n < 1) {
            return Err(AppError::Validation("A primeira temporada é a 1.".into()));
        }
        if self.rating.is_some_and(|n| !(0.0..=5.0).contains(&n)) {
            return Err(AppError::Validation("Use uma nota de 0 a 5.".into()));
        }
        if let Some(date) = &self.watched_at {
            self.watched_at = Some(timestamp(parse_time(date)?));
        }
        Ok(())
    }

    fn advance(&mut self, input: AdvanceMediaInput) -> Result<()> {
        match (
            self.kind,
            input.delta_pages,
            input.delta_episodes,
            input.next_season,
        ) {
            (MediaKind::Book, Some(delta), None, false) => {
                self.progress_current = self.progress_current.saturating_add(delta).max(0);
                if let Some(total) = self.progress_total.filter(|n| self.progress_current >= *n) {
                    self.progress_current = total;
                    self.status = MediaStatus::Done;
                } else if self.status == MediaStatus::Done && delta < 0 {
                    self.status = MediaStatus::Active;
                }
            }
            (MediaKind::Series, None, Some(delta), false) => {
                self.progress_current = self.progress_current.saturating_add(delta).max(0);
            }
            (MediaKind::Series, None, None, true) => {
                self.season_current = Some(
                    self.season_current
                        .unwrap_or(1)
                        .checked_add(1)
                        .ok_or_else(|| AppError::Validation("Temporada fora do limite.".into()))?,
                );
                self.progress_current = 1;
            }
            _ => {
                return Err(AppError::Validation(
                    "Escolha uma única ação de progresso compatível com a mídia.".into(),
                ))
            }
        }
        if self.kind == MediaKind::Series && self.status == MediaStatus::Queue {
            self.status = MediaStatus::Active;
        }
        Ok(())
    }
}

async fn first(conn: &Connection, clause: &str, param: &str) -> Result<Option<MediaItem>> {
    let mut rows = conn
        .query(
            &format!("SELECT {COLUMNS} FROM media_items WHERE {clause} LIMIT 1"),
            [param],
        )
        .await?;
    rows.next().await?.map(MediaItem::from_row).transpose()
}

impl Database {
    pub async fn list_media(&self, filter: MediaFilter) -> Result<Vec<MediaItem>> {
        let conn = self.conn.lock().await;
        let mut rows = conn.query(&format!("SELECT {COLUMNS} FROM media_items
            WHERE (?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR status = ?2)
            ORDER BY kind = 'movie',
                CASE WHEN kind = 'movie' THEN coalesce(watched_at, updated_at) END DESC,
                CASE WHEN kind != 'movie' THEN CASE status WHEN 'active' THEN 0 WHEN 'queue' THEN 1 WHEN 'paused' THEN 2 ELSE 3 END END,
                updated_at DESC, rowid DESC"),
            params![filter.kind.map(MediaKind::as_str), filter.status.map(MediaStatus::as_str)]).await?;
        let mut items = Vec::new();
        while let Some(row) = rows.next().await? {
            items.push(MediaItem::from_row(row)?);
        }
        Ok(items)
    }

    pub async fn get_media_now(&self) -> Result<MediaNowSummary> {
        let conn = self.conn.lock().await;
        let active = "kind = ? AND status = 'active' ORDER BY updated_at DESC, rowid DESC";
        Ok(MediaNowSummary {
            book: first(&conn, active, "book").await?,
            series: first(&conn, active, "series").await?,
            movie: first(
                &conn,
                "kind = ? ORDER BY status = 'done' DESC,
                coalesce(watched_at, updated_at) DESC, updated_at DESC, rowid DESC",
                "movie",
            )
            .await?,
        })
    }

    pub async fn create_media(&self, input: CreateMediaInput) -> Result<MediaItem> {
        let mut item = MediaItem {
            id: Uuid::new_v4().to_string(),
            kind: input.kind,
            status: input.status.unwrap_or(MediaStatus::Queue),
            title: input.title,
            creator: input.creator,
            external_id: input
                .external_id
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            cover_url: input.cover_url,
            progress_current: input.progress_current.unwrap_or(0),
            progress_total: input.progress_total,
            season_current: input
                .season_current
                .or((input.kind == MediaKind::Series).then_some(1)),
            rating: input.rating,
            source: MediaSource::Manual,
            year: input.year,
            watched_at: input.watched_at,
            rewatch: input.rewatch.unwrap_or(false),
            external_url: input.external_url,
            updated_at: timestamp(Utc::now()),
        };
        item.validate()?;
        let conn = self.conn.lock().await;
        let inserted = conn
            .execute(
                &format!(
                    "INSERT INTO media_items ({COLUMNS})
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(source, kind, external_id) DO NOTHING"
                ),
                params![
                    item.id.as_str(),
                    item.kind.as_str(),
                    item.status.as_str(),
                    item.title.as_str(),
                    item.creator.as_deref(),
                    item.external_id.as_deref(),
                    item.cover_url.as_deref(),
                    item.progress_current,
                    item.progress_total,
                    item.season_current,
                    item.rating,
                    item.source.as_str(),
                    item.year,
                    item.watched_at.as_deref(),
                    item.rewatch,
                    item.external_url.as_deref(),
                    item.updated_at.as_str()
                ],
            )
            .await?;
        if inserted == 0 {
            return Err(AppError::Validation(
                "Este item já está na sua biblioteca.".into(),
            ));
        }
        Ok(item)
    }

    pub async fn update_media(&self, id: &str, input: UpdateMediaInput) -> Result<MediaItem> {
        self.edit_media(id, |item| {
            if let Some(title) = input.title {
                item.title = title;
            }
            item.status = input.status.unwrap_or(item.status);
            item.progress_current = input.progress_current.unwrap_or(item.progress_current);
            item.rewatch = input.rewatch.unwrap_or(item.rewatch);
            if let Some(value) = input.creator {
                item.creator = value;
            }
            if let Some(value) = input.cover_url {
                item.cover_url = value;
            }
            if let Some(value) = input.external_url {
                item.external_url = value;
            }
            if let Some(value) = input.watched_at {
                item.watched_at = value;
            }
            item.year = input.year.unwrap_or(item.year);
            item.rating = input.rating.unwrap_or(item.rating);
            item.progress_total = input.progress_total.unwrap_or(item.progress_total);
            item.season_current = input.season_current.unwrap_or(item.season_current);
            Ok(())
        })
        .await
    }

    pub async fn advance_media_progress(
        &self,
        id: &str,
        input: AdvanceMediaInput,
    ) -> Result<MediaItem> {
        self.edit_media(id, |item| item.advance(input)).await
    }

    async fn edit_media(
        &self,
        id: &str,
        edit: impl FnOnce(&mut MediaItem) -> Result<()>,
    ) -> Result<MediaItem> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let mut item = first(&tx, "id = ?", id).await?.ok_or(MISSING)?;
        edit(&mut item)?;
        item.validate()?;
        item.updated_at = timestamp(Utc::now());
        tx.execute(
            "UPDATE media_items SET status = ?, title = ?, creator = ?, cover_url = ?,
            progress_current = ?, progress_total = ?, season_current = ?, rating = ?, year = ?,
            watched_at = ?, rewatch = ?, external_url = ?, updated_at = ? WHERE id = ?",
            params![
                item.status.as_str(),
                item.title.as_str(),
                item.creator.as_deref(),
                item.cover_url.as_deref(),
                item.progress_current,
                item.progress_total,
                item.season_current,
                item.rating,
                item.year,
                item.watched_at.as_deref(),
                item.rewatch,
                item.external_url.as_deref(),
                item.updated_at.as_str(),
                id
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn delete_media(&self, id: &str) -> Result<()> {
        if self
            .conn
            .lock()
            .await
            .execute("DELETE FROM media_items WHERE id = ?", [id])
            .await?
            == 0
        {
            return Err(MISSING);
        }
        Ok(())
    }

    pub async fn upsert_letterboxd_movies(
        &self,
        entries: Vec<LetterboxdEntry>,
    ) -> Result<LetterboxdSyncSummary> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let username = letterboxd_username(&tx).await?;
        let synced_at = timestamp(Utc::now());
        let fetched_count = entries.len();
        let mut inserted_count = 0;
        for entry in entries {
            let id = Uuid::new_v4().to_string();
            let mut rows = tx.query("INSERT INTO media_items
                (id, source, kind, status, external_id, title, year, watched_at, rating, rewatch, cover_url, external_url, updated_at)
                VALUES (?, 'letterboxd', 'movie', 'done', ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(source, kind, external_id) DO UPDATE SET
                    title = excluded.title, status = 'done', year = excluded.year, watched_at = excluded.watched_at,
                    rating = excluded.rating, rewatch = excluded.rewatch, cover_url = excluded.cover_url,
                    external_url = excluded.external_url, updated_at = excluded.updated_at
                RETURNING id",
                params![id.as_str(), entry.external_id, entry.title, entry.year, entry.watched_at,
                    entry.rating, entry.rewatch, entry.cover_url, entry.external_url, synced_at.as_str()]).await?;
            if rows
                .next()
                .await?
                .ok_or(AppError::Schema)?
                .get::<String>(0)?
                == id
            {
                inserted_count += 1;
            }
        }
        tx.execute("INSERT INTO app_settings(key, value_json, updated_at) VALUES (?, ?, ?)
            ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![LAST_SYNC, serde_json::to_string(&synced_at)?, synced_at.as_str()]).await?;
        tx.commit().await?;
        Ok(LetterboxdSyncSummary {
            username,
            fetched_count,
            inserted_count,
            updated_count: fetched_count - inserted_count,
            synced_at,
        })
    }

    pub async fn letterboxd_username(&self) -> Result<String> {
        letterboxd_username(&*self.conn.lock().await).await
    }
}

async fn letterboxd_username(conn: &Connection) -> Result<String> {
    let mut rows = conn
        .query(
            "SELECT value_json FROM app_settings WHERE key = ?",
            [USERNAME],
        )
        .await?;
    let username: String = match rows.next().await? {
        Some(row) => serde_json::from_str(&row.get::<String>(0)?).unwrap_or_default(),
        None => String::new(),
    };
    validate_username(&username)?;
    Ok(username)
}
