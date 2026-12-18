use super::{invalid_response, secrets::STEAM_API_KEY, IntegrationsState};
use crate::{
    db::{
        games::{
            GameNowPlaying, GameSource, GameSyncSummary, SyncedGameEntry, MIN_PLAYTIME_MINUTES,
            STEAM_AVATAR, STEAM_ID, STEAM_LAST_SYNC, STEAM_PERSONA, STEAM_PROFILE,
        },
        timestamp, Database,
    },
    error::{AppError, Result},
};
use chrono::{DateTime, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

const STEAM_API_BASE: &str = "https://api.steampowered.com";
const MAX_ACHIEVEMENT_FETCHES: usize = 5;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamStatus {
    pub connected: bool,
    pub steam_id: Option<String>,
    pub persona_name: Option<String>,
    pub avatar_url: Option<String>,
    pub profile_url: Option<String>,
    pub last_synced_at: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SteamIdentifier {
    SteamId64(String),
    Vanity(String),
}

pub(crate) fn parse_identifier(raw: &str) -> Result<SteamIdentifier> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Informe seu SteamID64 ou o nome do perfil da Steam.".into(),
        ));
    }
    let lowered = trimmed.to_ascii_lowercase();
    if let Some(idx) = lowered.find("steamcommunity.com/profiles/") {
        let rest = &trimmed[idx + "steamcommunity.com/profiles/".len()..];
        let segment = rest.split('/').next().unwrap_or("");
        return validate_steam_id64(segment).map(SteamIdentifier::SteamId64);
    }
    if let Some(idx) = lowered.find("steamcommunity.com/id/") {
        let rest = &trimmed[idx + "steamcommunity.com/id/".len()..];
        let segment = rest.split('/').next().unwrap_or("");
        return validate_vanity(segment).map(SteamIdentifier::Vanity);
    }
    if trimmed.len() == 17 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(SteamIdentifier::SteamId64(trimmed.to_owned()));
    }
    validate_vanity(trimmed).map(SteamIdentifier::Vanity)
}

fn validate_steam_id64(value: &str) -> Result<String> {
    if value.len() == 17 && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(value.to_owned())
    } else {
        Err(AppError::Validation(
            "SteamID64 inválido. Use os 17 dígitos do seu perfil Steam.".into(),
        ))
    }
}

fn validate_vanity(value: &str) -> Result<String> {
    if (2..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Ok(value.to_owned())
    } else {
        Err(AppError::Validation(
            "Use seu SteamID64 (17 dígitos), URL do perfil ou nome personalizado da Steam.".into(),
        ))
    }
}

fn cover_url(appid: u64) -> String {
    format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg")
}

fn store_url(appid: u64) -> String {
    format!("https://store.steampowered.com/app/{appid}")
}

#[derive(Deserialize)]
struct VanityEnvelope {
    response: VanityResponse,
}
#[derive(Deserialize)]
struct VanityResponse {
    success: u32,
    steamid: Option<String>,
}

#[derive(Deserialize)]
struct SummariesEnvelope {
    response: SummariesResponse,
}
#[derive(Deserialize)]
struct SummariesResponse {
    #[serde(default)]
    players: Vec<SteamPlayer>,
}
#[derive(Deserialize)]
pub(crate) struct SteamPlayer {
    pub steamid: String,
    pub personaname: Option<String>,
    pub avatarfull: Option<String>,
    pub profileurl: Option<String>,
    pub gameid: Option<String>,
    pub gameextrainfo: Option<String>,
}

#[derive(Deserialize)]
struct GamesEnvelope {
    response: GamesResponse,
}
#[derive(Deserialize)]
struct GamesResponse {
    #[serde(default)]
    games: Vec<SteamGameRaw>,
}
#[derive(Deserialize)]
pub(crate) struct SteamGameRaw {
    pub appid: u64,
    pub name: Option<String>,
    #[serde(default)]
    pub playtime_forever: i64,
    #[serde(default)]
    pub playtime_2weeks: i64,
    pub rtime_last_played: Option<i64>,
}

