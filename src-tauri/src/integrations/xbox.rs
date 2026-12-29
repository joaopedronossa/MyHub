use super::{invalid_response, secrets::XBOX_API_KEY, IntegrationsState};
use crate::{
    db::{
        games::{
            normalize_cover_url, GameNowPlaying, GameSource, GameSyncSummary, SyncedGameEntry,
            XBOX_AVATAR, XBOX_GAMERSCORE, XBOX_GAMERTAG, XBOX_LAST_SYNC, XBOX_XUID,
        },
        Database,
    },
    error::{AppError, Result},
};
use reqwest::StatusCode;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::time::Instant;

const OPENXBL_BASE: &str = "https://api.xbl.io/v2";

fn rate_limit_error() -> AppError {
    AppError::Validation(
        "Limite temporário da API OpenXBL atingido. Tente novamente mais tarde.".into(),
    )
}

#[derive(Deserialize)]
struct OpenXblResponseCode {
    code: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XboxStatus {
    pub connected: bool,
    pub xuid: Option<String>,
    pub gamertag: Option<String>,
    pub gamerscore: Option<i64>,
    pub avatar_url: Option<String>,
    pub last_synced_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XboxProfile {
    pub xuid: String,
    pub gamertag: Option<String>,
    pub gamerscore: Option<i64>,
    pub avatar_url: Option<String>,
}

fn string_or_number<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    match Value::deserialize(d)? {
        Value::String(s) => Ok(s),
        Value::Number(n) => Ok(n.to_string()),
        _ => Ok(String::new()),
    }
}

#[derive(Deserialize)]
struct AccountEnvelope {
    #[serde(default, rename = "profileUsers")]
    profile_users: Vec<ProfileUser>,
}
#[derive(Deserialize)]
struct ProfileUser {
    #[serde(default, deserialize_with = "string_or_number")]
    id: String,
    #[serde(default)]
    settings: Vec<ProfileSetting>,
}
#[derive(Deserialize)]
struct ProfileSetting {
    id: String,
    value: Value,
}

#[derive(Deserialize)]
struct TitlesEnvelope {
    #[serde(default)]
    titles: Vec<XboxTitleRaw>,
}
#[derive(Deserialize)]
struct XboxTitleRaw {
    #[serde(default, rename = "titleId", deserialize_with = "string_or_number")]
    title_id: String,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    devices: Vec<String>,
    #[serde(default, rename = "displayImage")]
    display_image: Option<String>,
    #[serde(default)]
    achievement: Option<XboxAchievementRaw>,
    #[serde(default, rename = "titleHistory")]
    title_history: Option<XboxTitleHistoryRaw>,
}
#[derive(Deserialize)]
struct XboxAchievementRaw {
    #[serde(rename = "currentAchievements")]
    current_achievements: Option<i64>,
    #[serde(rename = "totalAchievements")]
    total_achievements: Option<i64>,
    #[serde(rename = "currentGamerscore")]
    current_gamerscore: Option<i64>,
    #[serde(rename = "totalGamerscore")]
    total_gamerscore: Option<i64>,
}
#[derive(Deserialize)]
struct XboxTitleHistoryRaw {
    #[serde(rename = "lastTimePlayed")]
    last_time_played: Option<String>,
}

#[derive(Deserialize)]
struct PresenceUser {
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    devices: Vec<PresenceDevice>,
}
#[derive(Deserialize)]
struct PresenceDevice {
    #[serde(default, rename = "type")]
    device_type: Option<String>,
    #[serde(default)]
    titles: Vec<PresenceTitle>,
}
#[derive(Deserialize)]
struct PresenceTitle {
    #[serde(default, deserialize_with = "string_or_number")]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    placement: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    activity: Option<PresenceActivity>,
}
#[derive(Deserialize)]
struct PresenceActivity {
    #[serde(default, rename = "richPresence")]
    rich_presence: Option<String>,
}

fn format_device(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "XboxSeries" | "XboxSeriesX" | "XboxSeriesS" | "Scarlett" => Some("Xbox Series X|S"),
        "XboxOne" => Some("Xbox One"),
        "Xbox360" => Some("Xbox 360"),
        "Win32" | "PC" | "Windows" | "WindowsOneCore" | "WindowsPC" => Some("Xbox PC"),
        "Cloud" | "xCloud" => Some("Xbox Cloud"),
        _ => None,
    }
}

