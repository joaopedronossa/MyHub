use super::{sql_limit, timestamp, Database};
use crate::error::Result;
use chrono::Utc;
use libsql::params;
use serde::Serialize;

pub const LAST_SYNC: &str = "integrations.spotify.lastSyncedAt";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyTrack {
    pub played_at: String,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration_ms: Option<i64>,
}

impl Database {
    pub async fn upsert_spotify_tracks(&self, tracks: Vec<SpotifyTrack>) -> Result<usize> {
        let conn = self.conn.lock().await;
        let tx = conn.transaction().await?;
        let mut changed = 0;
        for track in tracks {
            let sql = "INSERT INTO spotify_tracks(played_at,track_id,title,artist,album,cover_url,duration_ms)
                VALUES (?,?,?,?,?,?,?) ON CONFLICT(played_at) DO UPDATE SET track_id=excluded.track_id,title=excluded.title,
                artist=excluded.artist,album=excluded.album,cover_url=excluded.cover_url,duration_ms=excluded.duration_ms
                WHERE (track_id,title,artist,album,cover_url,duration_ms) IS NOT
                (excluded.track_id,excluded.title,excluded.artist,excluded.album,excluded.cover_url,excluded.duration_ms)";
            changed += tx
                .execute(
                    sql,
                    params![
                        track.played_at,
                        track.track_id,
                        track.title,
                        track.artist,
                        track.album,
                        track.cover_url,
                        track.duration_ms
                    ],
                )
                .await?;
        }
        let now = timestamp(Utc::now());
        tx.execute(
            "INSERT OR REPLACE INTO app_settings(key,value_json,updated_at) VALUES (?,?,?)",
            params![LAST_SYNC, serde_json::to_string(&now)?, now],
        )
        .await?;
        tx.commit().await?;
        Ok(changed as usize)
    }

    pub async fn list_recent_tracks(&self, limit: Option<usize>) -> Result<Vec<SpotifyTrack>> {
        let conn = self.conn.lock().await;
        let mut rows = conn
            .query(
                "SELECT played_at,track_id,title,artist,album,cover_url,duration_ms
             FROM spotify_tracks ORDER BY played_at DESC LIMIT ?",
                [sql_limit(limit)],
            )
            .await?;
        let mut tracks = Vec::new();
        while let Some(row) = rows.next().await? {
            tracks.push(SpotifyTrack {
                played_at: row.get(0)?,
                track_id: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                cover_url: row.get(5)?,
                duration_ms: row.get(6)?,
            })
        }
        Ok(tracks)
    }

    pub async fn clear_spotify_tracks(&self) -> Result<()> {
        let conn = self.conn.lock().await;
        let tx = conn.transaction().await?;
        tx.execute("DELETE FROM spotify_tracks", ()).await?;
        tx.execute("DELETE FROM app_settings WHERE key=?", [LAST_SYNC])
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
