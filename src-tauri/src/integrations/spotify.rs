use super::{
    invalid_response,
    oauth::{check, Provider},
    IntegrationsState,
};
use crate::{
    db::{
        spotify::{SpotifyTrack, LAST_SYNC},
        timestamp, Database,
    },
    error::Result,
};
use chrono::{DateTime, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
mod tests;

pub const SPOTIFY: Provider = Provider {
    tokens: "spotify.tokens",
    client: "integrations.spotify.clientId",
    auth_url: "https://accounts.spotify.com/authorize",
    token_url: "https://accounts.spotify.com/api/token",
    redirect: "http://127.0.0.1:43821/oauth/spotify/callback",
    scope: "user-read-currently-playing user-read-playback-state user-read-recently-played",
    google: false,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyStatus {
    pub connected: bool,
    pub client_id: Option<String>,
    pub last_synced_at: Option<String>,
    pub redirect_uri: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyNowPlaying {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub duration_ms: Option<i64>,
    pub progress_ms: Option<i64>,
    pub is_playing: bool,
    pub external_url: Option<String>,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}
#[derive(Deserialize)]
struct Image {
    url: String,
}
#[derive(Deserialize)]
struct Album {
    name: Option<String>,
    #[serde(default)]
    images: Vec<Image>,
}
#[derive(Deserialize)]
struct Track {
    id: String,
    name: String,
    artists: Vec<Artist>,
    album: Option<Album>,
    duration_ms: Option<i64>,
}
impl Track {
    fn parse(item: &Value) -> Result<Option<Self>> {
        if item.is_null()
            || item["type"].as_str().is_some_and(|kind| kind != "track")
            || item["id"].is_null()
        {
            return Ok(None);
        }
        Self::deserialize(item)
            .map(Some)
            .map_err(|_| invalid_response())
    }

    fn as_play(&self, played_at: String) -> SpotifyTrack {
        SpotifyTrack {
            played_at,
            track_id: self.id.clone(),
            title: self.name.clone(),
            artist: self
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            album: self.album.as_ref().and_then(|a| a.name.clone()),
            cover_url: self
                .album
                .as_ref()
                .and_then(|a| a.images.first())
                .map(|i| i.url.clone()),
            duration_ms: self.duration_ms,
        }
    }
}

fn parse_now(status: StatusCode, body: &[u8]) -> Result<Option<SpotifyNowPlaying>> {
    if status == StatusCode::NO_CONTENT {
        return Ok(None);
    }
    let data: Value = serde_json::from_slice(body).map_err(|_| invalid_response())?;
    if data["currently_playing_type"]
        .as_str()
        .is_some_and(|t| t != "track")
    {
        return Ok(None);
    }
    let item = &data["item"];
    let Some(track) = Track::parse(item)? else {
        return Ok(None);
    };
    let play = track.as_play(String::new());
    Ok(Some(SpotifyNowPlaying {
        track_id: play.track_id,
        title: play.title,
        artist: play.artist,
        album: play.album,
        cover_url: play.cover_url,
        duration_ms: play.duration_ms,
        progress_ms: data["progress_ms"].as_i64(),
        is_playing: data["is_playing"].as_bool().ok_or_else(invalid_response)?,
        external_url: item["external_urls"]["spotify"].as_str().map(str::to_owned),
    }))
}

fn parse_recent(body: &[u8]) -> Result<Vec<SpotifyTrack>> {
    let data: Value = serde_json::from_slice(body).map_err(|_| invalid_response())?;
    let mut tracks = Vec::new();
    for item in data["items"].as_array().ok_or_else(invalid_response)? {
        if let Some(track) = Track::parse(&item["track"])? {
            let played =
                DateTime::<Utc>::deserialize(&item["played_at"]).map_err(|_| invalid_response())?;
            tracks.push(track.as_play(timestamp(played)))
        }
    }
    Ok(tracks)
}

impl IntegrationsState {
    pub async fn spotify_status(&self, db: &Database) -> Result<SpotifyStatus> {
        Ok(SpotifyStatus {
            connected: self.tokens(&SPOTIFY)?.is_some(),
            client_id: db.setting_string(SPOTIFY.client).await?,
            last_synced_at: db.setting_string(LAST_SYNC).await?,
            redirect_uri: SPOTIFY.redirect,
        })
    }

    pub async fn disconnect_spotify(&self, db: &Database) -> Result<()> {
        self.secrets.delete(SPOTIFY.tokens)?;
        db.clear_spotify_tracks().await
    }

    pub async fn fetch_now_playing(&self, db: &Database) -> Result<Option<SpotifyNowPlaying>> {
        if self.tokens(&SPOTIFY)?.is_none() {
            return Ok(None);
        }
        let request = self
            .http
            .get("https://api.spotify.com/v1/me/player/currently-playing");
        let response = check(self.send(db, &SPOTIFY, request).await?)?;
        parse_now(
            response.status(),
            &response.bytes().await.map_err(|_| invalid_response())?,
        )
    }

    pub async fn fetch_recently_played(&self, db: &Database) -> Result<Vec<SpotifyTrack>> {
        let request = self
            .http
            .get("https://api.spotify.com/v1/me/player/recently-played?limit=20");
        let response = check(self.send(db, &SPOTIFY, request).await?)?;
        parse_recent(&response.bytes().await.map_err(|_| invalid_response())?)
    }

    pub async fn sync_recent(&self, db: &Database) -> Result<(Vec<SpotifyTrack>, usize)> {
        let tracks = self.fetch_recently_played(db).await?;
        let count = db.upsert_spotify_tracks(tracks.clone()).await?;
        Ok((tracks, count))
    }
}
