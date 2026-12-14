use axum::Router;
use axum::http::HeaderValue;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

use crate::http::Json;
use crate::state::AppState;

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub ok: bool,
    pub error: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Cinnamon API",
        version = "1.0.0",
        description = "API del backend de Cinnamon"
    ),
    paths(
        crate::routes::health::health,
        crate::routes::storage::serve_file
    ),
    components(schemas(ErrorResponse, crate::routes::health::HealthResponse)),
    tags(
        (name = "health", description = "Estado del servicio"),
        (name = "storage", description = "Archivos almacenados")
    )
)]
pub struct ApiDoc;

const DOCS_CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; img-src 'self' data: https:; connect-src 'self'";

const DOCS_HTML: &str = r##"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Cinnamon API</title>
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui.css">
</head>
<body>
<div id="swagger-ui"></div>
<script src="https://cdn.jsdelivr.net/npm/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
<script>window.ui = SwaggerUIBundle({ url: "/docs.json", dom_id: "#swagger-ui" });</script>
</body>
</html>
"##;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/docs.json", get(docs_json))
        .route("/docs", get(docs_page))
}

async fn docs_json() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

async fn docs_page() -> Response {
    let mut response = Html(DOCS_HTML).into_response();
    response
        .headers_mut()
        .insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static(DOCS_CSP));
    response
}