#[derive(Deserialize)]
struct AchievementsEnvelope {
    playerstats: Option<PlayerStats>,
}
#[derive(Deserialize)]
struct PlayerStats {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    achievements: Vec<SteamAchievement>,
}
#[derive(Deserialize)]
struct SteamAchievement {
    #[serde(default)]
    achieved: u8,
}

pub(crate) fn merge_steam_games(
    owned: Vec<SteamGameRaw>,
    recent: Vec<SteamGameRaw>,
) -> Vec<SyncedGameEntry> {
    let mut by_app: HashMap<u64, SyncedGameEntry> = HashMap::new();
    for raw in owned.into_iter().chain(recent) {
        let name = raw
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let last_played = raw
            .rtime_last_played
            .filter(|ts| *ts > 0)
            .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0))
            .map(timestamp);

        by_app
            .entry(raw.appid)
            .and_modify(|existing| {
                if let Some(title) = &name {
                    existing.title = title.clone();
                }
                existing.playtime_minutes =
                    existing.playtime_minutes.max(raw.playtime_forever.max(0));
                existing.playtime_recent_minutes = existing
                    .playtime_recent_minutes
                    .max(raw.playtime_2weeks.max(0));
                if let Some(lp) = &last_played {
                    if existing
                        .last_played_at
                        .as_deref()
                        .is_none_or(|cur| lp.as_str() > cur)
                    {
                        existing.last_played_at = Some(lp.clone());
                    }
                }
            })
            .or_insert_with(|| SyncedGameEntry {
                external_id: raw.appid.to_string(),
                title: name.unwrap_or_else(|| format!("Steam App {}", raw.appid)),
                platform: Some("Steam".into()),
                cover_url: Some(cover_url(raw.appid)),
                external_url: Some(store_url(raw.appid)),
                playtime_minutes: raw.playtime_forever.max(0),
                playtime_recent_minutes: raw.playtime_2weeks.max(0),
                achievements_unlocked: None,
                achievements_total: None,
                gamerscore_current: None,
                gamerscore_total: None,
                last_played_at: last_played,
            });
    }
    // Ignora jogos da biblioteca Steam com até 10 minutos jogados para manter a lista relevante.
    let mut list: Vec<_> = by_app
        .into_values()
        .filter(|g| g.playtime_minutes > MIN_PLAYTIME_MINUTES)
        .collect();
    list.sort_by(|a, b| {
        b.playtime_recent_minutes
            .cmp(&a.playtime_recent_minutes)
            .then_with(|| b.last_played_at.cmp(&a.last_played_at))
            .then_with(|| b.playtime_minutes.cmp(&a.playtime_minutes))
            .then_with(|| a.title.cmp(&b.title))
    });
    list
}

pub(crate) fn parse_achievements(body: &str) -> Option<(i64, i64)> {
    let parsed: AchievementsEnvelope = serde_json::from_str(body).ok()?;
    let stats = parsed.playerstats?;
    if !stats.success || stats.achievements.is_empty() {
        return None;
    }
    let total = stats.achievements.len() as i64;
    let unlocked = stats
        .achievements
        .iter()
        .filter(|a| a.achieved != 0)
        .count() as i64;
    Some((unlocked, total))
}

pub(crate) fn player_now_playing(player: &SteamPlayer) -> Option<GameNowPlaying> {
    let title = player
        .gameextrainfo
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let external_id = player
        .gameid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let cover = external_id
        .as_deref()
        .and_then(|id| id.parse::<u64>().ok())
        .map(cover_url);
    Some(GameNowPlaying {
        source: GameSource::Steam,
        external_id,
        title: title.to_owned(),
        platform: Some("Steam".into()),
        detail: None,
        cover_url: cover,
    })
}

