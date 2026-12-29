// Orçamento compartilhado por todas as rotas OpenXBL de uma instância.
// O plano gratuito permite 150/h; deixar margem para outras instâncias e usos.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const REQUESTS_PER_HOUR: usize = 60;
const WINDOW: Duration = Duration::from_secs(3600);
const MIN_BACKOFF: Duration = WINDOW;
const PRESENCE_TTL: Duration = Duration::from_secs(5 * 60);

// Cache tanto de jogos quanto de ausência/falha. O chamador mantém o mutex
// durante a atualização para que consultas concorrentes compartilhem a tentativa.
pub(super) struct PresenceCache<T>(Option<(Instant, Option<T>)>);

impl<T> Default for PresenceCache<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Clone> PresenceCache<T> {
    pub(super) fn cached(&self, now: Instant) -> Option<Option<T>> {
        self.0
            .as_ref()
            .and_then(|(at, value)| (now.duration_since(*at) < PRESENCE_TTL).then(|| value.clone()))
    }

    pub(super) fn record(&mut self, now: Instant, value: Option<T>) {
        self.0 = Some((now, value));
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }
}

#[derive(Default)]
pub(super) struct XboxRateLimit {
    attempts: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl XboxRateLimit {
    pub(super) fn try_acquire(&mut self, now: Instant) -> bool {
        while self
            .attempts
            .front()
            .is_some_and(|&at| now.duration_since(at) >= WINDOW)
        {
            self.attempts.pop_front();
        }
        if self.blocked_until.is_some_and(|until| now < until)
            || self.attempts.len() >= REQUESTS_PER_HOUR
        {
            return false;
        }
        self.attempts.push_back(now);
        true
    }

    pub(super) fn on_rate_limited(&mut self, now: Instant, retry_after_seconds: Option<u64>) {
        // Esperar pelo menos uma hora, respeitando também Retry-After maior.
        let delay = MIN_BACKOFF.max(Duration::from_secs(retry_after_seconds.unwrap_or(0)));
        // Um valor absurdo não deve causar overflow ou interromper o processo.
        let until = now.checked_add(delay).unwrap_or_else(|| now + MIN_BACKOFF);
        self.blocked_until = Some(
            self.blocked_until
                .map_or(until, |previous| previous.max(until)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_presence_and_negative_results_for_five_minutes() {
        let mut cache = PresenceCache::<String>::default();
        let now = Instant::now();
        assert_eq!(cache.cached(now), None);
        cache.record(now, None);
        for seconds in (0..300).step_by(20) {
            assert_eq!(cache.cached(now + Duration::from_secs(seconds)), Some(None));
        }
        assert_eq!(cache.cached(now + PRESENCE_TTL), None);
        let refreshed = now + PRESENCE_TTL;
        cache.record(refreshed, Some("Halo".into()));
        assert_eq!(
            cache.cached(refreshed + Duration::from_secs(299)),
            Some(Some("Halo".into()))
        );
        assert_eq!(cache.cached(refreshed + PRESENCE_TTL), None);
        cache.clear();
        assert_eq!(cache.cached(refreshed), None);
    }

    #[test]
    fn normal_presence_polling_and_hourly_sync_use_fourteen_requests_per_hour() {
        let now = Instant::now();
        let mut cache = PresenceCache::<String>::default();
        let mut limiter = XboxRateLimit::default();
        let mut requests = 0;
        for seconds in (0..3600).step_by(20) {
            let at = now + Duration::from_secs(seconds);
            if seconds == 0 {
                // /achievements + /account
                assert!(limiter.try_acquire(at));
                assert!(limiter.try_acquire(at));
                requests += 2;
            }
            if cache.cached(at).is_none() {
                assert!(limiter.try_acquire(at));
                cache.record(at, None);
                requests += 1;
            }
        }
        assert_eq!(requests, 14);
    }

    #[test]
    fn shared_rolling_hour_counts_failed_attempts_and_recovers() {
        let mut limiter = XboxRateLimit::default();
        let now = Instant::now();
        for i in 0..REQUESTS_PER_HOUR {
            assert!(limiter.try_acquire(now + Duration::from_secs(i as u64)));
        }
        assert!(!limiter.try_acquire(now + WINDOW - Duration::from_secs(1)));
        assert!(limiter.try_acquire(now + WINDOW));
        assert!(!limiter.try_acquire(now + WINDOW));
    }

    #[test]
    fn rate_limit_blocks_every_route_for_at_least_an_hour() {
        let mut limiter = XboxRateLimit::default();
        let now = Instant::now();
        assert!(limiter.try_acquire(now));
        limiter.on_rate_limited(now, Some(15));
        assert!(!limiter.try_acquire(now + Duration::from_secs(15)));
        assert!(!limiter.try_acquire(now + WINDOW - Duration::from_secs(1)));
        assert!(limiter.try_acquire(now + WINDOW));
    }

    #[test]
    fn longer_retry_after_is_not_shortened_by_subsequent_429() {
        let mut limiter = XboxRateLimit::default();
        let now = Instant::now();
        limiter.on_rate_limited(now, Some(7200));
        limiter.on_rate_limited(now + Duration::from_secs(60), None);
        assert!(!limiter.try_acquire(now + WINDOW));
        assert!(limiter.try_acquire(now + Duration::from_secs(7200)));
    }
}
