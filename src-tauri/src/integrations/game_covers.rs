use super::IntegrationsState;
use crate::{
    db::{
        games::{
            normalize_cover_url, normalize_game_title, GameFilter, GameSource,
            GAMES_COVERS_AUDITED_AT, STEAM_LAST_SYNC,
        },
        timestamp, Database,
    },
    error::Result,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

const STEAM_STORE_BASE: &str = "https://store.steampowered.com";
const WIKIPEDIA_API: &str = "https://en.wikipedia.org/w/api.php";

#[derive(Deserialize)]
struct StoreSearchResponse {
    #[serde(default)]
    items: Vec<StoreSearchItem>,
}

#[derive(Deserialize)]
struct StoreSearchItem {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    tiny_image: Option<String>,
}

fn steam_library_cover(appid: u64) -> String {
    format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg")
}

fn steam_header_cover(appid: u64) -> String {
    format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg")
}

fn clean_search_title(title: &str) -> String {
    title
        .chars()
        .filter(|ch| !matches!(ch, '™' | '®' | '©'))
        .collect::<String>()
        .trim()
        .to_owned()
}

fn is_dlc_or_soundtrack(normalized: &str) -> bool {
    [
        "soundtrack",
        "ost",
        "dlc",
        "season pass",
        "character pass",
        "ultimate pass",
        "year 1",
        "year 2",
        "year 3",
        "year 4",
        "starter pack",
        "bundle",
    ]
    .iter()
    .any(|word| normalized.contains(word))
}

pub(crate) fn pick_steam_store_match(body: &str, query: &str) -> Option<(u64, Option<String>)> {
    let parsed: StoreSearchResponse = serde_json::from_str(body).ok()?;
    let target = normalize_game_title(query);
    if target.is_empty() {
        return None;
    }
    if let Some(exact) = parsed
        .items
        .iter()
        .find(|item| normalize_game_title(&item.name) == target)
    {
        return Some((exact.id, exact.tiny_image.clone()));
    }
    if target.len() >= 5 {
        if let Some(prefix) = parsed.items.iter().find(|item| {
            let norm = normalize_game_title(&item.name);
            !is_dlc_or_soundtrack(&norm)
                && (norm.starts_with(&format!("{target} "))
                    || norm.strip_suffix(" demo") == Some(target.as_str()))
        }) {
            return Some((prefix.id, prefix.tiny_image.clone()));
        }
    }
    None
}

pub(crate) fn parse_steam_appdetails_header(body: &str, appid: u64) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let entry = value.get(appid.to_string())?;
    if !entry.get("success").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let data = entry.get("data")?;
    data.get("header_image")
        .or_else(|| data.get("capsule_image"))
        .and_then(Value::as_str)
        .and_then(normalize_cover_url)
}

fn strip_trailing_parens(title: &str) -> &str {
    let trimmed = title.trim();
    if let Some(open) = trimmed.rfind('(') {
        if trimmed.ends_with(')') && open > 0 {
            return trimmed[..open].trim();
        }
    }
    trimmed
}

pub(crate) fn parse_wikipedia_cover(body: &str, target_title: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let pages = value.get("query")?.get("pages")?.as_object()?;
    let target = normalize_game_title(target_title);
    if target.is_empty() {
        return None;
    }
    let mut ordered: Vec<&Value> = pages.values().collect();
    ordered.sort_by_key(|p| p.get("index").and_then(Value::as_u64).unwrap_or(u64::MAX));
    for page in ordered {
        let Some(page_title) = page.get("title").and_then(Value::as_str) else {
            continue;
        };
        let Some(thumb) = page
            .get("thumbnail")
            .and_then(|t| t.get("source"))
            .and_then(Value::as_str)
            .and_then(normalize_cover_url)
        else {
            continue;
        };
        let clean = strip_trailing_parens(page_title);
        if normalize_game_title(clean) == target {
            return Some(thumb);
        }
    }
    None
}

fn strip_ea_prefix(clean: &str) -> String {
    let lower = clean.to_ascii_lowercase();
    if lower.starts_with("ea sports ") {
        clean["ea sports ".len()..].trim().to_owned()
    } else {
        clean.to_owned()
    }
}

