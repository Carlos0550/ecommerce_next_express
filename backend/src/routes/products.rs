use std::path::PathBuf;
use std::time::Instant;

use axum::Router;
use axum::body::Body as HttpBody;
use axum::extract::{DefaultBodyLimit, FromRequest, Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, delete, get, patch, post, put};
use serde_json::{Map, Value, json};

use super::users::{param, query_params};
use crate::auth::extract::AdminUser;
use crate::egresos::schema::query_number;
use crate::error::AppError;
use crate::http::upload::{
    MAX_BODY_BYTES, Upload, UploadError, check_magic_bytes, is_multipart_request, read_uploads,
};
use crate::http::{Json, OptionalJson};
use crate::products::drafts::Draft;
use crate::products::{self, Body, ListQuery};
use crate::state::AppState;

const BULK_BODY_BYTES: usize = 256 * 1024 * 1024;
const PRODUCT_FIELDS: [&str; 12] = [
    "title",
    "price",
    "stock",
    "category_id",
    "description",
    "sku",
    "state",
    "existingImageUrls",
    "existing_image_urls",
    "deletedImageUrls",
    "deleted_image_urls",
    "slots",
];

type Reply = Result<Json<Value>, AppError>;
type Upl = Result<Response, UploadError>;

fn both(router: Router<AppState>, path: &str, methods: MethodRouter<AppState>) -> Router<AppState> {
    router
        .route(path, methods.clone())
        .route(&format!("{path}/"), methods)
}

pub fn router() -> Router<AppState> {
    let base = "/api/products";
    let mut router = Router::new();
    router = both(router, base, get(admin_list));
    router = both(router, &format!("{base}/public"), get(public_list));
    router = both(
        router,
        &format!("{base}/public/categories"),
        get(public_categories),
    );
    router = both(
        router,
        &format!("{base}/public/best-sellers"),
        get(best_sellers),
    );
    router = both(router, &format!("{base}/public/selection"), get(selection));
    router = both(
        router,
        &format!("{base}/public/{{id}}"),
        get(public_product),
    );
    router = both(router, &format!("{base}/drafts"), get(list_drafts));
    router = both(
        router,
        &format!("{base}/draft/{{id}}"),
        get(read_draft).delete(remove_draft),
    );
    router = both(
        router,
        &format!("{base}/draft/{{id}}/image"),
        get(draft_image),
    );
    router = both(
        router,
        &format!("{base}/save-product"),
        post(save_product).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
    );
    router = both(
        router,
        &format!("{base}/bulk"),
        post(bulk).layer(DefaultBodyLimit::max(BULK_BODY_BYTES)),
    );
    router = both(
        router,
        &format!("{base}/categories"),
        get(admin_categories)
            .merge(post(create_category).layer(DefaultBodyLimit::max(MAX_BODY_BYTES))),
    );
    router = both(
        router,
        &format!("{base}/categories/{{id}}"),
        put(update_category).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
    );
    router = both(
        router,
        &format!("{base}/categories/status/{{id}}/{{status}}"),
        patch(category_status),
    );
    router = both(
        router,
        &format!("{base}/status/{{id}}/{{state}}"),
        patch(change_status),
    );
    router = both(
        router,
        &format!("{base}/stock/{{id}}/{{quantity}}"),
        patch(update_stock),
    );
    both(
        router,
        &format!("{base}/{{id}}"),
        put(update_product)
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .merge(delete(delete_product)),
    )
}

