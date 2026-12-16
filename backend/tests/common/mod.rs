#![allow(dead_code)]

use std::{
    collections::HashMap,
    io,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, Request, StatusCode},
};
use cinnamon_api::{
    app::build_app,
    config::Config,
    mail::{Email, MailError, Mailer},
    state::AppState,
    storage::{Storage, StorageError},
};
use serde_json::Value;
use sqlx::{PgPool, postgres::PgPoolOptions};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;

pub mod e1;
pub mod e2;
pub mod e3;
pub mod e4;
pub mod e5;
pub mod e6;
pub mod e7;
pub mod e8;

pub struct MemStorage {
    objects: Mutex<HashMap<String, (Vec<u8>, String)>>,
    fail: bool,
    fail_from: usize,
    puts: std::sync::atomic::AtomicUsize,
}

impl MemStorage {
    pub fn failing_from(puts: usize) -> Self {
        Self {
            objects: Mutex::new(HashMap::new()),
            fail: false,
            fail_from: puts,
            puts: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub fn new() -> Self {
        Self {
            objects: Mutex::new(HashMap::new()),
            fail: false,
            fail_from: usize::MAX,
            puts: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub fn failing() -> Self {
        Self {
            objects: Mutex::new(HashMap::new()),
            fail: true,
            fail_from: usize::MAX,
            puts: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    pub fn get(&self, key: &str) -> Option<(Vec<u8>, String)> {
        self.objects.lock().unwrap().get(key).cloned()
    }

    pub fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.objects.lock().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }
}

#[async_trait]
impl Storage for MemStorage {
    async fn put(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<String, StorageError> {
        let nth = self.puts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.fail || nth >= self.fail_from {
            return Err(StorageError::Request("storage caído".to_string()));
        }
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_string(), (bytes, content_type.to_string()));
        Ok(self.public_url(key))
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        self.objects.lock().unwrap().remove(key);
        Ok(())
    }

    fn public_url(&self, key: &str) -> String {
        format!("http://storage.test/images/{key}")
    }

    fn public_base(&self) -> String {
        "http://storage.test".to_string()
    }

    fn bucket(&self) -> String {
        "images".to_string()
    }

    fn key_from_url(&self, url: &str) -> Option<String> {
        url.strip_prefix("http://storage.test/images/")
            .map(str::to_string)
    }

    async fn put_receipt(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), StorageError> {
        if self.fail {
            return Err(StorageError::Request("storage caído".to_string()));
        }
        self.objects.lock().unwrap().insert(
            format!("comprobantes/{key}"),
            (bytes, content_type.to_string()),
        );
        Ok(())
    }

    async fn signed_url(&self, key: &str, expires_in: Duration) -> Result<String, StorageError> {
        if self.fail {
            return Err(StorageError::Request("storage caído".to_string()));
        }
        Ok(format!(
            "http://storage.test/signed/{key}?expires={}",
            expires_in.as_secs()
        ))
    }
}

pub struct MemMailer {
    sent: Mutex<Vec<Email>>,
    fail: bool,
}

impl MemMailer {
    pub fn new() -> Self {
        Self {
            sent: Mutex::new(Vec::new()),
            fail: false,
        }
    }

    pub fn failing() -> Self {
        Self {
            sent: Mutex::new(Vec::new()),
            fail: true,
        }
    }

    pub fn sent(&self) -> Vec<Email> {
        self.sent.lock().unwrap().clone()
    }
}

#[async_trait]
impl Mailer for MemMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        if self.fail {
            return Err(MailError::Request("correo caído".to_string()));
        }
        self.sent.lock().unwrap().push(email);
        Ok(())
    }
}

pub fn dev_config() -> Config {
    Config::for_tests()
}

pub fn prod_config() -> Config {
    let mut config = Config::for_tests();
    config.is_production = true;
    config
}

pub fn with_origins(mut config: Config, origins: &[&str]) -> Config {
    config.allowed_origins = origins.iter().map(|o| o.to_string()).collect();
    config
}

pub fn with_trust_proxy(mut config: Config, hops: u32) -> Config {
    config.trust_proxy = hops as _;
    config
}

pub fn with_uploads_dir(mut config: Config, dir: &std::path::Path) -> Config {
    config.uploads_dir = dir.to_string_lossy().to_string();
    config
}

pub fn lazy_pool() -> PgPool {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy(&url)
        .expect("lazy pool")
}

pub fn dead_pool() -> PgPool {
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(1))
        .connect_lazy("postgres://nobody:nobody@127.0.0.1:1/none")
        .expect("dead pool")
}

pub fn state(config: Config, pool: PgPool) -> AppState {
    AppState::new(
        pool,
        config,
        Arc::new(MemStorage::new()),
        Arc::new(MemMailer::new()),
    )
}

pub fn app(config: Config) -> Router {
    build_app(state(config, lazy_pool()))
}

pub fn app_with_pool(config: Config, pool: PgPool) -> Router {
    build_app(state(config, pool))
}

pub struct Rq {
    method: String,
    uri: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    ip: Option<SocketAddr>,
}

impl Rq {
    pub fn new(method: &str, uri: &str) -> Self {
        Self {
            method: method.to_string(),
            uri: uri.to_string(),
            headers: Vec::new(),
            body: Vec::new(),
            ip: Some("10.0.0.1:50000".parse().unwrap()),
        }
    }

    pub fn get(uri: &str) -> Self {
        Self::new("GET", uri)
    }

    pub fn post(uri: &str) -> Self {
        Self::new("POST", uri)
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn origin(self, origin: &str) -> Self {
        self.header("origin", origin)
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    pub fn json_body(self, body: impl Into<Vec<u8>>) -> Self {
        self.header("content-type", "application/json").body(body)
    }

    pub fn ip(mut self, ip: &str) -> Self {
        self.ip = Some(format!("{ip}:50000").parse().unwrap());
        self
    }

    pub fn no_connect_info(mut self) -> Self {
        self.ip = None;
        self
    }

    pub fn build(self) -> Request<Body> {
        let mut builder = Request::builder()
            .method(self.method.as_str())
            .uri(&self.uri);
        for (name, value) in &self.headers {
            builder = builder.header(name, value);
        }
        let mut request = builder.body(Body::from(self.body)).unwrap();
        if let Some(ip) = self.ip {
            request.extensions_mut().insert(ConnectInfo(ip));
        }
        request
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "body no es JSON ({e}): {}",
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
}

pub async fn call(app: &Router, rq: Rq) -> Reply {
    let response = app.clone().oneshot(rq.build()).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Reply {
        status,
        headers,
        body,
    }
}

pub async fn get(app: &Router, uri: &str) -> Reply {
    call(app, Rq::get(uri)).await
}

pub fn assert_error(reply: &Reply, status: u16, code: &str, message: &str) {
    assert_eq!(
        reply.status.as_u16(),
        status,
        "status; body: {}",
        reply.text()
    );
    let body = reply.json();
    assert_eq!(body["ok"], Value::Bool(false), "ok; body: {body}");
    assert_eq!(
        body["error"],
        Value::String(code.into()),
        "error; body: {body}"
    );
    assert_eq!(
        body["message"],
        Value::String(message.into()),
        "message; body: {body}"
    );
}

pub fn assert_request_id_matches(reply: &Reply) {
    let header = reply
        .header("x-request-id")
        .expect("x-request-id")
        .to_string();
    let body = reply.json();
    assert_eq!(body["requestId"], Value::String(header));
}

#[derive(Clone, Default)]
pub struct Capture(Arc<Mutex<Vec<u8>>>);

impl io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Capture {
    type Writer = Capture;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl Capture {
    pub fn raw(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
    }

    pub fn events(&self) -> Vec<Value> {
        self.raw()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    pub fn event_with_message(&self, message: &str) -> Value {
        self.events()
            .into_iter()
            .find(|event| event["fields"]["message"] == message)
            .unwrap_or_else(|| panic!("sin evento {message:?}; log: {}", self.raw()))
    }
}

pub fn capture() -> (Capture, tracing::subscriber::DefaultGuard) {
    let capture = Capture::default();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(capture.clone())
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);
    (capture, guard)
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub target: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Seen {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
}

pub struct FakeHttp {
    pub port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl FakeHttp {
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

pub async fn fake_http(script: &[(u16, &'static str)]) -> FakeHttp {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let counter = Arc::new(AtomicUsize::new(0));
    let script: Vec<(u16, &'static str)> = script.to_vec();
    let seen_task = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let index = counter.fetch_add(1, Ordering::SeqCst);
            let reply = script
                .get(index)
                .or_else(|| script.last())
                .copied()
                .unwrap_or((200, ""));
            tokio::spawn(serve_one(stream, reply, seen_task.clone()));
        }
    });
    FakeHttp { port, seen }
}

async fn serve_one(mut stream: TcpStream, reply: (u16, &'static str), seen: Arc<Mutex<Vec<Seen>>>) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("").to_string();
    let mut parts = request_line.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    while buffer.len() < header_end + length {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
        }
    }
    let body = buffer[header_end..].to_vec();
    seen.lock().unwrap().push(Seen {
        method: method.clone(),
        target,
        headers,
        body,
    });
    if reply.0 == 0 {
        return;
    }
    let payload = if method == "HEAD" { "" } else { reply.1 };
    let response = format!(
        "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.0,
        payload.len(),
        payload
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

pub fn closed_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}
