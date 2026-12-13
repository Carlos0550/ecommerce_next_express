mod common;

use common::e1::*;
use common::*;
use jsonwebtoken::{Algorithm, decode_header};
use rstest::rstest;
use serde_json::{Value, json};
use sqlx::PgPool;

const ADMIN_EMAIL: &str = "admin@tienda.com";
const CUSTOMER_EMAIL: &str = "cliente@tienda.com";

async fn world(pool: PgPool) -> (Harness, Seed, Seed) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, ADMIN_EMAIL).await;
    let customer = seed_customer(&h.pool, CUSTOMER_EMAIL).await;
    (h, admin, customer)
}

fn keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

fn sorted(list: &[&str]) -> Vec<String> {
    let mut list: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    list.sort();
    list
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_login_returns_token_and_user(pool: PgPool) {
    let (h, admin, _) = world(pool).await;
    let reply = h
        .post(
            "/api/admin/login",
            &json!({"email": ADMIN_EMAIL, "password": ADMIN_PW}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(keys(&body), sorted(&["ok", "token", "user"]));
    assert_eq!(
        body["user"],
        json!({
            "id": admin.id,
            "email": ADMIN_EMAIL,
            "name": "admin",
            "role": "ADMIN",
            "profile_image": null,
            "is_active": true
        })
    );
    assert!(body["user"]["id"].is_number());
    assert!(body["user"].get("password").is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_login_token_carries_the_node_payload(pool: PgPool) {
    let (h, admin, _) = world(pool).await;
    let reply = h
        .post(
            "/api/admin/login",
            &json!({"email": ADMIN_EMAIL, "password": ADMIN_PW}),
        )
        .await;
    let token = reply.json()["token"].as_str().unwrap().to_string();
    assert_eq!(decode_header(&token).unwrap().alg, Algorithm::HS256);
    let claims = decode_token(&token);
    assert_eq!(
        keys(&claims),
        sorted(&["sub", "email", "name", "role", "subjectType", "iat", "exp"])
    );
    assert_eq!(claims["sub"], json!(admin.id.to_string()));
    assert_eq!(claims["email"], json!(ADMIN_EMAIL));
    assert_eq!(claims["name"], json!("admin"));
    assert_eq!(claims["role"], json!("ADMIN"));
    assert_eq!(claims["subjectType"], json!("admin"));
    assert!(claims["iat"].is_i64() && claims["exp"].is_i64());
    assert_eq!(token_ttl_seconds(&token), 604_800);
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_login_returns_token_and_user_with_profile_image(pool: PgPool) {
    let (h, _, customer) = world(pool).await;
    sqlx::query(
        r#"UPDATE "User" SET profile_image = 'http://minio/images/avatars/yo.png' WHERE id = $1"#,
    )
    .bind(customer.id)
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h
        .post(
            "/api/shop/login",
            &json!({"email": CUSTOMER_EMAIL, "password": CUSTOMER_PW}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys(&body), sorted(&["ok", "token", "user"]));
    assert_eq!(
        body["user"],
        json!({
            "id": customer.id,
            "email": CUSTOMER_EMAIL,
            "name": "cliente",
            "role": "CUSTOMER",
            "is_active": true,
            "profile_image": "http://minio/images/avatars/yo.png"
        })
    );
    let token = body["token"].as_str().unwrap();
    let claims = decode_token(token);
    assert_eq!(
        keys(&claims),
        sorted(&[
            "sub",
            "email",
            "name",
            "profile_image",
            "role",
            "subjectType",
            "iat",
            "exp"
        ])
    );
    assert_eq!(claims["sub"], json!(customer.id.to_string()));
    assert_eq!(claims["role"], json!("CUSTOMER"));
    assert_eq!(claims["subjectType"], json!("user"));
    assert_eq!(
        claims["profile_image"],
        json!("http://minio/images/avatars/yo.png")
    );
    assert_eq!(token_ttl_seconds(token), 604_800);
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_login_token_keeps_a_null_profile_image(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    let reply = h
        .post(
            "/api/shop/login",
            &json!({"email": CUSTOMER_EMAIL, "password": CUSTOMER_PW}),
        )
        .await;
    let body = reply.json();
    assert_eq!(body["user"]["profile_image"], Value::Null);
    let claims = decode_token(body["token"].as_str().unwrap());
    assert_eq!(claims.get("profile_image"), Some(&Value::Null));
}

#[sqlx::test(migrations = "./migrations")]
async fn api_login_is_the_admin_login(pool: PgPool) {
    let (h, admin, _) = world(pool).await;
    let reply = h
        .post(
            "/api/login",
            &json!({"email": ADMIN_EMAIL, "password": ADMIN_PW}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(
        body["user"],
        json!({
            "id": admin.id,
            "email": ADMIN_EMAIL,
            "name": "admin",
            "role": "ADMIN",
            "profile_image": null,
            "is_active": true
        })
    );
    let claims = decode_token(body["token"].as_str().unwrap());
    assert_eq!(claims["subjectType"], json!("admin"));
    assert_eq!(claims["role"], json!("ADMIN"));
}

#[sqlx::test(migrations = "./migrations")]
async fn token_from_login_is_accepted_by_require_auth(pool: PgPool) {
    let (h, admin, customer) = world(pool).await;
    for (path, email, password, id) in [
        ("/api/admin/login", ADMIN_EMAIL, ADMIN_PW, admin.id),
        ("/api/login", ADMIN_EMAIL, ADMIN_PW, admin.id),
        ("/api/shop/login", CUSTOMER_EMAIL, CUSTOMER_PW, customer.id),
    ] {
        let login = h
            .post(path, &json!({"email": email, "password": password}))
            .await;
        let token = login.json()["token"].as_str().unwrap().to_string();
        let reply = h.authed("GET", "/api/auth/validate", &token).await;
        assert_eq!(reply.status.as_u16(), 200, "{path}: {}", reply.text());
        assert_eq!(reply.json()["id"], json!(id.to_string()), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn jwt_expires_in_sets_the_token_lifetime(pool: PgPool) {
    for (expires_in, seconds) in [("7d", 604_800), ("1h", 3_600), ("90m", 5_400), ("30s", 30)] {
        let mut config = dev_config();
        config.jwt_expires_in = expires_in.to_string();
        let h = Harness::with_config(config, pool.clone());
        if id_of(&h.pool, ADMIN_EMAIL).await.is_none() {
            seed_admin(&h.pool, ADMIN_EMAIL).await;
        }
        let reply = h
            .post(
                "/api/admin/login",
                &json!({"email": ADMIN_EMAIL, "password": ADMIN_PW}),
            )
            .await;
        let token = reply.json()["token"].as_str().unwrap().to_string();
        assert_eq!(token_ttl_seconds(&token), seconds, "{expires_in}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn old_weak_passwords_still_log_in(pool: PgPool) {
    let h = Harness::new(pool);
    seed(&h.pool, "viejo-admin@tienda.com", "ADMIN", "abc", true).await;
    seed(
        &h.pool,
        "viejo-cliente@tienda.com",
        "CUSTOMER",
        "1234",
        true,
    )
    .await;
    for (path, email, password) in [
        ("/api/admin/login", "viejo-admin@tienda.com", "abc"),
        ("/api/login", "viejo-admin@tienda.com", "abc"),
        ("/api/shop/login", "viejo-cliente@tienda.com", "1234"),
    ] {
        let reply = h
            .post(path, &json!({"email": email, "password": password}))
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{path}: {}", reply.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bad_credentials_are_401_invalid_credentials(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    seed(&h.pool, "off-admin@tienda.com", "ADMIN", ADMIN_PW, false).await;
    seed(
        &h.pool,
        "off-cliente@tienda.com",
        "CUSTOMER",
        CUSTOMER_PW,
        false,
    )
    .await;
    let cases: [(&str, &str, &str); 14] = [
        ("/api/admin/login", "nadie@tienda.com", ADMIN_PW),
        ("/api/admin/login", ADMIN_EMAIL, "otra"),
        ("/api/admin/login", ADMIN_EMAIL, ""),
        ("/api/admin/login", "off-admin@tienda.com", ADMIN_PW),
        ("/api/admin/login", CUSTOMER_EMAIL, CUSTOMER_PW),
        ("/api/admin/login", "ADMIN@tienda.com", ADMIN_PW),
        ("/api/shop/login", "nadie@tienda.com", CUSTOMER_PW),
        ("/api/shop/login", CUSTOMER_EMAIL, "otra"),
        ("/api/shop/login", "off-cliente@tienda.com", CUSTOMER_PW),
        ("/api/shop/login", ADMIN_EMAIL, ADMIN_PW),
        ("/api/login", "nadie@tienda.com", ADMIN_PW),
        ("/api/login", ADMIN_EMAIL, "otra"),
        ("/api/login", "off-admin@tienda.com", ADMIN_PW),
        ("/api/login", CUSTOMER_EMAIL, CUSTOMER_PW),
    ];
    for (path, email, password) in cases {
        let reply = h
            .post(path, &json!({"email": email, "password": password}))
            .await;
        assert_invalid_credentials(&reply);
    }
}

fn non_string_emails() -> Vec<Value> {
    vec![
        json!(null),
        json!(0),
        json!(123),
        json!(true),
        json!(false),
        json!(""),
        json!({"contains": "admin"}),
        json!({"not": ""}),
        json!({"startsWith": "a"}),
        json!(["admin@tienda.com"]),
        json!([]),
        json!({}),
    ]
}

fn non_string_passwords() -> Vec<Value> {
    vec![
        json!(null),
        json!(0),
        json!(123456),
        json!(true),
        json!(""),
        json!({"a": 1}),
        json!(["Admin123"]),
    ]
}

#[sqlx::test(migrations = "./migrations")]
async fn login_without_a_string_email_never_authenticates_anyone(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    for (path, password) in [
        ("/api/admin/login", ADMIN_PW),
        ("/api/shop/login", CUSTOMER_PW),
    ] {
        let reply = h.post(path, &json!({"password": password})).await;
        assert_invalid_credentials(&reply);
        let reply = h.post(path, &json!({})).await;
        assert_invalid_credentials(&reply);
        for email in non_string_emails() {
            let reply = h
                .post(path, &json!({"email": email, "password": password}))
                .await;
            assert_invalid_credentials(&reply);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn login_without_a_string_password_never_authenticates(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    for (path, email) in [
        ("/api/admin/login", ADMIN_EMAIL),
        ("/api/shop/login", CUSTOMER_EMAIL),
        ("/api/login", ADMIN_EMAIL),
    ] {
        let reply = h.post(path, &json!({"email": email})).await;
        assert_invalid_credentials(&reply);
        for password in non_string_passwords() {
            let reply = h
                .post(path, &json!({"email": email, "password": password}))
                .await;
            assert_invalid_credentials(&reply);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn api_login_with_a_non_string_email_never_authenticates(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    for email in non_string_emails() {
        let reply = h
            .post("/api/login", &json!({"email": email, "password": ADMIN_PW}))
            .await;
        assert_invalid_credentials(&reply);
    }
    let reply = h.post("/api/login", &json!({"password": ADMIN_PW})).await;
    assert_invalid_credentials(&reply);
}

#[rstest]
#[case(json!({"email": "plainaddress", "password": "x"}))]
#[case(json!({"email": "@tienda.com", "password": "x"}))]
#[case(json!({"email": "admin@", "password": "x"}))]
#[case(json!({"email": "admin@tienda", "password": "x"}))]
#[case(json!({"email": "ad min@tienda.com", "password": "x"}))]
#[case(json!({"email": "admin@@tienda.com", "password": "x"}))]
#[tokio::test]
async fn api_login_with_a_malformed_email_string_is_invalid_email(#[case] body: Value) {
    let reply = call(&app_with_dead_db(), json_rq("POST", "/api/login", &body)).await;
    assert_app_error(&reply, 400, "invalid_email", "Email inválido");
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_and_shop_login_do_not_validate_the_email_format(pool: PgPool) {
    let (h, _, _) = world(pool).await;
    for path in ["/api/admin/login", "/api/shop/login"] {
        let reply = h
            .post(path, &json!({"email": "no-es-un-mail", "password": "x"}))
            .await;
        assert_invalid_credentials(&reply);
    }
}

#[rstest]
#[case("/api/admin/login")]
#[case("/api/shop/login")]
#[case("/api/login")]
#[tokio::test]
async fn empty_or_non_string_password_is_401_without_touching_the_db(#[case] path: &str) {
    let passwords = [
        json!(""),
        json!(null),
        json!(0),
        json!(123456),
        json!(true),
        json!({"a": 1}),
        json!(["Admin123"]),
    ];
    for password in passwords {
        let body = json!({"email": "admin@tienda.com", "password": password});
        let reply = call(&app_with_dead_db(), json_rq("POST", path, &body)).await;
        assert_invalid_credentials(&reply);
    }
    let reply = call(
        &app_with_dead_db(),
        json_rq("POST", path, &json!({"email": "admin@tienda.com"})),
    )
    .await;
    assert_invalid_credentials(&reply);
}

#[rstest]
#[case("/api/admin/login")]
#[case("/api/shop/login")]
#[tokio::test]
async fn empty_or_non_string_email_is_401_without_touching_the_db(#[case] path: &str) {
    let emails = [
        json!(""),
        json!(null),
        json!(0),
        json!(123),
        json!(true),
        json!({"contains": "a"}),
        json!(["a@a.com"]),
    ];
    for email in emails {
        let body = json!({"email": email, "password": "Admin123"});
        let reply = call(&app_with_dead_db(), json_rq("POST", path, &body)).await;
        assert_invalid_credentials(&reply);
    }
    for body in [
        json!({"password": "Admin123"}),
        json!({"email": "", "password": ""}),
        json!({}),
    ] {
        let reply = call(&app_with_dead_db(), json_rq("POST", path, &body)).await;
        assert_invalid_credentials(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_with_empty_password_or_empty_email_cannot_log_in_with_empties(pool: PgPool) {
    let h = Harness::new(pool);
    seed(&h.pool, "vacia@tienda.com", "ADMIN", "", true).await;
    seed(&h.pool, "", "ADMIN", ADMIN_PW, true).await;
    for (path, email, password) in [
        ("/api/admin/login", "vacia@tienda.com", ""),
        ("/api/admin/login", "", ADMIN_PW),
        ("/api/login", "vacia@tienda.com", ""),
    ] {
        let reply = h
            .post(path, &json!({"email": email, "password": password}))
            .await;
        assert_invalid_credentials(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_with_empty_password_or_empty_email_cannot_log_in_with_empties(pool: PgPool) {
    let h = Harness::new(pool);
    seed(&h.pool, "vacia-cliente@tienda.com", "CUSTOMER", "", true).await;
    seed(&h.pool, "", "CUSTOMER", CUSTOMER_PW, true).await;
    for (email, password) in [("vacia-cliente@tienda.com", ""), ("", CUSTOMER_PW)] {
        let reply = h
            .post(
                "/api/shop/login",
                &json!({"email": email, "password": password}),
            )
            .await;
        assert_invalid_credentials(&reply);
    }
}