async fn read_form(
    state: &AppState,
    req: Request,
    file_field: &str,
    max_files: usize,
) -> Result<(Body, Vec<Upload>), UploadError> {
    if !is_multipart_request(&req) {
        let OptionalJson(body) = OptionalJson::from_request(req, state).await?;
        let map = match body {
            Some(Value::Object(map)) => map,
            _ => Map::new(),
        };
        return Ok((map, Vec::new()));
    }
    let parsed = read_uploads(state, req, file_field, max_files, &PRODUCT_FIELDS).await?;
    for file in &parsed.files {
        check_magic_bytes(file)?;
    }
    let mut map: Body = Map::new();
    for (key, value) in parsed.fields {
        match map.get_mut(&key) {
            None => {
                map.insert(key, Value::String(value));
            }
            Some(Value::Array(items)) => items.push(Value::String(value)),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, Value::String(value)]);
            }
        }
    }
    Ok((map, parsed.files))
}

fn user_key(admin: &AdminUser) -> String {
    admin.0.id.to_string()
}

fn safe_extension(name: &str) -> String {
    let ext = match name.rfind('.') {
        Some(index) if index > 0 => &name[index..],
        _ => "",
    };
    let valid =
        ext.len() >= 2 && ext.len() <= 7 && ext[1..].chars().all(|c| c.is_ascii_alphanumeric());
    if valid {
        ext.to_string()
    } else {
        ".bin".to_string()
    }
}

async fn save_draft(
    state: &AppState,
    admin: &AdminUser,
    body: &Body,
    file: &Upload,
    product: Option<&str>,
) -> Option<String> {
    let temp_id = uuid::Uuid::new_v4().to_string();
    let dir = PathBuf::from(&state.config.temp_uploads_dir);
    if let Err(error) = tokio::fs::create_dir_all(&dir).await {
        tracing::warn!(error = %error, "draft_save_failed");
        return None;
    }
    let path = dir.join(format!("{temp_id}{}", safe_extension(&file.original_name)));
    if let Err(error) = tokio::fs::write(&path, &file.bytes).await {
        tracing::warn!(error = %error, "draft_save_failed");
        return None;
    }
    let text = |key: &str| body.get(key).filter(|v| v.is_string()).cloned();
    let raw = |key: &str| {
        body.get(key)
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or(json!(""))
    };
    let mut fields = Map::new();
    fields.insert("title".into(), text("title").unwrap_or(json!("")));
    fields.insert("price".into(), raw("price"));
    fields.insert("stock".into(), raw("stock"));
    for key in ["category_id", "sku"] {
        if let Some(value) = text(key) {
            fields.insert(key.into(), value);
        }
    }
    for (name, alias) in [
        ("existingImageUrls", "existing_image_urls"),
        ("deletedImageUrls", "deleted_image_urls"),
    ] {
        let value = body
            .get(name)
            .filter(|v| !v.is_null())
            .or_else(|| body.get(alias));
        let truthy = match value {
            Some(Value::String(s)) => !s.is_empty(),
            Some(Value::Null | Value::Bool(false)) | None => false,
            Some(_) => true,
        };
        if truthy && let Some(value) = value {
            fields.insert(name.into(), value.clone());
        }
    }
    if let Some(product) = product {
        fields.insert("productId".into(), json!(product));
    }
    let draft = Draft {
        temp_id: temp_id.clone(),
        user_id: user_key(admin),
        fields,
        image_path: path,
        image_mime: file.content_type.clone(),
        created_at: jiff::Timestamp::now().as_millisecond(),
    };
    for evicted in state.drafts.save(draft, Instant::now()) {
        let _ = tokio::fs::remove_file(&evicted.image_path).await;
    }
    Some(temp_id)
}

async fn drop_draft(state: &AppState, temp_id: Option<String>) {
    if let Some(draft) = temp_id.and_then(|id| state.drafts.remove(&id)) {
        let _ = tokio::fs::remove_file(&draft.image_path).await;
    }
}

async fn save_product(State(state): State<AppState>, admin: AdminUser, req: Request) -> Upl {
    let (body, mut files) = read_form(&state, req, "productImages", 1).await?;
    let file = files.pop();
    let draft = match &file {
        Some(file) => save_draft(&state, &admin, &body, file, None).await,
        None => None,
    };
    let result = products::save_product(&state, &body, file).await?;
    drop_draft(&state, draft).await;
    Ok((StatusCode::CREATED, Json(result)).into_response())
}

