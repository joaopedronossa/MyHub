use super::{
    invalid_response,
    oauth::{check, Provider},
    secrets::GOOGLE_SECRET,
    IntegrationsState,
};
use crate::{
    db::{calendar::*, timestamp, Database},
    error::{AppError, Result},
};
use chrono::{DateTime, Local, NaiveDate, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

#[cfg(test)]
mod tests;

pub const GOOGLE: Provider = Provider {
    tokens: "google.tokens",
    client: "integrations.google.clientId",
    auth_url: "https://accounts.google.com/o/oauth2/v2/auth",
    token_url: "https://oauth2.googleapis.com/token",
    redirect: "http://127.0.0.1:43821/oauth/google/callback",
    scope: "https://www.googleapis.com/auth/calendar",
    google: true,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleCalendarStatus {
    pub connected: bool,
    pub has_client_id: bool,
    pub has_client_secret: bool,
    pub calendar_id: String,
    pub last_synced_at: Option<String>,
    pub redirect_uri: &'static str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventTime {
    date: Option<NaiveDate>,
    date_time: Option<DateTime<Utc>>,
}

impl EventTime {
    fn utc(self) -> Result<String> {
        if let Some(time) = self.date_time {
            return Ok(timestamp(time));
        }
        let date = self.date.ok_or_else(invalid_response)?;
        // A data civil do Google não deve retroceder um dia em fusos a oeste de UTC.
        let time = (0..=2)
            .find_map(|hour| {
                date.and_hms_opt(hour, 0, 0)?
                    .and_local_timezone(Local)
                    .earliest()
            })
            .ok_or_else(invalid_response)?;
        Ok(timestamp(time.to_utc()))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteEvent {
    id: String,
    status: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    start: Option<EventTime>,
    end: Option<EventTime>,
    color_id: Option<String>,
}

impl RemoteEvent {
    fn into_event(self, calendar: &str) -> Result<CalendarEvent> {
        let start = self.start.ok_or_else(invalid_response)?;
        let end = self.end.ok_or_else(invalid_response)?;
        let all_day = start.date.is_some();
        if all_day != end.date.is_some() || self.id.is_empty() {
            return Err(invalid_response());
        }
        let mut event = CalendarEvent::new(CreateCalendarEventInput {
            title: self
                .summary
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Sem título".into()),
            start_at: start.utc()?,
            end_at: end.utc()?,
            description: self.description,
            color: self.color_id,
            all_day,
            sync_to_google: true,
        })?;
        event.source = "google".into();
        event.external_id = Some(self.id);
        event.calendar_id = Some(calendar.into());
        event.synced_at = Some(timestamp(Utc::now()));
        Ok(event)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    items: Vec<RemoteEvent>,
    next_page_token: Option<String>,
    next_sync_token: Option<String>,
}

#[derive(Default)]
struct Sync {
    cursor: Option<String>,
    page: Option<String>,
    upserts: Vec<CalendarEvent>,
    deleted: Vec<String>,
}

impl Sync {
    fn reset_if_gone(&mut self, status: StatusCode) -> bool {
        if status == StatusCode::GONE && self.cursor.is_some() {
            *self = Self::default();
            return true;
        }
        false
    }

    fn append(&mut self, calendar: &str, page: Page) -> Result<Option<String>> {
        for item in page.items {
            if item.status.as_deref() == Some("cancelled") {
                self.deleted.push(item.id)
            } else {
                self.upserts.push(item.into_event(calendar)?)
            }
        }
        self.page = page.next_page_token;
        if self.page.is_some() {
            return Ok(None);
        }
        page.next_sync_token
            .filter(|t| !t.is_empty())
            .map(Some)
            .ok_or_else(invalid_response)
    }
}

fn events_url(calendar: &str, id: Option<&str>) -> Result<Url> {
    let mut url = Url::parse("https://www.googleapis.com/calendar/v3/calendars")
        .map_err(|_| invalid_response())?;
    {
        let mut segments = url.path_segments_mut().map_err(|_| invalid_response())?;
        segments.push(calendar).push("events");
        if let Some(value) = id {
            segments.push(value);
        }
    }
    Ok(url)
}

fn payload(event: &CalendarEvent) -> Result<Value> {
    let (start, end) = if event.all_day {
        let local_date = |value: &str| {
            value
                .parse::<DateTime<Local>>()
                .map(|dt| dt.date_naive())
                .map_err(|_| invalid_response())
        };
        let start = local_date(&event.start_at)?;
        let end = local_date(&event.end_at)?;
        if end <= start {
            return Err(AppError::Validation(
                "O fim de um evento de dia inteiro deve ser no dia seguinte ou depois.".into(),
            ));
        }
        (json!({"date":start}), json!({"date":end}))
    } else {
        (
            json!({"dateTime":event.start_at}),
            json!({"dateTime":event.end_at}),
        )
    };
    Ok(
        json!({"summary":event.title,"description":event.description,"start":start,"end":end,"colorId":event.color}),
    )
}

async fn calendar_id(db: &Database) -> Result<String> {
    Ok(db
        .setting_string(CALENDAR_ID)
        .await?
        .unwrap_or_else(|| "primary".into()))
}

fn remote_ids(event: &CalendarEvent) -> Result<(&str, &str)> {
    event
        .calendar_id
        .as_deref()
        .zip(event.external_id.as_deref())
        .ok_or_else(invalid_response)
}

impl IntegrationsState {
    pub async fn google_status(&self, db: &Database) -> Result<GoogleCalendarStatus> {
        Ok(GoogleCalendarStatus {
            connected: self.tokens(&GOOGLE)?.is_some(),
            has_client_id: db.setting_string(GOOGLE.client).await?.is_some(),
            has_client_secret: self.secrets.get(GOOGLE_SECRET)?.is_some(),
            calendar_id: calendar_id(db).await?,
            last_synced_at: db.setting_string(LAST_SYNC).await?,
            redirect_uri: GOOGLE.redirect,
        })
    }

    pub async fn disconnect_google(&self, db: &Database) -> Result<()> {
        self.secrets.delete(GOOGLE.tokens)?;
        self.secrets.delete(GOOGLE_SECRET)?;
        db.clear_google_calendar().await
    }

    pub async fn sync_google(&self, db: &Database) -> Result<CalendarSyncSummary> {
        let calendar = calendar_id(db).await?;
        let url = events_url(&calendar, None)?;
        let mut sync = Sync {
            cursor: db.setting_string(SYNC_TOKEN).await?,
            ..Default::default()
        };
        loop {
            let mut request = self
                .http
                .get(url.clone())
                .query(&[("singleEvents", "true"), ("maxResults", "2500")]);
            if let Some(token) = &sync.cursor {
                request = request.query(&[("syncToken", token)])
            }
            if let Some(page) = &sync.page {
                request = request.query(&[("pageToken", page)])
            }
            let response = self.send(db, &GOOGLE, request).await?;
            if sync.reset_if_gone(response.status()) {
                continue;
            }
            let page = check(response)?
                .json()
                .await
                .map_err(|_| invalid_response())?;
            if let Some(token) = sync.append(&calendar, page)? {
                return db
                    .apply_google_sync_batch(
                        &calendar,
                        sync.upserts,
                        sync.deleted,
                        &token,
                        &timestamp(Utc::now()),
                        sync.cursor.is_none(),
                    )
                    .await;
            }
        }
    }

    pub async fn create_remote_event(
        &self,
        db: &Database,
        event: &CalendarEvent,
    ) -> Result<CalendarEvent> {
        let calendar = calendar_id(db).await?;
        let request = self
            .http
            .post(events_url(&calendar, None)?)
            .json(&payload(event)?);
        let response = check(self.send(db, &GOOGLE, request).await?)?;
        response
            .json::<RemoteEvent>()
            .await
            .map_err(|_| invalid_response())?
            .into_event(&calendar)
    }

    pub async fn update_remote_event(
        &self,
        db: &Database,
        event: &CalendarEvent,
    ) -> Result<CalendarEvent> {
        let (calendar, id) = remote_ids(event)?;
        let request = self
            .http
            .patch(events_url(calendar, Some(id))?)
            .json(&payload(event)?);
        let response = check(self.send(db, &GOOGLE, request).await?)?;
        let mut updated = response
            .json::<RemoteEvent>()
            .await
            .map_err(|_| invalid_response())?
            .into_event(calendar)?;
        updated.id = event.id.clone();
        Ok(updated)
    }

    pub async fn delete_remote_event(&self, db: &Database, event: &CalendarEvent) -> Result<()> {
        let (calendar, id) = remote_ids(event)?;
        let response = self
            .send(
                db,
                &GOOGLE,
                self.http.delete(events_url(calendar, Some(id))?),
            )
            .await?;
        if !matches!(response.status(), StatusCode::NOT_FOUND | StatusCode::GONE) {
            check(response)?;
        }
        Ok(())
    }
}
