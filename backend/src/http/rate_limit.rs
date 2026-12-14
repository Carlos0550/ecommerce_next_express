use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, RETRY_AFTER};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use serde_json::json;

use super::client_ip::{client_addr, limiter_key};

const RATE_LIMIT_POLICY: HeaderName = HeaderName::from_static("ratelimit-policy");
const RATE_LIMIT_LIMIT: HeaderName = HeaderName::from_static("ratelimit-limit");
const RATE_LIMIT_REMAINING: HeaderName = HeaderName::from_static("ratelimit-remaining");
const RATE_LIMIT_RESET: HeaderName = HeaderName::from_static("ratelimit-reset");

#[derive(Debug, Clone, Copy)]
enum Kind {
    Auth,
    Register,
    Checkout,
    Upload,
}

const ROUTES: [(&str, Kind); 9] = [
    ("/api/admin/login", Kind::Auth),
    ("/api/admin/password/reset", Kind::Auth),
    ("/api/shop/login", Kind::Auth),
    ("/api/shop/password/reset", Kind::Auth),
    ("/api/shop/register", Kind::Register),
    ("/api/login", Kind::Auth),
    ("/api/register", Kind::Register),
    ("/api/orders/create", Kind::Checkout),
    ("/api/products/save-product", Kind::Upload),
];

struct Entry {
    hits: u32,
    reset_at: Instant,
}

struct Store {
    entries: HashMap<String, Entry>,
    last_sweep: Instant,
}

struct Decision {
    allowed: bool,
    remaining: u32,
    reset_secs: u64,
}

pub struct Limiter {
    window: Duration,
    limit: u32,
    message: &'static str,
    store: Mutex<Store>,
}

impl Limiter {
    fn new(window: Duration, limit: u32, message: &'static str) -> Limiter {
        Limiter {
            window,
            limit,
            message,
            store: Mutex::new(Store {
                entries: HashMap::new(),
                last_sweep: Instant::now(),
            }),
        }
    }

    fn hit(&self, key: &str, now: Instant) -> Decision {
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());

        if now.duration_since(store.last_sweep) >= self.window {
            store.entries.retain(|_, entry| entry.reset_at > now);
            store.last_sweep = now;
        }

        let window = self.window;
        let entry = store.entries.entry(key.to_string()).or_insert(Entry {
            hits: 0,
            reset_at: now + window,
        });
        if entry.reset_at <= now {
            entry.hits = 0;
            entry.reset_at = now + window;
        }
        entry.hits = entry.hits.saturating_add(1);

        let remaining_ms = entry.reset_at.saturating_duration_since(now).as_millis() as u64;
        Decision {
            allowed: entry.hits <= self.limit,
            remaining: self.limit.saturating_sub(entry.hits),
            reset_secs: remaining_ms.div_ceil(1000),
        }
    }

    fn apply_headers(&self, response: &mut Response, decision: &Decision) {
        let headers = response.headers_mut();
        let policy = format!("{};w={}", self.limit, self.window.as_secs());
        if let Ok(value) = HeaderValue::from_str(&policy) {
            headers.insert(RATE_LIMIT_POLICY, value);
        }
        headers.insert(RATE_LIMIT_LIMIT, HeaderValue::from(self.limit));
        headers.insert(RATE_LIMIT_REMAINING, HeaderValue::from(decision.remaining));
        headers.insert(RATE_LIMIT_RESET, HeaderValue::from(decision.reset_secs));
    }
}

pub struct RateLimitState {
    trust_proxy: u32,
    auth: Limiter,
    register: Limiter,
    checkout: Limiter,
    upload: Limiter,
}

impl RateLimitState {
    pub fn new(trust_proxy: u32) -> RateLimitState {
        RateLimitState {
            trust_proxy,
            auth: Limiter::new(
                Duration::from_secs(15 * 60),
                30,
                "Demasiados intentos. Esperá 15 minutos.",
            ),
            register: Limiter::new(
                Duration::from_secs(60 * 60),
                3,
                "Demasiados registros. Esperá 1 hora.",
            ),
            checkout: Limiter::new(
                Duration::from_secs(60 * 60),
                10,
                "Demasiados pedidos. Esperá 1 hora.",
            ),
            upload: Limiter::new(
                Duration::from_secs(60),
                20,
                "Demasiadas subidas. Esperá un minuto.",
            ),
        }
    }

    fn limiter_for(&self, path: &str) -> Option<&Limiter> {
        let path = path.to_ascii_lowercase();
        ROUTES.iter().find_map(|(prefix, kind)| {
            let matches = path == *prefix
                || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'));
            matches.then_some(match kind {
                Kind::Auth => &self.auth,
                Kind::Register => &self.register,
                Kind::Checkout => &self.checkout,
                Kind::Upload => &self.upload,
            })
        })
    }
}

pub async fn rate_limit(
    State(state): State<Arc<RateLimitState>>,
    req: Request,
    next: Next,
) -> Response {
    let Some(limiter) = state.limiter_for(req.uri().path()) else {
        return next.run(req).await;
    };

    let ip = limiter_key(client_addr(
        req.headers(),
        req.extensions(),
        state.trust_proxy,
    ));
    let decision = limiter.hit(&ip, Instant::now());

    if !decision.allowed {
        let body = serde_json::to_vec(&json!({
            "ok": false,
            "error": "too_many_requests",
            "message": limiter.message,
        }))
        .unwrap_or_default();
        let mut response = Response::new(Body::from(body.clone()));
        *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
        let headers = response.headers_mut();
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        headers.insert(CONTENT_LENGTH, HeaderValue::from(body.len()));
        headers.insert(RETRY_AFTER, HeaderValue::from(decision.reset_secs));
        limiter.apply_headers(&mut response, &decision);
        return response;
    }

    let mut response = next.run(req).await;
    limiter.apply_headers(&mut response, &decision);
    response
}
