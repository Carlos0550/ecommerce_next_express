mod common;

use common::e1::*;
use common::*;
use rstest::rstest;
use serde_json::{Value, json};
use sqlx::PgPool;

const AUTH_ROUTES: [&str; 5] = [
    "/api/auth/validate",
    "/api/validate-token",
    "/api/profile/me",
    "/api/admin/validate-token",
    "/api/shop/validate-token",
];

const ADMIN_ONLY: [(&str, &str); 7] = [
    ("POST", "/api/admin/register"),
    ("POST", "/api/admin/password/change"),
    ("POST", "/api/new"),
    ("GET", "/api/auth/users"),
    ("PUT", "/api/auth/users/1/disable"),
    ("PUT", "/api/auth/users/1/enable"),
    ("DELETE", "/api/auth/users/1"),
];

fn signed_variant(case: &str) -> String {
    let good = node_claims(1, "a@a.com", "a", "ADMIN");
    let with_sub = |sub: Value| {
        let mut claims = good.clone();
        claims["sub"] = sub;
        sign_value(&claims)
    };
    match case {
        "garbage" => "abc".to_string(),
        "three_parts" => "a.b.c".to_string(),
        "wrong_secret" => sign_with(&good, "otro-secreto-distinto-al-del-servidor"),
        "expired" => {
            let mut claims = good.clone();
            claims["iat"] = json!(999_000_000);
            claims["exp"] = json!(1_000_000_000);
            sign_value(&claims)
        }
        "alg_none" => unsigned_token(&good),
        "sub_text" => with_sub(json!("abc")),
        "sub_mixed" => with_sub(json!("12abc")),
        "sub_empty" => with_sub(json!("")),
        "sub_missing" => {
            let mut claims = good.clone();
            claims.as_object_mut().unwrap().remove("sub");
            sign_value(&claims)
        }
        other => panic!("caso desconocido {other}"),
    }
}

#[rstest]
#[case(None)]
#[case(Some(""))]
#[case(Some("Bearer"))]
#[case(Some("Bearer a b"))]
#[case(Some("Bearer  abc"))]
#[case(Some("Basic abc"))]
#[case(Some("Token abc"))]
#[case(Some("abc"))]
#[tokio::test]
async fn malformed_authorization_header_is_missing_bearer_token(#[case] header: Option<&str>) {
    let app = app_with_dead_db();
    for route in AUTH_ROUTES {
        let mut rq = Rq::get(route);
        if let Some(value) = header {
            rq = rq.header("authorization", value);
        }
        let reply = call(&app, rq).await;
        assert_auth_error(&reply, 401, "missing_bearer_token");
    }
}