impl IntegrationsState {
    async fn head_ok(&self, url: &str) -> bool {
        self.http
            .head(url)
            .send()
            .await
            .is_ok_and(|res| res.status().is_success())
    }

    pub(crate) async fn resolve_steam_appid_cover(&self, appid: u64) -> Option<String> {
        let vertical = steam_library_cover(appid);
        if self.head_ok(&vertical).await {
            return Some(vertical);
        }
        let header = steam_header_cover(appid);
        if self.head_ok(&header).await {
            return Some(header);
        }
        let response = self
            .http
            .get(format!("{STEAM_STORE_BASE}/api/appdetails"))
            .query(&[("appids", appid.to_string()), ("filters", "basic".into())])
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let body = response.text().await.ok()?;
        parse_steam_appdetails_header(&body, appid)
    }

    async fn resolve_cover_via_steam_search(&self, title: &str) -> Option<String> {
        let clean = clean_search_title(title);
        if clean.is_empty() {
            return None;
        }
        let mut queries = vec![clean.clone()];
        let lower = clean.to_ascii_lowercase();
        if let Some(stripped) = lower.strip_suffix(" demo") {
            let trimmed = clean[..stripped.len()].trim();
            if !trimmed.is_empty() {
                queries.push(trimmed.to_owned());
            }
        }
        for query in queries {
            let Ok(response) = self
                .http
                .get(format!("{STEAM_STORE_BASE}/api/storesearch/"))
                .query(&[("term", query.as_str()), ("l", "english"), ("cc", "US")])
                .send()
                .await
            else {
                continue;
            };
            if !response.status().is_success() {
                continue;
            }
            let Ok(body) = response.text().await else {
                continue;
            };
            if let Some((appid, tiny)) = pick_steam_store_match(&body, &query) {
                if let Some(cover) = self.resolve_steam_appid_cover(appid).await {
                    return Some(cover);
                }
                if let Some(fallback) = tiny.as_deref().and_then(normalize_cover_url) {
                    return Some(fallback);
                }
            }
        }
        None
    }

    async fn resolve_cover_via_wikipedia(&self, title: &str) -> Option<String> {
        let clean = strip_ea_prefix(&clean_search_title(title));
        if clean.is_empty() {
            return None;
        }
        let query = format!("{clean} video game");
        let response = self
            .http
            .get(WIKIPEDIA_API)
            .query(&[
                ("action", "query"),
                ("generator", "search"),
                ("gsrsearch", query.as_str()),
                ("gsrlimit", "4"),
                ("prop", "pageimages"),
                ("piprop", "thumbnail"),
                ("pithumbsize", "600"),
                ("pilicense", "any"),
                ("format", "json"),
            ])
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let body = response.text().await.ok()?;
        parse_wikipedia_cover(&body, &clean)
    }

    pub(crate) async fn resolve_cover_for_title(&self, title: &str) -> Option<String> {
        if let Some(url) = self.resolve_cover_via_steam_search(title).await {
            return Some(url);
        }
        self.resolve_cover_via_wikipedia(title).await
    }