async fn update_product(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<String>,
    req: Request,
) -> Upl {
    let (body, mut files) = read_form(&state, req, "productImages", 1).await?;
    let file = files.pop();
    let draft = match &file {
        Some(file) => save_draft(&state, &admin, &body, file, Some(&id)).await,
        None => None,
    };
    let result = products::update_product(&state, &id, &body, file).await?;
    drop_draft(&state, draft).await;
    Ok(Json(result).into_response())
}

async fn bulk(State(state): State<AppState>, _admin: AdminUser, req: Request) -> Upl {
    let (body, files) = read_form(&state, req, "productImages", 100).await?;
    let slots = products::parse_slots(body.get("slots"))?;
    let (all_ok, result) = products::bulk(&state, slots, files).await?;
    let status = if all_ok {
        StatusCode::CREATED
    } else {
        StatusCode::MULTI_STATUS
    };
    Ok((status, Json(result)).into_response())
}

async fn delete_product(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    products::delete_product(&state, &id).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn change_status(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path((id, new_state)): Path<(String, String)>,
) -> Reply {
    products::change_status(&state, &id, &new_state).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn update_stock(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path((id, quantity)): Path<(String, String)>,
) -> Reply {
    Ok(Json(products::update_stock(&state, &id, &quantity).await?))
}

fn sort_params(params: &[(String, String)]) -> (Option<String>, Option<String>) {
    (
        param(params, "sortBy").filter(|s| !s.is_empty()),
        param(params, "sortOrder").filter(|s| !s.is_empty()),
    )
}

async fn admin_list(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
) -> Reply {
    let params = query_params(raw);
    let page = param(&params, "page").filter(|p| !p.is_empty());
    let limit = param(&params, "limit").filter(|l| !l.is_empty());
    let (Some(page), Some(limit)) = (page, limit) else {
        return Err(AppError::missing_fields(&["page", "limit"]));
    };
    let title = param(&params, "title");
    let category_id = param(&params, "categoryId");
    for (field, value) in [("title", &title), ("categoryId", &category_id)] {
        if value.as_deref() == Some("") {
            return Err(AppError::invalid_payload(
                json!({"field": field, "reason": "empty string"}),
            ));
        }
    }
    let is_active = match param(&params, "isActive").as_deref() {
        None => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => {
            return Err(AppError::invalid_payload(
                json!({"field": "isActive", "reason": "must be true or false"}),
            ));
        }
    };
    let (sort_by, sort_order) = sort_params(&params);
    let query = ListQuery {
        page: products::number_or(Some(&page), 1.0).max(1.0),
        limit: products::number_or(Some(&limit), 10.0).clamp(1.0, 100.0),
        title: title.into_iter().collect(),
        category_id,
        is_active,
        state: param(&params, "state").filter(|s| !s.is_empty()),
        public: false,
        sort_by,
        sort_order,
    };
    Ok(Json(products::list_products(&state, query).await?))
}

async fn public_list(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let title = param(&params, "title")
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let titles = match title {
        Some(t) if t.chars().count() > 2 => {
            let mut shorter = t.clone();
            shorter.pop();
            vec![t, shorter]
        }
        Some(t) => vec![t],
        None => Vec::new(),
    };
    let (sort_by, sort_order) = sort_params(&params);
    let query = ListQuery {
        page: products::number_or(param(&params, "page").as_deref(), 1.0).max(1.0),
        limit: products::number_or(param(&params, "limit").as_deref(), 12.0).clamp(1.0, 50.0),
        title: titles,
        category_id: param(&params, "categoryId").filter(|c| !c.is_empty()),
        is_active: None,
        state: None,
        public: true,
        sort_by,
        sort_order,
    };
    Ok(Json(products::list_products(&state, query).await?))
}

async fn best_sellers(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let limit = param(&params, "limit")
        .filter(|text| !text.trim().is_empty())
        .and_then(|text| query_number(&text))
        .filter(|n| n.is_finite())
        .map_or(8, |n| n.trunc().clamp(1.0, 8.0) as i64);
    Ok(Json(products::best_sellers(&state, limit).await?))
}

async fn selection(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let mut ids: Vec<String> = Vec::new();
    for id in param(&params, "ids").unwrap_or_default().split(',') {
        let id = id.trim();
        if !id.is_empty() && !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
        }
    }
    ids.truncate(8);
    Ok(Json(products::selection(&state, &ids).await?))
}

async fn public_product(State(state): State<AppState>, Path(id): Path<String>) -> Reply {
    Ok(Json(products::public_product(&state, &id).await?))
}

async fn public_categories(State(state): State<AppState>) -> Reply {
    Ok(Json(products::public_categories(&state).await?))
}

async fn admin_categories(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    Ok(Json(products::admin_categories(&state).await?))
}

async fn create_category(State(state): State<AppState>, _admin: AdminUser, req: Request) -> Upl {
    let (body, mut files) = read_form(&state, req, "image", 1).await?;
    products::create_category(&state, &body, files.pop()).await?;
    Ok((StatusCode::CREATED, Json(json!({ "ok": true }))).into_response())
}

async fn update_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    req: Request,
) -> Upl {
    let (body, mut files) = read_form(&state, req, "image", 1).await?;
    products::update_category(&state, &id, &body, files.pop()).await?;
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn category_status(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path((id, status)): Path<(String, String)>,
) -> Reply {
    products::category_status(&state, &id, &status).await?;
    Ok(Json(json!({ "ok": true })))
}

fn draft_not_found() -> AppError {
    AppError::not_found("draft_not_found", "Borrador no encontrado o expirado")
}

fn owned_draft(state: &AppState, admin: &AdminUser, temp_id: &str) -> Result<Draft, AppError> {
    let draft = state
        .drafts
        .get(temp_id, Instant::now())
        .ok_or_else(draft_not_found)?;
    if draft.user_id != user_key(admin) {
        return Err(AppError::forbidden(
            "forbidden",
            "No podés acceder a este borrador",
        ));
    }
    Ok(draft)
}

async fn list_drafts(State(state): State<AppState>, admin: AdminUser) -> Reply {
    let drafts: Vec<Value> = state
        .drafts
        .list(&user_key(&admin), Instant::now())
        .iter()
        .map(Draft::summary)
        .collect();
    Ok(Json(json!({ "ok": true, "drafts": drafts })))
}

async fn read_draft(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    let draft = owned_draft(&state, &admin, &id)?;
    Ok(Json(json!({ "ok": true, "draft": draft.to_json() })))
}

async fn draft_image(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<String>,
) -> Result<Response, AppError> {
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err(AppError::bad_request("invalid_temp_id", "tempId inválido"));
    }
    let draft = owned_draft(&state, &admin, &id)?;
    let Ok(bytes) = tokio::fs::read(&draft.image_path).await else {
        return Ok((
            StatusCode::GONE,
            Json(json!({ "ok": false, "error": "draft_image_gone" })),
        )
            .into_response());
    };
    let mut response = Response::new(HttpBody::from(bytes));
    let mime = if draft.image_mime.is_empty() {
        "application/octet-stream"
    } else {
        &draft.image_mime
    };
    if let Ok(value) = mime.parse() {
        response.headers_mut().insert(CONTENT_TYPE, value);
    }
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, max-age=60"),
    );
    Ok(response)
}

async fn remove_draft(
    State(state): State<AppState>,
    admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    if let Ok(draft) = owned_draft(&state, &admin, &id) {
        drop_draft(&state, Some(draft.temp_id)).await;
    }
    Ok(Json(json!({ "ok": true })))
}
