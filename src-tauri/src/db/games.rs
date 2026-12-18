use super::{media::MediaStatus, parse_time, patch, required, timestamp, Database};
use crate::error::{AppError, Result};
use chrono::{Duration, Utc};
use libsql::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameSource {
    Manual,
    Steam,
    Xbox,
}

impl GameSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Steam => "steam",
            Self::Xbox => "xbox",
        }
    }

    fn from_db(value: &str) -> Result<Self> {
        match value {
            "manual" => Ok(Self::Manual),
            "steam" => Ok(Self::Steam),
            "xbox" => Ok(Self::Xbox),
            _ => Err(AppError::Schema),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameItem {
    pub id: String,
    pub source: GameSource,
    pub external_id: Option<String>,
    pub title: String,
    pub platform: Option<String>,
    pub status: MediaStatus,
    pub cover_url: Option<String>,
    pub external_url: Option<String>,
    pub playtime_minutes: i64,
    pub playtime_recent_minutes: i64,
    pub achievements_unlocked: Option<i64>,
    pub achievements_total: Option<i64>,
    pub gamerscore_current: Option<i64>,
    pub gamerscore_total: Option<i64>,
    pub rating: Option<f64>,
    pub last_played_at: Option<String>,
    pub updated_at: String,
}

#[derive(Deserialize, Default)]
pub struct GameFilter {
    pub status: Option<MediaStatus>,
    pub source: Option<GameSource>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateGameInput {
    pub title: String,
    pub platform: Option<String>,
    pub status: Option<MediaStatus>,
    pub cover_url: Option<String>,
    pub external_url: Option<String>,
    pub playtime_minutes: Option<i64>,
    pub rating: Option<f64>,
    pub last_played_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateGameInput {
    pub title: Option<String>,
    pub status: Option<MediaStatus>,
    pub playtime_minutes: Option<i64>,
    #[serde(default, deserialize_with = "patch")]
    pub platform: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub cover_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub external_url: Option<Option<String>>,
    #[serde(default, deserialize_with = "patch")]
    pub rating: Option<Option<f64>>,
    #[serde(default, deserialize_with = "patch")]
    pub last_played_at: Option<Option<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSyncSummary {
    pub source: GameSource,
    pub fetched_count: usize,
    pub inserted_count: usize,
    pub updated_count: usize,
    pub synced_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameNowPlaying {
    pub source: GameSource,
    pub external_id: Option<String>,
    pub title: String,
    pub platform: Option<String>,
    pub detail: Option<String>,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SyncedGameEntry {
    pub external_id: String,
    pub title: String,
    pub platform: Option<String>,
    pub cover_url: Option<String>,
    pub external_url: Option<String>,
    pub playtime_minutes: i64,
    pub playtime_recent_minutes: i64,
    pub achievements_unlocked: Option<i64>,
    pub achievements_total: Option<i64>,
    pub gamerscore_current: Option<i64>,
    pub gamerscore_total: Option<i64>,
    pub last_played_at: Option<String>,
}

pub const STEAM_ID: &str = "integrations.steam.steamId";
pub const STEAM_PERSONA: &str = "integrations.steam.personaName";
pub const STEAM_AVATAR: &str = "integrations.steam.avatarUrl";
pub const STEAM_PROFILE: &str = "integrations.steam.profileUrl";
pub const STEAM_LAST_SYNC: &str = "integrations.steam.lastSyncedAt";

pub const XBOX_XUID: &str = "integrations.xbox.xuid";
pub const XBOX_GAMERTAG: &str = "integrations.xbox.gamertag";
pub const XBOX_GAMERSCORE: &str = "integrations.xbox.gamerscore";
pub const XBOX_AVATAR: &str = "integrations.xbox.avatarUrl";
pub const XBOX_LAST_SYNC: &str = "integrations.xbox.lastSyncedAt";
pub const GAMES_COVERS_AUDITED_AT: &str = "integrations.games.coversAuditedAt";

const EDITION_SUFFIXES: &[&str] = &[
    " the final cut",
    " definitive edition",
    " anniversary edition",
    " complete edition",
    " game of the year edition",
    " goty edition",
    " reforged",
    " lite",
    " open beta",
    " closed beta",
    " demo",
    " beta",
];

fn fold_latin(ch: char) -> Option<&'static str> {
    Some(match ch {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => "e",
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => "i",
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => "o",
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => "u",
        'ç' | 'Ç' => "c",
        'ñ' | 'Ñ' => "n",
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => "y",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'ß' => "ss",
        _ => return None,
    })
}

pub(crate) fn normalize_game_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_space = true;
    for ch in title.chars() {
        if matches!(ch, '™' | '®' | '©') {
            continue;
        }
        if let Some(folded) = fold_latin(ch) {
            out.push_str(folded);
            prev_space = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

pub(crate) fn canonical_game_key(title: &str) -> String {
    let mut key = normalize_game_title(title);
    for _ in 0..2 {
        let mut trimmed = None;
        for suffix in EDITION_SUFFIXES {
            if let Some(prefix) = key.strip_suffix(suffix) {
                if prefix.len() >= 4 {
                    trimmed = Some(prefix.to_owned());
                    break;
                }
            }
        }
        match trimmed {
            Some(next) => key = next,
            None => break,
        }
    }
    key
}

pub(crate) fn normalize_cover_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("http://images-eds.xboxlive.com/") {
        return Some(format!("https://images-eds-ssl.xboxlive.com/{rest}"));
    }
    if let Some(rest) = trimmed.strip_prefix("http://store-images.microsoft.com/") {
        return Some(format!("https://store-images.s-microsoft.com/{rest}"));
    }
    if let Some(rest) = trimmed.strip_prefix("http://") {
        return Some(format!("https://{rest}"));
    }
    trimmed
        .starts_with("https://")
        .then(|| trimmed.to_owned())
}

fn is_phantom_xbox_pc(item: &GameItem) -> bool {
    item.source == GameSource::Xbox
        && item.platform.as_deref() == Some("Xbox PC")
        && item.achievements_unlocked.unwrap_or(0) == 0
        && item.achievements_total.unwrap_or(0) == 0
        && item.gamerscore_current.unwrap_or(0) == 0
        && item.gamerscore_total.unwrap_or(0) == 0
}

fn xbox_richness(item: &GameItem) -> (bool, i64, i64, i64, bool, &str) {
    (
        !is_phantom_xbox_pc(item),
        item.gamerscore_current.unwrap_or(0) + item.gamerscore_total.unwrap_or(0),
        item.achievements_unlocked.unwrap_or(0) + item.achievements_total.unwrap_or(0),
        item.playtime_minutes,
        item.cover_url.is_some(),
        item.last_played_at.as_deref().unwrap_or(""),
    )
}

fn matches_steam_library(
    item: &GameItem,
    steam_exact: &HashSet<String>,
    steam_canonical: &HashSet<String>,
) -> bool {
    let exact = normalize_game_title(&item.title);
    if !exact.is_empty() && steam_exact.contains(&exact) {
        return true;
    }
    let canonical = canonical_game_key(&item.title);
    if !canonical.is_empty() && steam_canonical.contains(&canonical) {
        return true;
    }
    if is_phantom_xbox_pc(item) {
        if let Some((prefix, _)) = item.title.split_once(':') {
            let norm_prefix = normalize_game_title(prefix);
            if norm_prefix.len() >= 6
                && (steam_exact.contains(&norm_prefix) || steam_canonical.contains(&norm_prefix))
            {
                return true;
            }
        }
    }
    false
}

pub(crate) const MIN_PLAYTIME_MINUTES: i64 = 10;

fn passes_playtime_filter(item: &GameItem) -> bool {
    match item.source {
        GameSource::Steam => item.playtime_minutes > MIN_PLAYTIME_MINUTES,
        GameSource::Xbox => {
            item.playtime_minutes == 0 || item.playtime_minutes > MIN_PLAYTIME_MINUTES
        }
        GameSource::Manual => true,
    }
}

fn deduplicate_games(
    items: Vec<GameItem>,
    steam_exact: &HashSet<String>,
    steam_canonical: &HashSet<String>,
) -> Vec<GameItem> {
    let filtered: Vec<GameItem> = items
        .into_iter()
        .filter(passes_playtime_filter)
        .filter(|item| {
            item.source != GameSource::Xbox
                || !matches_steam_library(item, steam_exact, steam_canonical)
        })
        .collect();

    let mut best_xbox: HashMap<String, usize> = HashMap::new();
    for (idx, item) in filtered.iter().enumerate() {
        if item.source != GameSource::Xbox {
            continue;
        }
        let key = normalize_game_title(&item.title);
        if key.is_empty() {
            continue;
        }
        match best_xbox.get(&key).copied() {
            Some(prev_idx) => {
                if xbox_richness(item) > xbox_richness(&filtered[prev_idx]) {
                    best_xbox.insert(key, idx);
                }
            }
            None => {
                best_xbox.insert(key, idx);
            }
        }
    }

    filtered
        .into_iter()
        .enumerate()
        .filter(|(idx, item)| {
            if item.source != GameSource::Xbox {
                return true;
            }
            let key = normalize_game_title(&item.title);
            key.is_empty() || best_xbox.get(&key).copied() == Some(*idx)
        })
        .map(|(_, item)| item)
        .collect()
}

async fn load_steam_title_sets(conn: &Connection) -> Result<(HashSet<String>, HashSet<String>)> {
    let mut rows = conn
        .query(
            "SELECT title FROM games WHERE source = 'steam' AND playtime_minutes > ?1",
            [MIN_PLAYTIME_MINUTES],
        )
        .await?;
    let mut exact = HashSet::new();
    let mut canonical = HashSet::new();
    while let Some(row) = rows.next().await? {
        let title: String = row.get(0)?;
        let norm = normalize_game_title(&title);
        if !norm.is_empty() {
            exact.insert(norm);
        }
        let canon = canonical_game_key(&title);
        if !canon.is_empty() {
            canonical.insert(canon);
        }
    }
    Ok((exact, canonical))
}

pub(crate) async fn upgrade_insecure_game_covers(conn: &Connection) -> Result<usize> {
    let mut rows = conn
        .query(
            "SELECT id, cover_url FROM games WHERE cover_url LIKE 'http://%'",
            (),
        )
        .await?;
    let mut updates = Vec::new();
    while let Some(row) = rows.next().await? {
        let id: String = row.get(0)?;
        let raw: String = row.get(1)?;
        if let Some(upgraded) = normalize_cover_url(&raw) {
            if upgraded != raw {
                updates.push((id, upgraded));
            }
        }
    }
    if updates.is_empty() {
        return Ok(0);
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .await?;
    let count = updates.len();
    for (id, cover_url) in updates {
        tx.execute(
            "UPDATE games SET cover_url = ? WHERE id = ?",
            params![cover_url.as_str(), id.as_str()],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(count)
}

const COLUMNS: &str = "id, source, external_id, title, platform, status, cover_url, external_url,
    playtime_minutes, playtime_recent_minutes, achievements_unlocked, achievements_total,
    gamerscore_current, gamerscore_total, rating, last_played_at, updated_at";
const MISSING: AppError = AppError::NotFound("Jogo");

impl GameItem {
    fn from_row(row: Row) -> Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            source: GameSource::from_db(&row.get::<String>(1)?)?,
            external_id: row.get(2)?,
            title: row.get(3)?,
            platform: row.get(4)?,
            status: MediaStatus::from_db(&row.get::<String>(5)?)?,
            cover_url: row.get(6)?,
            external_url: row.get(7)?,
            playtime_minutes: row.get(8)?,
            playtime_recent_minutes: row.get(9)?,
            achievements_unlocked: row.get(10)?,
            achievements_total: row.get(11)?,
            gamerscore_current: row.get(12)?,
            gamerscore_total: row.get(13)?,
            rating: row.get(14)?,
            last_played_at: row.get(15)?,
            updated_at: row.get(16)?,
        })
    }

    fn validate(&mut self) -> Result<()> {
        self.title = required(&self.title, "Informe o título do jogo.")?;
        self.platform = self
            .platform
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        self.cover_url = self
            .cover_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        self.external_url = self
            .external_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if self.playtime_minutes < 0 || self.playtime_recent_minutes < 0 {
            return Err(AppError::Validation(
                "Use um tempo de jogo igual ou maior que zero.".into(),
            ));
        }
        if self.rating.is_some_and(|n| !(0.0..=5.0).contains(&n)) {
            return Err(AppError::Validation("Use uma nota de 0 a 5.".into()));
        }
        if let Some(date) = &self.last_played_at {
            self.last_played_at = Some(timestamp(parse_time(date)?));
        }
        Ok(())
    }
}

fn infer_status(entry: &SyncedGameEntry) -> MediaStatus {
    let recent_cutoff = Utc::now() - Duration::days(14);
    let recently_played = entry.playtime_recent_minutes > 0
        || entry
            .last_played_at
            .as_deref()
            .and_then(|s| parse_time(s).ok())
            .is_some_and(|dt| dt >= recent_cutoff);
    if recently_played {
        MediaStatus::Active
    } else if entry.playtime_minutes > 0
        || entry.achievements_unlocked.unwrap_or(0) > 0
        || entry.last_played_at.is_some()
    {
        MediaStatus::Paused
    } else {
        MediaStatus::Queue
    }
}

async fn find_one(conn: &Connection, clause: &str, param: &str) -> Result<Option<GameItem>> {
    let mut rows = conn
        .query(
            &format!("SELECT {COLUMNS} FROM games WHERE {clause} LIMIT 1"),
            [param],
        )
        .await?;
    rows.next().await?.map(GameItem::from_row).transpose()
}

impl Database {
    pub async fn list_games(&self, filter: GameFilter) -> Result<Vec<GameItem>> {
        let conn = self.conn.lock().await;
        let (steam_exact, steam_canonical) = if filter.source != Some(GameSource::Steam)
            && filter.source != Some(GameSource::Manual)
        {
            load_steam_title_sets(&conn).await?
        } else {
            (HashSet::new(), HashSet::new())
        };
        let mut rows = conn
            .query(
                &format!(
                    "SELECT {COLUMNS} FROM games
                     WHERE (?1 IS NULL OR status = ?1) AND (?2 IS NULL OR source = ?2)
                     ORDER BY
                         CASE status WHEN 'active' THEN 0 WHEN 'queue' THEN 1 WHEN 'paused' THEN 2 ELSE 3 END,
                         playtime_recent_minutes DESC,
                         coalesce(last_played_at, '') DESC,
                         playtime_minutes DESC,
                         updated_at DESC,
                         rowid DESC"
                ),
                params![
                    filter.status.map(MediaStatus::as_str),
                    filter.source.map(GameSource::as_str)
                ],
            )
            .await?;
        let mut items = Vec::new();
        while let Some(row) = rows.next().await? {
            items.push(GameItem::from_row(row)?);
        }
        Ok(deduplicate_games(items, &steam_exact, &steam_canonical))
    }

    pub async fn get_game_now(&self) -> Result<Option<GameItem>> {
        let conn = self.conn.lock().await;
        let (steam_exact, steam_canonical) = load_steam_title_sets(&conn).await?;
        let mut rows = conn
            .query(
                &format!(
                    "SELECT {COLUMNS} FROM games
                     ORDER BY
                         status = 'active' DESC,
                         playtime_recent_minutes DESC,
                         coalesce(last_played_at, '') DESC,
                         updated_at DESC,
                         rowid DESC"
                ),
                (),
            )
            .await?;
        let mut items = Vec::new();
        while let Some(row) = rows.next().await? {
            items.push(GameItem::from_row(row)?);
        }
        Ok(deduplicate_games(items, &steam_exact, &steam_canonical)
            .into_iter()
            .next())
    }

    pub async fn set_game_cover(&self, id: &str, cover_url: &str) -> Result<()> {
        let Some(clean) = normalize_cover_url(cover_url) else {
            return Ok(());
        };
        self.conn
            .lock()
            .await
            .execute(
                "UPDATE games SET cover_url = ? WHERE id = ?",
                params![clean.as_str(), id],
            )
            .await?;
        Ok(())
    }

    pub async fn find_game_presence_match(
        &self,
        source: GameSource,
        external_id: Option<&str>,
        title: &str,
    ) -> Result<(Option<String>, bool)> {
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query(&format!("SELECT {COLUMNS} FROM games"), ())
            .await?;
        let mut all = Vec::new();
        while let Some(row) = rows.next().await? {
            all.push(GameItem::from_row(row)?);
        }
        let target_norm = normalize_game_title(title);
        let target_canon = canonical_game_key(title);

        let steam_match = all.iter().find(|g| {
            g.source == GameSource::Steam
                && ((source == GameSource::Steam
                    && external_id.is_some()
                    && g.external_id.as_deref() == external_id)
                    || (!target_norm.is_empty() && normalize_game_title(&g.title) == target_norm)
                    || (!target_canon.is_empty() && canonical_game_key(&g.title) == target_canon))
        });
        if let Some(steam) = steam_match {
            return Ok((steam.cover_url.clone(), true));
        }

        let direct = external_id.and_then(|eid| {
            all.iter()
                .find(|g| g.source == source && g.external_id.as_deref() == Some(eid))
                .and_then(|g| g.cover_url.clone())
        });
        if direct.is_some() {
            return Ok((direct, false));
        }

        let by_title = all
            .iter()
            .filter(|g| g.cover_url.is_some())
            .find(|g| {
                (!target_norm.is_empty() && normalize_game_title(&g.title) == target_norm)
                    || (!target_canon.is_empty() && canonical_game_key(&g.title) == target_canon)
            })
            .and_then(|g| g.cover_url.clone());
        Ok((by_title, false))
    }

    pub async fn create_game(&self, input: CreateGameInput) -> Result<GameItem> {
        let mut item = GameItem {
            id: Uuid::new_v4().to_string(),
            source: GameSource::Manual,
            external_id: None,
            title: input.title,
            platform: input.platform,
            status: input.status.unwrap_or(MediaStatus::Queue),
            cover_url: input.cover_url,
            external_url: input.external_url,
            playtime_minutes: input.playtime_minutes.unwrap_or(0),
            playtime_recent_minutes: 0,
            achievements_unlocked: None,
            achievements_total: None,
            gamerscore_current: None,
            gamerscore_total: None,
            rating: input.rating,
            last_played_at: input.last_played_at,
            updated_at: timestamp(Utc::now()),
        };
        item.validate()?;
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO games (id, source, external_id, title, platform, status, status_manual,
                cover_url, external_url, playtime_minutes, playtime_recent_minutes,
                achievements_unlocked, achievements_total, gamerscore_current, gamerscore_total,
                rating, last_played_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?, ?, 0, NULL, NULL, NULL, NULL, ?, ?, ?)",
            params![
                item.id.as_str(),
                item.source.as_str(),
                item.external_id.as_deref(),
                item.title.as_str(),
                item.platform.as_deref(),
                item.status.as_str(),
                item.cover_url.as_deref(),
                item.external_url.as_deref(),
                item.playtime_minutes,
                item.rating,
                item.last_played_at.as_deref(),
                item.updated_at.as_str()
            ],
        )
        .await?;
        Ok(item)
    }

    pub async fn update_game(&self, id: &str, input: UpdateGameInput) -> Result<GameItem> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let mut item = find_one(&tx, "id = ?", id).await?.ok_or(MISSING)?;
        let status_changed = input.status.is_some();
        if let Some(title) = input.title {
            item.title = title;
        }
        if let Some(status) = input.status {
            item.status = status;
        }
        if let Some(playtime) = input.playtime_minutes {
            item.playtime_minutes = playtime;
        }
        if let Some(platform) = input.platform {
            item.platform = platform;
        }
        if let Some(cover_url) = input.cover_url {
            item.cover_url = cover_url;
        }
        if let Some(external_url) = input.external_url {
            item.external_url = external_url;
        }
        if let Some(rating) = input.rating {
            item.rating = rating;
        }
        if let Some(last_played_at) = input.last_played_at {
            item.last_played_at = last_played_at;
        }
        item.validate()?;
        item.updated_at = timestamp(Utc::now());
        tx.execute(
            "UPDATE games SET
                title = ?, platform = ?, status = ?,
                status_manual = CASE WHEN ? THEN 1 ELSE status_manual END,
                cover_url = ?, external_url = ?, playtime_minutes = ?,
                rating = ?, last_played_at = ?, updated_at = ?
             WHERE id = ?",
            params![
                item.title.as_str(),
                item.platform.as_deref(),
                item.status.as_str(),
                status_changed,
                item.cover_url.as_deref(),
                item.external_url.as_deref(),
                item.playtime_minutes,
                item.rating,
                item.last_played_at.as_deref(),
                item.updated_at.as_str(),
                id
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn delete_game(&self, id: &str) -> Result<()> {
        if self
            .conn
            .lock()
            .await
            .execute("DELETE FROM games WHERE id = ?", [id])
            .await?
            == 0
        {
            return Err(MISSING);
        }
        Ok(())
    }

    pub async fn save_game_settings(&self, settings: &[(&str, Option<Value>)]) -> Result<()> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let now = timestamp(Utc::now());
        for (key, value) in settings {
            match value {
                Some(val) => {
                    tx.execute(
                        "INSERT INTO app_settings(key, value_json, updated_at) VALUES (?, ?, ?)
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                        params![*key, serde_json::to_string(val)?, now.as_str()],
                    )
                    .await?;
                }
                None => {
                    tx.execute("DELETE FROM app_settings WHERE key = ?", [*key])
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn upsert_synced_games(
        &self,
        source: GameSource,
        entries: Vec<SyncedGameEntry>,
        last_sync_key: &str,
        extra_settings: &[(&str, Option<Value>)],
    ) -> Result<GameSyncSummary> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        let synced_at = timestamp(Utc::now());
        if source == GameSource::Steam {
            tx.execute(
                "DELETE FROM games
                 WHERE source = 'steam'
                   AND status_manual = 0
                   AND playtime_minutes <= ?1",
                [MIN_PLAYTIME_MINUTES],
            )
            .await?;
        }
        let fetched_count = entries.len();
        let mut inserted_count = 0;

        for entry in entries {
            let title = entry.title.trim();
            let external_id = entry.external_id.trim();
            if title.is_empty() || external_id.is_empty() {
                continue;
            }
            let status = infer_status(&entry);
            let id = Uuid::new_v4().to_string();
            let last_played = match entry.last_played_at.as_deref() {
                Some(raw) => parse_time(raw).ok().map(timestamp),
                None => None,
            };
            let cover_url = entry.cover_url.as_deref().and_then(normalize_cover_url);
            let mut rows = tx
                .query(
                    "INSERT INTO games (
                        id, source, external_id, title, platform, status, status_manual,
                        cover_url, external_url, playtime_minutes, playtime_recent_minutes,
                        achievements_unlocked, achievements_total, gamerscore_current, gamerscore_total,
                        last_played_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(source, external_id) DO UPDATE SET
                        title = excluded.title,
                        platform = coalesce(excluded.platform, games.platform),
                        status = CASE WHEN games.status_manual = 1 THEN games.status ELSE excluded.status END,
                        cover_url = CASE
                            WHEN games.cover_url IS NOT NULL
                                AND games.cover_url LIKE 'https://%'
                                AND excluded.cover_url LIKE '%/library_600x900.jpg'
                                AND games.cover_url NOT LIKE '%/library_600x900.jpg'
                            THEN games.cover_url
                            ELSE coalesce(excluded.cover_url, games.cover_url)
                        END,
                        external_url = coalesce(excluded.external_url, games.external_url),
                        playtime_minutes = CASE
                            WHEN excluded.playtime_minutes > 0 OR games.source = 'steam' THEN excluded.playtime_minutes
                            ELSE games.playtime_minutes
                        END,
                        playtime_recent_minutes = excluded.playtime_recent_minutes,
                        achievements_unlocked = coalesce(excluded.achievements_unlocked, games.achievements_unlocked),
                        achievements_total = coalesce(excluded.achievements_total, games.achievements_total),
                        gamerscore_current = coalesce(excluded.gamerscore_current, games.gamerscore_current),
                        gamerscore_total = coalesce(excluded.gamerscore_total, games.gamerscore_total),
                        last_played_at = coalesce(excluded.last_played_at, games.last_played_at),
                        updated_at = excluded.updated_at
                    RETURNING id",
                    params![
                        id.as_str(),
                        source.as_str(),
                        external_id,
                        title,
                        entry.platform.as_deref(),
                        status.as_str(),
                        cover_url.as_deref(),
                        entry.external_url.as_deref(),
                        entry.playtime_minutes.max(0),
                        entry.playtime_recent_minutes.max(0),
                        entry.achievements_unlocked.map(|n| n.max(0)),
                        entry.achievements_total.map(|n| n.max(0)),
                        entry.gamerscore_current.map(|n| n.max(0)),
                        entry.gamerscore_total.map(|n| n.max(0)),
                        last_played.as_deref(),
                        synced_at.as_str(),
                    ],
                )
                .await?;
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

        tx.execute(
            "INSERT INTO app_settings(key, value_json, updated_at) VALUES (?, ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![last_sync_key, serde_json::to_string(&synced_at)?, synced_at.as_str()],
        )
        .await?;
        for (key, value) in extra_settings {
            match value {
                Some(val) => {
                    tx.execute(
                        "INSERT INTO app_settings(key, value_json, updated_at) VALUES (?, ?, ?)
                         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                        params![*key, serde_json::to_string(val)?, synced_at.as_str()],
                    )
                    .await?;
                }
                None => {
                    tx.execute("DELETE FROM app_settings WHERE key = ?", [*key])
                        .await?;
                }
            }
        }
        tx.commit().await?;
        Ok(GameSyncSummary {
            source,
            fetched_count,
            inserted_count,
            updated_count: fetched_count.saturating_sub(inserted_count),
            synced_at,
        })
    }

    pub async fn clear_game_source(&self, source: GameSource, prefix: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await?;
        tx.execute("DELETE FROM games WHERE source = ?", [source.as_str()])
            .await?;
        tx.execute(
            "DELETE FROM app_settings WHERE key LIKE ?",
            [format!("{prefix}%")],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
