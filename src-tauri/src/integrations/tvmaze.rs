use super::{fetch, invalid_response, MediaClients};
use crate::error::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesSearchHit {
    pub external_id: String,
    pub title: String,
    pub creator: Option<String>,
    pub year: Option<i64>,
    pub cover_url: Option<String>,
    pub external_url: Option<String>,
}

#[derive(Deserialize)]
struct Hit {
    show: Show,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Show {
    id: i64,
    name: String,
    url: Option<String>,
    network: Option<Network>,
    web_channel: Option<Network>,
    premiered: Option<String>,
    image: Option<Image>,
}

#[derive(Deserialize)]
struct Network {
    name: String,
}

#[derive(Deserialize)]
struct Image {
    medium: Option<String>,
    original: Option<String>,
}

pub fn parse_tvmaze_response(body: &str, limit: usize) -> Result<Vec<SeriesSearchHit>> {
    let data: Vec<Hit> = serde_json::from_str(body).map_err(|_| invalid_response())?;
    Ok(data
        .into_iter()
        .take(limit)
        .map(|Hit { show }| SeriesSearchHit {
            external_id: show.id.to_string(),
            title: show.name,
            creator: show.network.or(show.web_channel).map(|n| n.name),
            year: show.premiered.and_then(|s| s.get(..4)?.parse().ok()),
            cover_url: show
                .image
                .and_then(|i| i.medium.or(i.original))
                .map(|s| s.replacen("http://", "https://", 1))
                .filter(|s| s.starts_with("https://")),
            external_url: show.url,
        })
        .collect())
}

impl MediaClients {
    pub async fn search_series(&self, query: &str, limit: usize) -> Result<Vec<SeriesSearchHit>> {
        let query = query.trim();
        let limit = limit.min(20);
        let request = self
            .http
            .get("https://api.tvmaze.com/search/shows")
            .query(&[("q", query)]);
        self.series
            .search(query, limit, fetch(request, None), |body| {
                parse_tvmaze_response(body, limit)
            })
            .await
    }
}

#[test]
fn maps_channels_and_https_images_with_limit() -> Result<()> {
    let body = r#"[
        {"show":{"id":33,"name":"Um","network":{"name":"TV"},"premiered":"2019-07-15",
            "image":{"medium":"http://static.tvmaze.com/1.jpg"},"url":"https://www.tvmaze.com/shows/33"}},
        {"show":{"id":34,"name":"Dois","network":null,"webChannel":{"name":"Web"},
            "image":{"original":"https://static.tvmaze.com/2.jpg"}}},
        {"show":{"id":35,"name":"Três","image":null}}]"#;
    let series = parse_tvmaze_response(body, 2)?;
    assert_eq!(series.len(), 2);
    assert_eq!(
        serde_json::to_value(&series[0])?,
        serde_json::json!({
            "externalId":"33","title":"Um","creator":"TV","year":2019,
            "coverUrl":"https://static.tvmaze.com/1.jpg","externalUrl":"https://www.tvmaze.com/shows/33"
        })
    );
    assert_eq!(series[1].creator.as_deref(), Some("Web"));
    assert_eq!(
        series[1].cover_url.as_deref(),
        Some("https://static.tvmaze.com/2.jpg")
    );
    assert!(parse_tvmaze_response(body, 3)?[2].cover_url.is_none());
    Ok(())
}