#[rstest]
#[case("garbage")]
#[case("three_parts")]
#[case("wrong_secret")]
#[case("expired")]
#[case("alg_none")]
#[case("sub_text")]
#[case("sub_mixed")]
#[case("sub_empty")]
#[case("sub_missing")]
#[tokio::test]
async fn unusable_token_is_invalid_token_before_touching_the_db(#[case] variant: &str) {
    let app = app_with_dead_db();
    let token = signed_variant(variant);
    for route in AUTH_ROUTES {
        let reply = call(&app, authed("GET", route, &token)).await;
        assert_auth_error(&reply, 401, "invalid_token");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bearer_scheme_is_case_insensitive(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    for scheme in ["Bearer", "bearer", "BEARER", "bEaReR"] {
        let reply = h
            .send(
                Rq::get("/api/auth/validate")
                    .header("authorization", &format!("{scheme} {}", admin.token)),
            )
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{scheme}: {}", reply.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_of_a_user_that_does_not_exist_is_user_not_found(pool: PgPool) {
    let h = Harness::new(pool);
    let token = node_token(98_765, "fantasma@tienda.com", "fantasma", "ADMIN");
    for route in AUTH_ROUTES {
        let reply = h.authed("GET", route, &token).await;
        assert_auth_error(&reply, 401, "user_not_found");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_of_a_deleted_user_is_user_not_found(pool: PgPool) {
    let h = Harness::new(pool);
    let user = seed_customer(&h.pool, "borrado@tienda.com").await;
    let reply = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_eq!(reply.status.as_u16(), 200);
    sqlx::query(r#"DELETE FROM "User" WHERE id = $1"#)
        .bind(user.id)
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_auth_error(&reply, 401, "user_not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn inactive_user_is_account_inactive_on_every_route(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed(&h.pool, "off-admin@tienda.com", "ADMIN", ADMIN_PW, false).await;
    let customer = seed(
        &h.pool,
        "off-cliente@tienda.com",
        "CUSTOMER",
        CUSTOMER_PW,
        false,
    )
    .await;
    for route in AUTH_ROUTES {
        for token in [&admin.token, &customer.token] {
            let reply = h.authed("GET", route, token).await;
            assert_auth_error(&reply, 403, "account_inactive");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn is_active_is_read_from_the_db_on_every_request(pool: PgPool) {
    let h = Harness::new(pool);
    let user = seed_customer(&h.pool, "cambia@tienda.com").await;
    assert_eq!(
        h.authed("GET", "/api/validate-token", &user.token)
            .await
            .status
            .as_u16(),
        200
    );
    set_active(&h.pool, user.id, false).await;
    let reply = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_auth_error(&reply, 403, "account_inactive");
    set_active(&h.pool, user.id, true).await;
    assert_eq!(
        h.authed("GET", "/api/validate-token", &user.token)
            .await
            .status
            .as_u16(),
        200
    );
}

const ROLE_GATES: [(&str, &str, u16); 10] = [
    ("/api/auth/validate", "ADMIN", 200),
    ("/api/auth/validate", "CUSTOMER", 200),
    ("/api/validate-token", "ADMIN", 200),
    ("/api/validate-token", "CUSTOMER", 200),
    ("/api/profile/me", "ADMIN", 200),
    ("/api/profile/me", "CUSTOMER", 200),
    ("/api/admin/validate-token", "ADMIN", 200),
    ("/api/admin/validate-token", "CUSTOMER", 403),
    ("/api/shop/validate-token", "ADMIN", 403),
    ("/api/shop/validate-token", "CUSTOMER", 200),
];

#[sqlx::test(migrations = "./migrations")]
async fn role_gates_per_route(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "rol-admin@tienda.com").await;
    let customer = seed_customer(&h.pool, "rol-cliente@tienda.com").await;
    for (route, role, status) in ROLE_GATES {
        let token = if role == "ADMIN" {
            &admin.token
        } else {
            &customer.token
        };
        let reply = h.authed("GET", route, token).await;
        if status == 403 {
            assert_auth_error(&reply, 403, "forbidden");
        } else {
            assert_eq!(
                reply.status.as_u16(),
                200,
                "{route} como {role}: {}",
                reply.text()
            );
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_only_routes_reject_customers_with_forbidden(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    for (method, path) in ADMIN_ONLY {
        let reply = h
            .authed_json(method, path, &customer.token, &json!({}))
            .await;
        assert_auth_error(&reply, 403, "forbidden");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_only_routes_without_token_are_missing_bearer_token(pool: PgPool) {
    let h = Harness::new(pool);
    for (method, path) in ADMIN_ONLY {
        let reply = h.send(json_rq(method, path, &json!({}))).await;
        assert_auth_error(&reply, 401, "missing_bearer_token");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_only_routes_reject_inactive_admins(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed(&h.pool, "viejo-admin@tienda.com", "ADMIN", ADMIN_PW, false).await;
    for (method, path) in ADMIN_ONLY {
        let reply = h.authed_json(method, path, &admin.token, &json!({})).await;
        assert_auth_error(&reply, 403, "account_inactive");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn role_comes_from_the_token_not_from_the_db(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "ascendido@tienda.com").await;
    let as_admin = node_token(customer.id, &customer.email, &customer.name, "ADMIN");
    let reply = h
        .authed("GET", "/api/admin/validate-token", &as_admin)
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let admin = seed_admin(&h.pool, "degradado@tienda.com").await;
    let as_customer = node_token(admin.id, &admin.email, &admin.name, "CUSTOMER");
    let reply = h
        .authed("GET", "/api/admin/validate-token", &as_customer)
        .await;
    assert_auth_error(&reply, 403, "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn token_signed_the_way_node_does_passes_require_auth(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "node@tienda.com").await;
    let claims = json!({
        "sub": admin.id.to_string(),
        "email": "node@tienda.com",
        "name": "node",
        "role": "ADMIN",
        "subjectType": "admin",
        "iat": 1_760_000_000,
        "exp": 4_000_000_000_i64,
    });
    let token = sign_value(&claims);
    let reply = h.authed("GET", "/api/admin/validate-token", &token).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_token_with_profile_image_claim_passes_require_auth(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "node-shop@tienda.com").await;
    let mut claims = node_claims(customer.id, &customer.email, &customer.name, "CUSTOMER");
    claims["profile_image"] = json!("http://minio/images/avatars/a.png");
    let reply = h
        .authed("GET", "/api/shop/validate-token", &sign_value(&claims))
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn auth_validate_body_is_exact(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "validar@tienda.com").await;
    let reply = h.authed("GET", "/api/auth/validate", &admin.token).await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(
        reply.text(),
        format!(
            r#"{{"ok":true,"id":"{}","email":"validar@tienda.com","name":"validar","is_active":true,"role":"ADMIN","profileImage":null,"subjectType":"admin"}}"#,
            admin.id
        )
    );
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = h.authed("GET", "/api/auth/validate", &customer.token).await;
    assert_eq!(
        reply.text(),
        format!(
            r#"{{"ok":true,"id":"{}","email":"cliente@tienda.com","name":"cliente","is_active":true,"role":"CUSTOMER","profileImage":null,"subjectType":"user"}}"#,
            customer.id
        )
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn user_validate_token_body_is_exact(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = h
        .authed("GET", "/api/validate-token", &customer.token)
        .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(
        reply.text(),
        format!(
            r#"{{"ok":true,"id":"{}","email":"cliente@tienda.com","name":"cliente","is_active":true,"role":"CUSTOMER","profileImage":null,"subjectType":"user"}}"#,
            customer.id
        )
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_validate_token_body_is_exact(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "validar@tienda.com").await;
    let reply = h
        .authed("GET", "/api/admin/validate-token", &admin.token)
        .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(
        reply.text(),
        format!(
            r#"{{"ok":true,"id":"{}","email":"validar@tienda.com","name":"validar","is_active":true,"role":"ADMIN","profileImage":null,"is_clerk":false,"subjectType":"admin"}}"#,
            admin.id
        )
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_validate_token_body_is_exact(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = h
        .authed("GET", "/api/shop/validate-token", &customer.token)
        .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(
        reply.text(),
        format!(
            r#"{{"ok":true,"id":"{}","email":"cliente@tienda.com","name":"cliente","is_active":true,"role":"CUSTOMER","profileImage":null,"subjectType":"user"}}"#,
            customer.id
        )
    );
}

fn sample_claims(id: i32, profile_image: Option<&str>) -> cinnamon_api::auth::jwt::Claims {
    cinnamon_api::auth::jwt::Claims {
        sub: id.to_string(),
        email: "ida@tienda.com".to_string(),
        name: "ida".to_string(),
        role: "CUSTOMER".to_string(),
        subject_type: "user".to_string(),
        profile_image: profile_image.map(str::to_string),
        iat: IAT as u64,
        exp: EXP as u64,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_signed_with_jwt_sign_round_trips_through_the_app(pool: PgPool) {
    use cinnamon_api::auth::jwt::{sign, verify};
    let h = Harness::new(pool);
    let user = seed_customer(&h.pool, "ida@tienda.com").await;
    let config = dev_config();
    for image in [None, Some("http://storage.test/images/avatars/a.png")] {
        let claims = sample_claims(user.id, image);
        let token = sign(&config, &claims);
        let decoded = decode_token(&token);
        assert_eq!(decoded["sub"], json!(user.id.to_string()));
        assert_eq!(decoded["subjectType"], json!("user"));
        assert_eq!(decoded["exp"], json!(EXP));
        assert_eq!(decoded.get("profile_image").and_then(Value::as_str), image);
        let reply = h.authed("GET", "/api/shop/validate-token", &token).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        let back = verify(&config, &token).expect("verify acepta lo que firma sign");
        assert_eq!(back.sub, claims.sub);
        assert_eq!(back.email, claims.email);
        assert_eq!(back.role, claims.role);
        assert_eq!(back.subject_type, claims.subject_type);
        assert_eq!(back.profile_image, claims.profile_image);
        assert_eq!(back.exp, claims.exp);
    }
}

#[test]
fn jwt_verify_rejects_foreign_expired_and_tampered_tokens() {
    use cinnamon_api::auth::jwt::{sign, verify};
    let config = dev_config();
    let good = sign(&config, &sample_claims(1, None));
    assert!(verify(&config, &good).is_some());
    let mut other = dev_config();
    other.jwt_secret = "otro-secreto-distinto-al-del-servidor".to_string();
    assert!(verify(&other, &good).is_none());
    let mut expired = sample_claims(1, None);
    expired.iat = 999_000_000;
    expired.exp = 1_000_000_000;
    assert!(verify(&config, &sign(&config, &expired)).is_none());
    let mut parts: Vec<String> = good.split('.').map(str::to_string).collect();
    parts[1] = parts[1].chars().rev().collect();
    assert!(verify(&config, &parts.join(".")).is_none());
    assert!(verify(&config, "basura").is_none());
    assert!(
        verify(
            &config,
            &unsigned_token(&node_claims(1, "a@a.com", "a", "ADMIN"))
        )
        .is_none()
    );
}

#[test]
fn jwt_issue_uses_the_configured_lifetime() {
    use cinnamon_api::auth::jwt::issue;
    for (expires_in, seconds) in [("7d", 604_800), ("2h", 7_200), ("basura", 604_800)] {
        let mut config = dev_config();
        config.jwt_expires_in = expires_in.to_string();
        let token = issue(&config, 5, "a@a.com", "a", "ADMIN", "admin", None);
        assert_eq!(token_ttl_seconds(&token), seconds, "{expires_in}");
        assert_eq!(decode_token(&token)["sub"], json!("5"));
    }
}
