use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use super::input::js_number;
use super::jwt::{self, Claims};
use crate::http::Json;
use crate::state::AppState;

#[derive(Debug)]
pub struct AuthRejection {
    status: StatusCode,
    code: &'static str,
}

impl AuthRejection {
    fn new(status: StatusCode, code: &'static str) -> AuthRejection {
        AuthRejection { status, code }
    }

    fn invalid_token() -> AuthRejection {
        AuthRejection::new(StatusCode::UNAUTHORIZED, "invalid_token")
    }
}

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({ "ok": false, "error": self.code })),
        )
            .into_response()
    }
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub claims: Claims,
    pub id: i32,
}

pub struct AdminUser(pub AuthUser);

pub struct CustomerUser(pub AuthUser);

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let header = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let parts: Vec<&str> = header.split(' ').collect();
    if parts.len() != 2 {
        return None;
    }
    let (scheme, token) = (parts[0], parts[1]);
    if scheme.is_empty() || token.is_empty() || !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    Some(token)
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<AuthUser, AuthRejection> {
        let token = bearer_token(&parts.headers)
            .ok_or_else(|| AuthRejection::new(StatusCode::UNAUTHORIZED, "missing_bearer_token"))?;
        let claims = jwt::verify(&state.config, token).ok_or_else(AuthRejection::invalid_token)?;
        if claims.sub.is_empty() {
            return Err(AuthRejection::invalid_token());
        }
        let number = js_number(&claims.sub).ok_or_else(AuthRejection::invalid_token)?;
        let internal =
            || AuthRejection::new(StatusCode::INTERNAL_SERVER_ERROR, "auth_internal_error");
        if number.fract() != 0.0 || number < f64::from(i32::MIN) || number > f64::from(i32::MAX) {
            return Err(internal());
        }
        let id = number as i32;

        let row: Option<(bool,)> = sqlx::query_as(r#"SELECT is_active FROM "User" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .map_err(|error| {
                tracing::error!(error = %error, "auth_middleware_error");
                internal()
            })?;
        match row {
            None => Err(AuthRejection::new(
                StatusCode::UNAUTHORIZED,
                "user_not_found",
            )),
            Some((false,)) => Err(AuthRejection::new(
                StatusCode::FORBIDDEN,
                "account_inactive",
            )),
            Some((true,)) => Ok(AuthUser { claims, id }),
        }
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<AdminUser, AuthRejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.claims.role == "ADMIN" {
            Ok(AdminUser(user))
        } else {
            Err(AuthRejection::new(StatusCode::FORBIDDEN, "forbidden"))
        }
    }
}

impl FromRequestParts<AppState> for CustomerUser {
    type Rejection = AuthRejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<CustomerUser, AuthRejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.claims.role == "ADMIN" {
            Err(AuthRejection::new(StatusCode::FORBIDDEN, "forbidden"))
        } else {
            Ok(CustomerUser(user))
        }
    }
}

pub struct MaybeUser(pub Option<AuthUser>);

impl MaybeUser {
    pub fn is_admin(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|user| user.claims.role == "ADMIN")
    }
}

impl FromRequestParts<AppState> for MaybeUser {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<MaybeUser, std::convert::Infallible> {
        Ok(MaybeUser(
            AuthUser::from_request_parts(parts, state).await.ok(),
        ))
    }
}
