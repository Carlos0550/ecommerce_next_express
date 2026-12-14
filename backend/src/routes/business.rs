use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, patch, post, put};
use serde_json::{Value, json};

use super::users::query_params;
use crate::auth::extract::AdminUser;
use crate::auth::input::Body;
use crate::business;
use crate::error::AppError;
use crate::http::upload::{MAX_BODY_BYTES, Parsed, UploadError, check_magic_bytes, read_upload};
use crate::http::{Json, OptionalJson};
use crate::mail::palettes::{PALETTE_NAMES, is_valid_palette_name};
use crate::state::AppState;

const REQUIRED: [&str; 5] = ["name", "email", "phone", "city", "state"];

type Reply = Result<Json<Value>, AppError>;

fn both(router: Router<AppState>, path: &str, methods: MethodRouter<AppState>) -> Router<AppState> {
    router
        .route(path, methods.clone())
        .route(&format!("{path}/"), methods)
}

pub fn router() -> Router<AppState> {
    let mut router = Router::new();
    router = both(router, "/api/business", get(read_admin).post(create));
    router = both(
        router,
        "/api/business/public",
        get(read_public).merge(fixed("public")),
    );
    router = both(router, "/api/business/public/bank-info", get(read_public));
    router = both(
        router,
        "/api/business/theme",
        get(theme).merge(fixed("theme")),
    );
    router = both(
        router,
        "/api/business/palette",
        patch(set_palette).merge(fixed("palette")),
    );
    router = both(
        router,
        "/api/business/upload-image",
        post(upload_image)
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .merge(fixed("upload-image")),
    );
    router = both(
        router,
        "/api/business/upload-banner-image",
        post(upload_banner_image)
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .merge(fixed("upload-banner-image")),
    );
    both(router, "/api/business/{id}", put(update))
}

fn body_of(body: Option<Value>, reading: &str) -> Result<Body, AppError> {
    match body {
        Some(value) => Ok(Body::new(value)),
        None => Err(AppError::internal(format!(
            "Cannot read properties of undefined (reading '{reading}')"
        ))),
    }
}

async fn create(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let body = body_of(body, "name")?;
    body.require(&REQUIRED)?;
    let payload = business::parse(&body, true)?;
    let item = business::create(&state.db, &payload).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn update_business(state: &AppState, id: &str, body: Option<Value>) -> Reply {
    let body = body_of(body, "name")?;
    body.require(&REQUIRED)?;
    if !business::exists(&state.db, id).await? {
        return Err(business::not_found());
    }
    let payload = business::parse(&body, false)?;
    let item = business::update(&state.db, id, &payload).await?;
    Ok(Json(item))
}

async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    update_business(&state, &id, body).await
}

fn fixed(id: &'static str) -> MethodRouter<AppState> {
    put(
        move |State(state): State<AppState>,
              _admin: AdminUser,
              OptionalJson(body): OptionalJson| async move {
            update_business(&state, id, body).await
        },
    )
}

async fn read_admin(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    Ok(Json(business::read_public(&state).await?))
}

async fn read_public(State(state): State<AppState>) -> Reply {
    Ok(Json(business::read_public(&state).await?))
}

async fn theme(State(state): State<AppState>) -> Reply {
    let palette = business::active_palette(&state.db).await;
    Ok(Json(json!({ "palette": palette })))
}

async fn set_palette(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let Some(body) = body else {
        return Err(AppError::internal(
            "Cannot destructure property 'palette' of 'req.body' as it is undefined.",
        ));
    };
    let palette = body
        .get("palette")
        .and_then(Value::as_str)
        .filter(|name| is_valid_palette_name(name));
    let Some(palette) = palette else {
        return Err(AppError::bad_request(
            "invalid_palette",
            format!("Paleta inválida. Valores: {}", PALETTE_NAMES.join(" | ")),
        )
        .with_details(json!({ "allowed": PALETTE_NAMES })));
    };
    business::set_palette(&state.db, palette).await?;
    Ok(Json(json!({ "palette": palette })))
}

fn sanitized_name(original: &str) -> String {
    original
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-' {
                char::from(byte)
            } else {
                '_'
            }
        })
        .collect()
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

enum Picked {
    Nothing,
    One(String),
    Many,
}

fn pick(values: &[&str]) -> Picked {
    match values {
        [] => Picked::Nothing,
        [""] => Picked::Nothing,
        [one] => Picked::One((*one).to_string()),
        _ => Picked::Many,
    }
}

fn query_values<'a>(params: &'a [(String, String)], key: &str) -> Vec<&'a str> {
    params
        .iter()
        .filter(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .collect()
}

fn pick_either(params: &[(String, String)], parsed: &Parsed, key: &str) -> Picked {
    match pick(&query_values(params, key)) {
        Picked::Nothing => pick(&parsed.field(key)),
        other => other,
    }
}

async fn read_image(
    state: &AppState,
    req: Request,
) -> Result<(Parsed, crate::http::upload::Upload), UploadError> {
    let mut parsed = read_upload(state, req, "file", &["field", "id"]).await?;
    if let Some(file) = &parsed.file {
        check_magic_bytes(file)?;
    }
    let Some(file) = parsed.file.take() else {
        return Err(
            AppError::bad_request("missing_file", "No se proporcionó ningún archivo").into(),
        );
    };
    Ok((parsed, file))
}

async fn put_image(
    state: &AppState,
    file: crate::http::upload::Upload,
    key: String,
) -> Result<String, UploadError> {
    state
        .storage
        .put(&key, file.bytes, &file.content_type)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "business_image_upload_failed");
            UploadError::App(AppError::image_upload_failed())
        })
}

async fn upload_image(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
    req: Request,
) -> Response {
    match store_image(&state, raw, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store_image(
    state: &AppState,
    raw: Option<String>,
    req: Request,
) -> Result<Value, UploadError> {
    let params = query_params(raw);
    let (parsed, file) = read_image(state, req).await?;
    let field = match pick_either(&params, &parsed, "field") {
        Picked::One(name) if name == "favicon" => "favicon",
        Picked::One(name) if name == "hero_image" => "hero_image",
        _ => "business_image",
    };
    let requested = pick_either(&params, &parsed, "id");
    let name = format!(
        "business-{}-{}",
        now_millis(),
        sanitized_name(&file.original_name)
    );
    let url = put_image(state, file, format!("business/images/{name}")).await?;
    let id = match requested {
        Picked::One(id) => Some(id),
        Picked::Many => return Err(AppError::database_validation().into()),
        Picked::Nothing => business::first_id(&state.db).await?,
    };
    if let Some(id) = &id {
        business::set_image_field(&state.db, id, field, &url).await?;
    }
    let mut body = json!({ "success": true, "url": url, "field": field });
    if let Some(id) = id {
        body["id"] = Value::String(id);
    }
    Ok(body)
}

async fn upload_banner_image(
    State(state): State<AppState>,
    _admin: AdminUser,
    req: Request,
) -> Response {
    match store_banner(&state, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store_banner(state: &AppState, req: Request) -> Result<Value, UploadError> {
    let (_, file) = read_image(state, req).await?;
    let name = format!(
        "banner-{}-{}",
        now_millis(),
        sanitized_name(&file.original_name)
    );
    let url = put_image(state, file, format!("business/banner/{name}")).await?;
    Ok(json!({ "success": true, "url": url }))
}