    pub async fn enrich_missing_game_covers(&self, db: &Database, force_audit: bool) -> Result<usize> {
        let _guard = self.covers.lock().await;
        let games = db.list_games(GameFilter::default()).await?;
        if games.is_empty() {
            return Ok(0);
        }

        let last_audit = db.setting_string(GAMES_COVERS_AUDITED_AT).await?;
        let last_steam_sync = db.setting_string(STEAM_LAST_SYNC).await?;
        let audit_steam_library = force_audit
            || last_audit.is_none()
            || last_steam_sync
                .as_deref()
                .is_some_and(|sync| last_audit.as_deref().is_none_or(|audit| sync > audit));

        let mut updated = 0;

        for game in games {
            let needs_missing_cover = game.cover_url.is_none();
            let needs_steam_audit = audit_steam_library
                && game.source == GameSource::Steam
                && game
                    .cover_url
                    .as_deref()
                    .is_some_and(|u| u.ends_with("/library_600x900.jpg"));

            if !needs_missing_cover && !needs_steam_audit {
                continue;
            }

            if !force_audit && self.cover_attempts.lock().await.contains(&game.id) {
                continue;
            }
            self.cover_attempts.lock().await.insert(game.id.clone());

            let resolved = if game.source == GameSource::Steam {
                if let Some(appid) = game
                    .external_id
                    .as_deref()
                    .and_then(|id| id.parse::<u64>().ok())
                {
                    if needs_steam_audit
                        && game
                            .cover_url
                            .as_deref()
                            .is_some_and(|u| u.ends_with("/library_600x900.jpg"))
                    {
                        if self.head_ok(&steam_library_cover(appid)).await {
                            None
                        } else {
                            self.resolve_steam_appid_cover(appid).await
                        }
                    } else {
                        self.resolve_steam_appid_cover(appid).await
                    }
                } else {
                    self.resolve_cover_for_title(&game.title).await
                }
            } else {
                self.resolve_cover_for_title(&game.title).await
            };

            if let Some(url) = resolved {
                if game.cover_url.as_deref() != Some(url.as_str()) {
                    db.set_game_cover(&game.id, &url).await?;
                    updated += 1;
                }
            }
        }

        if audit_steam_library {
            let now = timestamp(Utc::now());
            let _ = db
                .save_game_settings(&[(GAMES_COVERS_AUDITED_AT, Some(json!(now)))])
                .await;
        }

        Ok(updated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_exact_steam_store_match_ignoring_trademarks_and_skips_dlcs() {
        let body = r#"{
            "items": [
                {"id": 4412690, "name": "Street Fighter™ 6 - Year 4 Ultimate Pass", "tiny_image": "https://shared.akamai.steamstatic.com/dlc.jpg"},
                {"id": 1364780, "name": "Street Fighter™ 6", "tiny_image": "https://shared.akamai.steamstatic.com/sf6.jpg"}
            ]
        }"#;
        let matched = pick_steam_store_match(body, "Street Fighter 6").unwrap();
        assert_eq!(matched.0, 1364780);

        let demo_only = r#"{
            "items": [
                {"id": 2117950, "name": "Bloons TD 6 Soundtrack", "tiny_image": null},
                {"id": 960090, "name": "Bloons TD 6", "tiny_image": "https://shared.akamai.steamstatic.com/btd6.jpg"}
            ]
        }"#;
        let btd = pick_steam_store_match(demo_only, "Bloons TD 6").unwrap();
        assert_eq!(btd.0, 960090);
    }

    #[test]
    fn parses_steam_appdetails_hashed_header_image() {
        let body = r#"{
            "3393110": {
                "success": true,
                "data": {
                    "name": "AION 2",
                    "header_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3393110/abc123/header.jpg"
                }
            }
        }"#;
        assert_eq!(
            parse_steam_appdetails_header(body, 3393110).as_deref(),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3393110/abc123/header.jpg")
        );
        assert!(parse_steam_appdetails_header(r#"{"3393110":{"success":false}}"#, 3393110).is_none());
    }

    #[test]
    fn parses_wikipedia_cover_only_for_exact_game_title() {
        let body = r#"{
            "query": {
                "pages": {
                    "1": {"index": 1, "title": "2XKO"},
                    "2": {"index": 2, "title": "The Game Awards 2025", "thumbnail": {"source": "https://upload.wikimedia.org/tga.jpg"}}
                }
            }
        }"#;
        assert!(parse_wikipedia_cover(body, "2XKO").is_none());

        let exact = r#"{
            "query": {
                "pages": {
                    "1": {"index": 1, "title": "FIFA (video game series)", "thumbnail": {"source": "https://upload.wikimedia.org/logo.png"}},
                    "2": {"index": 2, "title": "FIFA 23 (video game)", "thumbnail": {"source": "https://upload.wikimedia.org/fifa23.jpg"}}
                }
            }
        }"#;
        assert_eq!(
            parse_wikipedia_cover(exact, "FIFA 23").as_deref(),
            Some("https://upload.wikimedia.org/fifa23.jpg")
        );
    }
}