impl IntegrationsState {
    async fn steam_get(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        let response = self
            .http
            .get(format!("{STEAM_API_BASE}{path}"))
            .query(query)
            .send()
            .await
            .map_err(|_| {
                AppError::Validation(
                    "Não foi possível conectar à Steam. Seus jogos locais continuam disponíveis."
                        .into(),
                )
            })?;
        match response.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Err(AppError::Validation(
                    "Chave da Steam API inválida ou sem permissão. Confira a chave em steamcommunity.com/dev/apikey."
                        .into(),
                ));
            }
            StatusCode::TOO_MANY_REQUESTS => {
                return Err(AppError::Validation(
                    "Limite temporário da API da Steam atingido. Tente novamente em alguns minutos."
                        .into(),
                ));
            }
            status if !status.is_success() => {
                return Err(AppError::Validation(
                    "A API da Steam está indisponível no momento. Tente novamente mais tarde."
                        .into(),
                ));
            }
            _ => {}
        }
        let body = response.bytes().await.map_err(|_| invalid_response())?;
        if body.len() > 8 * 1024 * 1024 {
            return Err(invalid_response());
        }
        String::from_utf8(body.to_vec()).map_err(|_| invalid_response())
    }

    async fn resolve_steam_id(&self, api_key: &str, input: &str) -> Result<String> {
        match parse_identifier(input)? {
            SteamIdentifier::SteamId64(id) => Ok(id),
            SteamIdentifier::Vanity(vanity) => {
                let body = self
                    .steam_get(
                        "/ISteamUser/ResolveVanityURL/v1/",
                        &[("key", api_key), ("vanityurl", &vanity)],
                    )
                    .await?;
                let parsed: VanityEnvelope =
                    serde_json::from_str(&body).map_err(|_| invalid_response())?;
                if parsed.response.success == 1 {
                    parsed.response.steamid.ok_or_else(invalid_response)
                } else {
                    Err(AppError::Validation(
                        "Perfil da Steam não encontrado. Verifique o nome personalizado ou informe o SteamID64."
                            .into(),
                    ))
                }
            }
        }
    }

    async fn fetch_steam_player(&self, api_key: &str, steam_id: &str) -> Result<SteamPlayer> {
        let body = self
            .steam_get(
                "/ISteamUser/GetPlayerSummaries/v2/",
                &[("key", api_key), ("steamids", steam_id)],
            )
            .await?;
        let parsed: SummariesEnvelope =
            serde_json::from_str(&body).map_err(|_| invalid_response())?;
        parsed.response.players.into_iter().next().ok_or_else(|| {
            AppError::Validation("Perfil da Steam não encontrado para este SteamID64.".into())
        })
    }

    pub async fn steam_status(&self, db: &Database) -> Result<SteamStatus> {
        let has_key = self.secrets.get(STEAM_API_KEY)?.is_some();
        let steam_id = db.setting_string(STEAM_ID).await?;
        Ok(SteamStatus {
            connected: has_key && steam_id.is_some(),
            steam_id,
            persona_name: db.setting_string(STEAM_PERSONA).await?,
            avatar_url: db.setting_string(STEAM_AVATAR).await?,
            profile_url: db.setting_string(STEAM_PROFILE).await?,
            last_synced_at: db.setting_string(STEAM_LAST_SYNC).await?,
        })
    }

    pub async fn connect_steam(
        &self,
        db: &Database,
        api_key: &str,
        steam_id_or_vanity: &str,
    ) -> Result<SteamStatus> {
        let api_key = api_key.trim();
        if api_key.is_empty() {
            return Err(AppError::Validation(
                "Informe sua Steam Web API Key.".into(),
            ));
        }
        let steam_id = self.resolve_steam_id(api_key, steam_id_or_vanity).await?;
        let player = self.fetch_steam_player(api_key, &steam_id).await?;
        self.secrets.set(STEAM_API_KEY, api_key)?;
        db.save_game_settings(&[
            (STEAM_ID, Some(json!(player.steamid))),
            (STEAM_PERSONA, player.personaname.map(|v| json!(v))),
            (STEAM_AVATAR, player.avatarfull.map(|v| json!(v))),
            (STEAM_PROFILE, player.profileurl.map(|v| json!(v))),
        ])
        .await?;
        // Tenta sincronizar os jogos logo após conectar, preservando a conexão se a biblioteca estiver privada.
        let _ = self.sync_steam(db).await;
        self.steam_status(db).await
    }

    pub async fn sync_steam(&self, db: &Database) -> Result<GameSyncSummary> {
        let api_key = self.secrets.get(STEAM_API_KEY)?.ok_or_else(|| {
            AppError::Validation("Conecte sua conta Steam nos Ajustes primeiro.".into())
        })?;
        let steam_id = db.setting_string(STEAM_ID).await?.ok_or_else(|| {
            AppError::Validation("Conecte sua conta Steam nos Ajustes primeiro.".into())
        })?;

        let owned_body = self
            .steam_get(
                "/IPlayerService/GetOwnedGames/v1/",
                &[
                    ("key", &api_key),
                    ("steamid", &steam_id),
                    ("include_appinfo", "1"),
                    ("include_played_free_games", "1"),
                ],
            )
            .await?;
        let owned: GamesEnvelope =
            serde_json::from_str(&owned_body).map_err(|_| invalid_response())?;

        let recent_games = match self
            .steam_get(
                "/IPlayerService/GetRecentlyPlayedGames/v1/",
                &[("key", &api_key), ("steamid", &steam_id), ("count", "20")],
            )
            .await
        {
            Ok(body) => serde_json::from_str::<GamesEnvelope>(&body)
                .map(|env| env.response.games)
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        };

        let mut entries = merge_steam_games(owned.response.games, recent_games);

        // Busca conquistas apenas dos jogos mais recentes para evitar limite de taxa da Steam.
        for entry in entries.iter_mut().take(MAX_ACHIEVEMENT_FETCHES) {
            if entry.playtime_recent_minutes == 0 && entry.last_played_at.is_none() {
                continue;
            }
            if let Ok(body) = self
                .steam_get(
                    "/ISteamUserStats/GetPlayerAchievements/v1/",
                    &[
                        ("key", &api_key),
                        ("steamid", &steam_id),
                        ("appid", &entry.external_id),
                    ],
                )
                .await
            {
                if let Some((unlocked, total)) = parse_achievements(&body) {
                    entry.achievements_unlocked = Some(unlocked);
                    entry.achievements_total = Some(total);
                }
            }
        }

        let extra = match self.fetch_steam_player(&api_key, &steam_id).await {
            Ok(player) => vec![
                (STEAM_PERSONA, player.personaname.map(|v| json!(v))),
                (STEAM_AVATAR, player.avatarfull.map(|v| json!(v))),
                (STEAM_PROFILE, player.profileurl.map(|v| json!(v))),
            ],
            Err(_) => Vec::new(),
        };

        db.upsert_synced_games(GameSource::Steam, entries, STEAM_LAST_SYNC, &extra)
            .await
    }

    pub async fn steam_now_playing(&self, db: &Database) -> Result<Option<GameNowPlaying>> {
        let Some(api_key) = self.secrets.get(STEAM_API_KEY)? else {
            return Ok(None);
        };
        let Some(steam_id) = db.setting_string(STEAM_ID).await? else {
            return Ok(None);
        };
        let player = self.fetch_steam_player(&api_key, &steam_id).await?;
        let Some(mut playing) = player_now_playing(&player) else {
            return Ok(None);
        };
        if let Ok((Some(stored_cover), _)) = db
            .find_game_presence_match(
                GameSource::Steam,
                playing.external_id.as_deref(),
                &playing.title,
            )
            .await
        {
            playing.cover_url = Some(stored_cover);
        }
        Ok(Some(playing))
    }

    pub async fn disconnect_steam(&self, db: &Database) -> Result<()> {
        self.secrets.delete(STEAM_API_KEY)?;
        db.clear_game_source(GameSource::Steam, "integrations.steam.")
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steam_id_urls_and_vanity_names() {
        assert_eq!(
            parse_identifier("76561198012345678").unwrap(),
            SteamIdentifier::SteamId64("76561198012345678".into())
        );
        assert_eq!(
            parse_identifier("https://steamcommunity.com/profiles/76561198012345678/").unwrap(),
            SteamIdentifier::SteamId64("76561198012345678".into())
        );
        assert_eq!(
            parse_identifier("https://steamcommunity.com/id/meu-perfil/").unwrap(),
            SteamIdentifier::Vanity("meu-perfil".into())
        );
        assert_eq!(
            parse_identifier("  joao_dev ").unwrap(),
            SteamIdentifier::Vanity("joao_dev".into())
        );
        assert!(parse_identifier("").is_err());
        assert!(parse_identifier("nome com espaço").is_err());
    }

    #[test]
    fn merges_owned_and_recent_games_and_parses_achievements() {
        let owned = vec![
            SteamGameRaw {
                appid: 1245620,
                name: Some("Elden Ring".into()),
                playtime_forever: 3200,
                playtime_2weeks: 0,
                rtime_last_played: Some(1_740_000_000),
            },
            SteamGameRaw {
                appid: 413150,
                name: Some("Stardew Valley".into()),
                playtime_forever: 600,
                playtime_2weeks: 0,
                rtime_last_played: Some(1_700_000_000),
            },
            SteamGameRaw {
                appid: 999999,
                name: Some("Nunca Jogado".into()),
                playtime_forever: 0,
                playtime_2weeks: 0,
                rtime_last_played: None,
            },
            SteamGameRaw {
                appid: 100001,
                name: Some("Teste Curto".into()),
                playtime_forever: 10,
                playtime_2weeks: 10,
                rtime_last_played: Some(1_740_000_000),
            },
            SteamGameRaw {
                appid: 100002,
                name: Some("Onze Minutos".into()),
                playtime_forever: 11,
                playtime_2weeks: 0,
                rtime_last_played: Some(1_690_000_000),
            },
        ];
        let recent = vec![SteamGameRaw {
            appid: 1245620,
            name: Some("Elden Ring".into()),
            playtime_forever: 3260,
            playtime_2weeks: 180,
            rtime_last_played: None,
        }];
        let merged = merge_steam_games(owned, recent);
        assert_eq!(merged.len(), 3);
        let titles: Vec<&str> = merged.iter().map(|g| g.title.as_str()).collect();
        assert!(!titles.contains(&"Nunca Jogado"));
        assert!(!titles.contains(&"Teste Curto"));
        assert!(titles.contains(&"Onze Minutos"));
        assert_eq!(merged[0].title, "Elden Ring");
        assert_eq!(merged[0].playtime_minutes, 3260);
        assert_eq!(merged[0].playtime_recent_minutes, 180);
        assert!(merged[0].last_played_at.is_some());
        assert_eq!(
            merged[0].external_url.as_deref(),
            Some("https://store.steampowered.com/app/1245620")
        );

        let body = r#"{"playerstats":{"success":true,"achievements":[{"achieved":1},{"achieved":0},{"achieved":1}]}}"#;
        assert_eq!(parse_achievements(body), Some((2, 3)));
        assert_eq!(
            parse_achievements(r#"{"playerstats":{"success":false}}"#),
            None
        );
    }

    #[test]
    fn extracts_steam_now_playing() {
        let playing = SteamPlayer {
            steamid: "76561198012345678".into(),
            personaname: Some("João".into()),
            avatarfull: None,
            profileurl: None,
            gameid: Some("1245620".into()),
            gameextrainfo: Some("Elden Ring".into()),
        };
        let now = player_now_playing(&playing).unwrap();
        assert_eq!(now.source, GameSource::Steam);
        assert_eq!(now.title, "Elden Ring");
        assert!(now.cover_url.unwrap().contains("1245620"));

        let idle = SteamPlayer {
            gameid: None,
            gameextrainfo: None,
            ..playing
        };
        assert!(player_now_playing(&idle).is_none());
    }
}