fn format_platforms(devices: &[String]) -> String {
    let mut labels = Vec::new();
    for device in devices {
        if let Some(label) = format_device(device) {
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    if labels.is_empty() {
        "Xbox".into()
    } else {
        labels.join(" · ")
    }
}

fn setting_str(settings: &[ProfileSetting], key: &str) -> Option<String> {
    settings
        .iter()
        .find(|s| s.id == key)
        .and_then(|s| match &s.value {
            Value::String(v) if !v.trim().is_empty() => Some(v.trim().to_owned()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
}

fn unwrap_content(body: &str) -> Result<Value> {
    let value: Value = serde_json::from_str(body).map_err(|_| invalid_response())?;
    if let Some(code) = value.get("code").and_then(Value::as_u64) {
        if code == 401 || code == 403 {
            return Err(AppError::Validation(
                "Chave OpenXBL inválida ou expirada. Gere uma nova chave em xbl.io.".into(),
            ));
        }
        if code == 429 {
            return Err(rate_limit_error());
        }
        if code >= 400 {
            return Err(AppError::Validation(
                "O serviço Xbox (OpenXBL) retornou um erro. Tente novamente mais tarde.".into(),
            ));
        }
    }
    if let Some(content) = value.get("content") {
        return Ok(content.clone());
    }
    Ok(value)
}

pub(crate) fn parse_account(body: &str) -> Result<XboxProfile> {
    let envelope: AccountEnvelope =
        serde_json::from_value(unwrap_content(body)?).map_err(|_| invalid_response())?;
    let user = envelope
        .profile_users
        .into_iter()
        .next()
        .filter(|u| !u.id.trim().is_empty())
        .ok_or_else(invalid_response)?;
    let gamertag = setting_str(&user.settings, "Gamertag")
        .or_else(|| setting_str(&user.settings, "ModernGamertag"));
    let gamerscore = setting_str(&user.settings, "Gamerscore").and_then(|s| s.parse::<i64>().ok());
    let avatar_url = setting_str(&user.settings, "GameDisplayPicRaw");
    Ok(XboxProfile {
        xuid: user.id.trim().to_owned(),
        gamertag,
        gamerscore,
        avatar_url,
    })
}

pub(crate) fn parse_titles(body: &str) -> Result<Vec<SyncedGameEntry>> {
    let envelope: TitlesEnvelope =
        serde_json::from_value(unwrap_content(body)?).map_err(|_| invalid_response())?;
    let mut entries = Vec::new();
    for raw in envelope.titles {
        if raw
            .kind
            .as_deref()
            .is_some_and(|k| !k.is_empty() && !k.eq_ignore_ascii_case("game"))
        {
            continue;
        }
        let title = raw.name.trim();
        let external_id = raw.title_id.trim();
        if title.is_empty() || external_id.is_empty() {
            continue;
        }
        let achievement = raw.achievement;
        let last_played_at = raw
            .title_history
            .and_then(|h| h.last_time_played)
            .filter(|s| !s.trim().is_empty());
        entries.push(SyncedGameEntry {
            external_id: external_id.to_owned(),
            title: title.to_owned(),
            platform: Some(format_platforms(&raw.devices)),
            cover_url: raw.display_image.as_deref().and_then(normalize_cover_url),
            external_url: None,
            playtime_minutes: 0,
            playtime_recent_minutes: 0,
            achievements_unlocked: achievement.as_ref().and_then(|a| a.current_achievements),
            achievements_total: achievement.as_ref().and_then(|a| a.total_achievements),
            gamerscore_current: achievement.as_ref().and_then(|a| a.current_gamerscore),
            gamerscore_total: achievement.as_ref().and_then(|a| a.total_gamerscore),
            last_played_at,
        });
    }
    Ok(entries)
}

fn is_system_xbox_title(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "" | "home" | "xbox app" | "xbox home" | "dashboard" | "online" | "settings"
    )
}

pub(crate) fn parse_presence(body: &str) -> Option<GameNowPlaying> {
    let value = unwrap_content(body).ok()?;
    let users: Vec<PresenceUser> = if let Some(arr) = value.get("presenceUsers") {
        serde_json::from_value(arr.clone()).ok()?
    } else if value.is_array() {
        serde_json::from_value(value).ok()?
    } else {
        vec![serde_json::from_value(value).ok()?]
    };
    for user in users {
        if user
            .state
            .as_deref()
            .is_some_and(|s| !s.eq_ignore_ascii_case("online"))
        {
            continue;
        }
        for device in user.devices {
            let platform = device
                .device_type
                .as_deref()
                .and_then(format_device)
                .unwrap_or("Xbox");
            for title in device.titles {
                let active = title
                    .state
                    .as_deref()
                    .is_none_or(|s| s.eq_ignore_ascii_case("active"));
                let foreground = title
                    .placement
                    .as_deref()
                    .is_none_or(|p| p.eq_ignore_ascii_case("full"));
                if active && foreground && !is_system_xbox_title(&title.name) {
                    return Some(GameNowPlaying {
                        source: GameSource::Xbox,
                        external_id: (!title.id.trim().is_empty())
                            .then(|| title.id.trim().to_owned()),
                        title: title.name.trim().to_owned(),
                        platform: Some(platform.into()),
                        detail: title
                            .activity
                            .and_then(|a| a.rich_presence)
                            .map(|s| s.trim().to_owned())
                            .filter(|s| !s.is_empty()),
                        cover_url: None,
                    });
                }
            }
        }
    }
    None
}

impl IntegrationsState {
    async fn xbox_get(&self, path: &str, api_key: &str) -> Result<String> {
        self.xbox_get_at(OPENXBL_BASE, path, api_key).await
    }

    async fn xbox_get_at(&self, base: &str, path: &str, api_key: &str) -> Result<String> {
        // Todas as rotas (presença, perfil e conquistas) compartilham o orçamento.
        // O lock também impede que outra chamada comece antes de observar um 429.
        let mut rate_limit = self.xbox_rate_limit.lock().await;
        if !rate_limit.try_acquire(Instant::now()) {
            return Err(rate_limit_error());
        }
        let response = self
            .http
            .get(format!("{base}{path}"))
            .header("X-Authorization", api_key)
            .header("Accept", "application/json")
            .header("Accept-Language", "pt-BR,en-US;q=0.9")
            .send()
            .await
            .map_err(|_| {
                AppError::Validation(
                    "Não foi possível conectar ao Xbox (OpenXBL). Seus jogos locais continuam disponíveis."
                        .into(),
                )
            })?;
        let retry_after_seconds = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value.parse::<u64>().ok().or_else(|| {
                    chrono::DateTime::parse_from_rfc2822(value)
                        .ok()
                        .map(|date| {
                            (date.timestamp() - chrono::Utc::now().timestamp()).max(0) as u64
                        })
                })
            });
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(AppError::Validation(
                    "Chave OpenXBL inválida ou expirada. Gere uma nova chave em xbl.io.".into(),
                ));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                rate_limit.on_rate_limited(Instant::now(), retry_after_seconds);
                return Err(rate_limit_error());
            }
            status if !status.is_success() => {
                return Err(AppError::Validation(
                    "O serviço Xbox (OpenXBL) está indisponível no momento. Tente novamente mais tarde."
                        .into(),
                ));
            }
            _ => {}
        }
        let body = response.bytes().await.map_err(|_| invalid_response())?;
        if body.len() > 8 * 1024 * 1024 {
            return Err(invalid_response());
        }
        let body = String::from_utf8(body.to_vec()).map_err(|_| invalid_response())?;
        // O OpenXBL também pode devolver o código de erro no envelope JSON.
        if serde_json::from_str::<OpenXblResponseCode>(&body)
            .ok()
            .and_then(|envelope| envelope.code)
            == Some(429)
        {
            rate_limit.on_rate_limited(Instant::now(), retry_after_seconds);
            return Err(rate_limit_error());
        }
        Ok(body)
    }

    pub async fn xbox_status(&self, db: &Database) -> Result<XboxStatus> {
        let has_key = self.secrets.get(XBOX_API_KEY)?.is_some();
        let xuid = db.setting_string(XBOX_XUID).await?;
        let gamerscore = db
            .get_setting(XBOX_GAMERSCORE)
            .await?
            .and_then(|v| v.as_i64());
        Ok(XboxStatus {
            connected: has_key && xuid.is_some(),
            xuid,
            gamertag: db.setting_string(XBOX_GAMERTAG).await?,
            gamerscore,
            avatar_url: db.setting_string(XBOX_AVATAR).await?,
            last_synced_at: db.setting_string(XBOX_LAST_SYNC).await?,
        })
    }

    pub async fn connect_xbox(&self, db: &Database, api_key: &str) -> Result<XboxStatus> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(AppError::Validation(
                "Informe sua chave de API do OpenXBL (xbl.io).".into(),
            ));
        }
        let account_body = self.xbox_get("/account", api_key).await?;
        let profile = parse_account(&account_body)?;
        self.secrets.set(XBOX_API_KEY, api_key)?;
        db.save_game_settings(&[
            (XBOX_XUID, Some(json!(profile.xuid))),
            (XBOX_GAMERTAG, profile.gamertag.map(|v| json!(v))),
            (XBOX_GAMERSCORE, profile.gamerscore.map(|v| json!(v))),
            (XBOX_AVATAR, profile.avatar_url.map(|v| json!(v))),
        ])
        .await?;
        let _ = self.sync_xbox(db).await;
        self.xbox_presence_cache.lock().await.clear();
        self.xbox_status(db).await
    }

    pub async fn sync_xbox(&self, db: &Database) -> Result<GameSyncSummary> {
        let api_key = self.secrets.get(XBOX_API_KEY)?.ok_or_else(|| {
            AppError::Validation("Conecte sua conta Xbox nos Ajustes primeiro.".into())
        })?;
        let body = self.xbox_get("/achievements", &api_key).await?;
        let entries = parse_titles(&body)?;
        let extra = match self
            .xbox_get("/account", &api_key)
            .await
            .and_then(|b| parse_account(&b))
        {
            Ok(profile) => vec![
                (XBOX_XUID, Some(json!(profile.xuid))),
                (XBOX_GAMERTAG, profile.gamertag.map(|v| json!(v))),
                (XBOX_GAMERSCORE, profile.gamerscore.map(|v| json!(v))),
                (XBOX_AVATAR, profile.avatar_url.map(|v| json!(v))),
            ],
            Err(_) => Vec::new(),
        };
        db.upsert_synced_games(GameSource::Xbox, entries, XBOX_LAST_SYNC, &extra)
            .await
    }

    pub async fn xbox_now_playing(&self, db: &Database) -> Result<Option<GameNowPlaying>> {
        // Uma única atualização por vez, mesmo com várias janelas do app.
        let mut cache = self.xbox_presence_cache.lock().await;
        let Some(api_key) = self.secrets.get(XBOX_API_KEY)? else {
            return Ok(None);
        };
        if let Some(cached) = cache.cached(Instant::now()) {
            return Ok(cached);
        }
        // Cache negativo inclusive em falhas de rede/429: não insistir a cada
        // consulta da interface, nem exibir um jogo antigo como ativo.
        cache.record(Instant::now(), None);
        let body = self.xbox_get("/presence", &api_key).await?;
        let Some(mut playing) = parse_presence(&body) else {
            return Ok(None);
        };
        if let Ok((cover, in_steam)) = db
            .find_game_presence_match(
                GameSource::Xbox,
                playing.external_id.as_deref(),
                &playing.title,
            )
            .await
        {
            if let Some(url) = cover {
                playing.cover_url = Some(url);
            }
            if in_steam && playing.platform.as_deref() == Some("Xbox PC") {
                playing.source = GameSource::Steam;
                playing.platform = Some("Steam".into());
            }
        }
        if playing.cover_url.is_none() {
            playing.cover_url = self.resolve_cover_for_title(&playing.title).await;
        }
        cache.record(Instant::now(), Some(playing.clone()));
        Ok(Some(playing))
    }

    pub async fn disconnect_xbox(&self, db: &Database) -> Result<()> {
        self.secrets.delete(XBOX_API_KEY)?;
        self.xbox_presence_cache.lock().await.clear();
        db.clear_game_source(GameSource::Xbox, "integrations.xbox.")
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn http_and_envelope_429_block_other_endpoints() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        for (status, body) in [
            ("429 Too Many Requests", "{}"),
            ("200 OK", r#"{"code":429,"content":null}"#),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(socket.read_u8().await.unwrap());
                }
                assert!(String::from_utf8_lossy(&request).starts_with("GET /presence "));
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nRetry-After: 7200\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            });
            let clients = super::super::MediaClients::new().unwrap();
            let mut state = IntegrationsState::new(&clients);
            state.http = reqwest::Client::builder().no_proxy().build().unwrap();
            let error = state
                .xbox_get_at(&base, "/presence", "test-only")
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), rate_limit_error().to_string());
            server.await.unwrap();
            // O servidor já foi fechado: a proteção local precisa impedir a
            // requisição, inclusive para outra rota e sem depender da rede.
            for path in ["/account", "/achievements", "/presence"] {
                let error = state
                    .xbox_get_at(&base, path, "test-only")
                    .await
                    .unwrap_err();
                assert_eq!(error.to_string(), rate_limit_error().to_string());
            }
            assert!(!state
                .xbox_rate_limit
                .lock()
                .await
                .try_acquire(Instant::now() + std::time::Duration::from_secs(3600)));
        }
    }

    #[test]
    fn parses_openxbl_account_titles_and_presence() {
        let account = r#"{
            "profileUsers": [{
                "id": "2533274792093122",
                "settings": [
                    {"id": "Gamertag", "value": "JoaoXbox"},
                    {"id": "Gamerscore", "value": "14850"},
                    {"id": "GameDisplayPicRaw", "value": "https://images-eds-ssl.xboxlive.com/avatar.png"}
                ]
            }]
        }"#;
        let profile = parse_account(account).unwrap();
        assert_eq!(profile.xuid, "2533274792093122");
        assert_eq!(profile.gamertag.as_deref(), Some("JoaoXbox"));
        assert_eq!(profile.gamerscore, Some(14850));

        let titles = r#"{
            "titles": [
                {
                    "titleId": "1452924331",
                    "name": "Halo Infinite",
                    "type": "Game",
                    "devices": ["XboxSeries", "Windows"],
                    "displayImage": "https://images-eds-ssl.xboxlive.com/halo.png",
                    "achievement": {
                        "currentAchievements": 28,
                        "totalAchievements": 120,
                        "currentGamerscore": 420,
                        "totalGamerscore": 1600
                    },
                    "titleHistory": {"lastTimePlayed": "2026-12-16T21:00:00Z"}
                },
                {
                    "titleId": "999",
                    "name": "Netflix",
                    "type": "Application",
                    "devices": ["XboxOne"]
                }
            ]
        }"#;
        let parsed = parse_titles(titles).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Halo Infinite");
        assert_eq!(
            parsed[0].platform.as_deref(),
            Some("Xbox Series X|S · Xbox PC")
        );
        assert_eq!(parsed[0].achievements_unlocked, Some(28));
        assert_eq!(parsed[0].achievements_total, Some(120));
        assert_eq!(parsed[0].gamerscore_current, Some(420));
        assert_eq!(parsed[0].gamerscore_total, Some(1600));

        let presence = r#"{
            "code": 200,
            "content": {
                "xuid": "2533274792093122",
                "state": "Online",
                "devices": [{
                    "type": "XboxSeriesX",
                    "titles": [
                        {"id": "1", "name": "Home", "placement": "Background", "state": "Active"},
                        {
                            "id": "1452924331",
                            "name": "Halo Infinite",
                            "placement": "Full",
                            "state": "Active",
                            "activity": {"richPresence": "Campanha · Zeta Halo"}
                        }
                    ]
                }]
            }
        }"#;
        let playing = parse_presence(presence).unwrap();
        assert_eq!(playing.source, GameSource::Xbox);
        assert_eq!(playing.title, "Halo Infinite");
        assert_eq!(playing.platform.as_deref(), Some("Xbox Series X|S"));
        assert_eq!(playing.detail.as_deref(), Some("Campanha · Zeta Halo"));

        let wrapped_account = format!(r#"{{"code":200,"content":{account}}}"#);
        assert_eq!(parse_account(&wrapped_account).unwrap(), profile);
        let wrapped_titles = format!(r#"{{"code":200,"content":{titles}}}"#);
        assert_eq!(parse_titles(&wrapped_titles).unwrap().len(), 1);
    }
}
