pub mod game_covers;
pub mod google_calendar;
pub mod letterboxd;
pub mod oauth;
pub mod open_library;
pub mod secrets;
pub mod spotify;
pub mod steam;
pub mod tvmaze;
pub mod xbox;
mod xbox_rate_limit;

use crate::{
    db::games::GameNowPlaying,
    error::{AppError, Result},
};
use open_library::BookSearchHit;
use reqwest::{Client, RequestBuilder, StatusCode};
use std::{
    collections::{HashSet, VecDeque},
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tvmaze::SeriesSearchHit;

pub struct IntegrationsState {
    pub secrets: Box<dyn secrets::SecretStore>,
    http: Client,
    pub google: Mutex<()>,
    pub spotify: Mutex<()>,
    pub steam: Mutex<()>,
    pub xbox: Mutex<()>,
    pub covers: Mutex<()>,
    pub(crate) cover_attempts: Mutex<HashSet<String>>,
    xbox_rate_limit: Mutex<xbox_rate_limit::XboxRateLimit>,
    xbox_presence_cache: Mutex<xbox_rate_limit::PresenceCache<GameNowPlaying>>,
    pub flow: oauth::Flow,
}

impl IntegrationsState {
    pub fn new(clients: &MediaClients) -> Self {
        Self {
            http: clients.http.clone(),
            secrets: Box::new(secrets::KeyringStore),
            google: Mutex::default(),
            spotify: Mutex::default(),
            steam: Mutex::default(),
            xbox: Mutex::default(),
            covers: Mutex::default(),
            cover_attempts: Mutex::default(),
            xbox_rate_limit: Mutex::default(),
            xbox_presence_cache: Mutex::default(),
            flow: Default::default(),
        }
    }
}

pub struct MediaClients {
    http: Client,
    books: SearchCache<BookSearchHit>,
    series: SearchCache<SeriesSearchHit>,
    pub letterboxd_sync: Mutex<()>,
}

impl MediaClients {
    pub fn new() -> reqwest::Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent("MyHub/0.1.0 (+https://github.com/myhub)")
                .timeout(Duration::from_secs(12))
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            books: SearchCache(Mutex::default()),
            series: SearchCache(Mutex::default()),
            letterboxd_sync: Mutex::new(()),
        })
    }
}

fn invalid_response() -> AppError {
    AppError::Validation(
        "Não foi possível ler a resposta do serviço. Tente novamente mais tarde.".into(),
    )
}

async fn fetch(request: RequestBuilder, not_found: Option<&str>) -> Result<String> {
    let offline = |_| {
        AppError::Validation(
            "Não foi possível conectar ao serviço. Sua biblioteca continua disponível offline."
                .into(),
        )
    };
    let mut response = request.send().await.map_err(offline)?;
    if response.status() == StatusCode::NOT_FOUND {
        if let Some(message) = not_found {
            return Err(AppError::Validation(message.into()));
        }
    }
    if !response.status().is_success() {
        return Err(AppError::Validation(
            "O serviço está indisponível no momento. Tente novamente mais tarde.".into(),
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(offline)? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err(invalid_response());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| invalid_response())
}

const TTL: Duration = Duration::from_secs(600);
const CAPACITY: usize = 64;

struct Cached<T> {
    query: String,
    limit: usize,
    saved: Instant,
    hits: Vec<T>,
}

struct SearchCache<T>(Mutex<VecDeque<Cached<T>>>);

impl<T: Clone> SearchCache<T> {
    async fn search(
        &self,
        query: &str,
        limit: usize,
        response: impl std::future::Future<Output = Result<String>>,
        parse: impl FnOnce(&str) -> Result<Vec<T>>,
    ) -> Result<Vec<T>> {
        if query.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        if let Some(entry) = self
            .0
            .lock()
            .await
            .iter()
            .find(|e| e.query == query && e.limit == limit && e.saved.elapsed() < TTL)
        {
            return Ok(entry.hits.clone());
        }
        let body = response.await?;
        let mut hits = parse(&body)?;
        hits.truncate(limit);
        let mut entries = self.0.lock().await;
        entries.retain(|e| e.saved.elapsed() < TTL && (e.query != query || e.limit != limit));
        if entries.len() >= CAPACITY {
            entries.pop_front();
        }
        entries.push_back(Cached {
            query: query.into(),
            limit,
            saved: Instant::now(),
            hits: hits.clone(),
        });
        Ok(hits)
    }
}

#[tokio::test]
async fn cache_respects_ttl_capacity_and_limit_without_http() -> Result<()> {
    let cache = SearchCache::<String>(Mutex::default());
    let parse = |body: &str| Ok(vec![body.to_string()]);
    let offline = || async { Err(invalid_response()) };
    let first = cache
        .search("A", 1, async { Ok("1".into()) }, parse)
        .await?;
    assert_eq!(cache.search("A", 1, offline(), parse).await?, first);
    assert!(cache.search("A", 2, offline(), parse).await.is_err());
    cache.0.lock().await[0].saved -= TTL;
    assert!(cache.search("A", 1, offline(), parse).await.is_err());
    for n in 0..=CAPACITY {
        cache
            .search(&n.to_string(), 1, async { Ok(n.to_string()) }, parse)
            .await?;
    }
    assert_eq!(cache.0.lock().await.len(), CAPACITY);
    assert!(cache.search("0", 1, offline(), parse).await.is_err());
    assert_eq!(cache.search("1", 1, offline(), parse).await?, ["1"]);
    Ok(())
}
