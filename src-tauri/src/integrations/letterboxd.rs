use super::{fetch, invalid_response, MediaClients};
use crate::{
    db::timestamp,
    error::{AppError, Result},
};
use chrono::{DateTime, NaiveDate};
use quick_xml::{events::Event, Reader, XmlVersion};
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct LetterboxdEntry {
    pub external_id: String,
    pub title: String,
    pub year: Option<i64>,
    pub watched_at: Option<String>,
    pub rating: Option<f64>,
    pub rewatch: bool,
    pub cover_url: Option<String>,
    pub external_url: Option<String>,
}

pub fn validate_username(username: &str) -> Result<()> {
    if !(1..=64).contains(&username.len())
        || !username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(AppError::Validation(
            "Informe um usuário do Letterboxd com 1 a 64 letras sem acentos, números, _ ou -."
                .into(),
        ));
    }
    Ok(())
}

impl MediaClients {
    pub async fn fetch_letterboxd(&self, username: &str) -> Result<Vec<LetterboxdEntry>> {
        validate_username(username)?;
        let request = self
            .http
            .get(format!("https://letterboxd.com/{username}/rss/"));
        let body = fetch(request, Some("Usuário do Letterboxd não encontrado.")).await?;
        parse_letterboxd_rss(&body)
    }
}

#[derive(Deserialize)]
struct Feed {
    channel: Channel,
}

#[derive(Deserialize)]
struct Channel {
    #[serde(default)]
    item: Vec<Item>,
}

// O desserializador do quick-xml usa o nome local das tags com namespace.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Item {
    guid: String,
    link: String,
    film_title: String,
    film_year: String,
    watched_date: String,
    pub_date: String,
    member_rating: String,
    rewatch: String,
    description: String,
}

fn poster(html: &str) -> Option<String> {
    let mut reader = Reader::from_str(html);
    reader.config_mut().check_end_names = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.name().as_ref().eq_ignore_ascii_case("img") =>
            {
                for attr in tag.html_attributes().flatten() {
                    if !attr.key.as_ref().eq_ignore_ascii_case("src") {
                        continue;
                    }
                    let Ok(src) = attr.normalized_value(XmlVersion::Implicit1_0) else {
                        continue;
                    };
                    if src.starts_with("https://") && reqwest::Url::parse(&src).is_ok() {
                        return Some(src.into_owned());
                    }
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

pub fn parse_letterboxd_rss(xml: &str) -> Result<Vec<LetterboxdEntry>> {
    let feed: Feed = quick_xml::de::from_str(xml).map_err(|_| invalid_response())?;
    Ok(feed
        .channel
        .item
        .into_iter()
        .filter_map(|item| {
            let title = item.film_title.trim();
            let link = item.link.trim();
            let guid = item.guid.trim();
            let external_id = if guid.is_empty() { link } else { guid };
            if title.is_empty() || external_id.is_empty() {
                return None;
            }
            let watched_at = NaiveDate::parse_from_str(item.watched_date.trim(), "%Y-%m-%d")
                .ok()
                .and_then(|day| day.and_hms_opt(12, 0, 0))
                .map(|dt| dt.and_utc())
                .or_else(|| {
                    DateTime::parse_from_rfc2822(item.pub_date.trim())
                        .ok()
                        .map(|dt| dt.to_utc())
                })
                .map(timestamp);
            Some(LetterboxdEntry {
                external_id: external_id.into(),
                title: title.into(),
                year: item.film_year.trim().parse().ok(),
                watched_at,
                rating: item
                    .member_rating
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|n| (0.0..=5.0).contains(n)),
                rewatch: item.rewatch.trim() == "Yes",
                cover_url: poster(&item.description),
                external_url: (!link.is_empty()).then(|| link.into()),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_is_a_single_ascii_segment() {
        for name in [
            "",
            "a b",
            " a",
            "/x",
            "?",
            "..",
            "joão",
            "x#y",
            "a%2Fb",
            &"a".repeat(65),
        ] {
            assert!(validate_username(name).is_err(), "{name}");
        }
        for name in ["a", "Ana_B-42", &"x".repeat(64)] {
            assert!(validate_username(name).is_ok());
        }
    }

    #[test]
    fn diary_handles_entities_lists_ratings_and_rewatches() -> Result<()> {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <rss version="2.0" xmlns:letterboxd="https://letterboxd.com">
        <channel><title>Diário</title>
        <item><title>Um &amp; Dois, 2000</title><guid isPermaLink="false">watch-1</guid>
        <link>https://letterboxd.com/ana/film/um/</link>
        <letterboxd:filmTitle>Um &amp; Dois &#33;</letterboxd:filmTitle>
        <letterboxd:filmYear>2000</letterboxd:filmYear>
        <letterboxd:memberRating>4.5</letterboxd:memberRating>
        <letterboxd:watchedDate>2026-06-01</letterboxd:watchedDate>
        <letterboxd:rewatch>No</letterboxd:rewatch>
        <description><![CDATA[<p><img width="100" src="https://a.ltrbxd.com/1.jpg?a=1&amp;b=2"/></p>]]></description>
        </item>
        <item><guid>list-1</guid><title>Lista</title></item>
        <item><link>https://letterboxd.com/ana/film/um/2/</link>
        <letterboxd:filmTitle><![CDATA[Um & Dois !]]></letterboxd:filmTitle>
        <letterboxd:rewatch>Yes</letterboxd:rewatch>
        <pubDate>Mon, 01 Jun 2026 22:30:00 -0300</pubDate>
        <description>&lt;img src="http://example.org/x"/&gt;&lt;img src='https://s.ltrbxd.com/2.jpg'/&gt;</description>
        </item>
        <item><guid>blank</guid><letterboxd:filmTitle> </letterboxd:filmTitle></item>
        </channel></rss>"#;
        let entries = parse_letterboxd_rss(xml)?;
        assert_eq!(entries.len(), 2);
        let first = &entries[0];
        assert_eq!(first.external_id, "watch-1");
        assert_eq!(first.title, "Um & Dois !");
        assert_eq!(first.year, Some(2000));
        assert_eq!(first.rating, Some(4.5));
        assert!(!first.rewatch);
        assert_eq!(
            first.watched_at.as_deref(),
            Some("2026-06-01T12:00:00.000Z")
        );
        assert_eq!(
            first.cover_url.as_deref(),
            Some("https://a.ltrbxd.com/1.jpg?a=1&b=2")
        );
        let second = &entries[1];
        assert_eq!(second.external_id, "https://letterboxd.com/ana/film/um/2/");
        assert_eq!(second.title, first.title);
        assert!(second.rewatch && second.rating.is_none());
        assert_eq!(
            second.watched_at.as_deref(),
            Some("2026-06-02T01:30:00.000Z")
        );
        assert_eq!(
            second.cover_url.as_deref(),
            Some("https://s.ltrbxd.com/2.jpg")
        );
        assert!(parse_letterboxd_rss("<rss><channel>").is_err());
        Ok(())
    }
}
