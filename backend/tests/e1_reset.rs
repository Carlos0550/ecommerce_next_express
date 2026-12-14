mod common;

use common::e1::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

struct Side {
    name: &'static str,
    reset: &'static str,
    confirm: &'static str,
    login: &'static str,
    role: &'static str,
    base: &'static str,
    cuenta: &'static str,
}

const SHOP: Side = Side {
    name: "shop",
    reset: "/api/shop/password/reset",
    confirm: "/api/shop/password/reset/confirm",
    login: "/api/shop/login",
    role: "CUSTOMER",
    base: "http://localhost:3001",
    cuenta: "cliente",
};

const ADMIN: Side = Side {
    name: "admin",
    reset: "/api/admin/password/reset",
    confirm: "/api/admin/password/reset/confirm",
    login: "/api/admin/login",
    role: "ADMIN",
    base: "http://localhost:3000",
    cuenta: "admin",
};

const SIDES: [&Side; 2] = [&SHOP, &ADMIN];
const OLD_PW: &str = "Vieja1234";
const NEW_PW: &str = "Nueva5678";

fn email_of(side: &Side) -> String {
    format!("{}@tienda.com", side.name)
}

async fn seed_side(h: &Harness, side: &Side) -> Seed {
    seed(&h.pool, &email_of(side), side.role, OLD_PW, true).await
}

async fn request(h: &Harness, side: &Side, email: &str) -> Reply {
    h.post(side.reset, &json!({"email": email})).await
}

async fn confirm(h: &Harness, side: &Side, token: &str, password: &str) -> Reply {
    h.post(
        side.confirm,
        &json!({"token": token, "new_password": password}),
    )
    .await
}

async fn start(h: &Harness, side: &Side) -> (Seed, String) {
    let user = seed_side(h, side).await;
    let reply = request(h, side, &user.email).await;
    assert_ok(&reply);
    (user, last_token(h))
}

fn last_token(h: &Harness) -> String {
    let sent = h.mailer.sent();
    reset_token(sent.last().expect("no se mandó ningún mail"))
}

async fn rows(pool: &PgPool) -> Vec<(String, i32, String, bool)> {
    sqlx::query_as(
        r#"SELECT id, "userId", "tokenHash", "usedAt" IS NOT NULL
           FROM "PasswordResetToken" ORDER BY "createdAt", id"#,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn set_expiry(pool: &PgPool, seconds_from_now: f64) {
    sqlx::query(
        r#"UPDATE "PasswordResetToken"
           SET "expiresAt" = (now() AT TIME ZONE 'UTC') + make_interval(secs => $1::float8)"#,
    )
    .bind(seconds_from_now)
    .execute(pool)
    .await
    .unwrap();
}

async fn can_login(h: &Harness, side: &Side, password: &str) -> bool {
    let reply = h
        .post(
            side.login,
            &json!({"email": email_of(side), "password": password}),
        )
        .await;
    reply.status.as_u16() == 200
}

#[sqlx::test(migrations = "./migrations")]
async fn reset_request_requires_email(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        for body in [json!({}), json!({"email": ""}), json!({"email": null})] {
            let reply = h.post(side.reset, &body).await;
            assert_missing_fields(&reply, &["email"]);
        }
    }
    assert!(h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn reset_request_is_always_200_and_only_mails_active_users_of_that_role(pool: PgPool) {
    let h = Harness::new(pool);
    seed(&h.pool, "off-shop@tienda.com", "CUSTOMER", OLD_PW, false).await;
    seed(&h.pool, "off-admin@tienda.com", "ADMIN", OLD_PW, false).await;
    seed(&h.pool, "cliente@tienda.com", "CUSTOMER", OLD_PW, true).await;
    seed(&h.pool, "jefe@tienda.com", "ADMIN", OLD_PW, true).await;
    let cases = [
        (&SHOP, "nadie@tienda.com"),
        (&ADMIN, "nadie@tienda.com"),
        (&SHOP, "off-shop@tienda.com"),
        (&ADMIN, "off-admin@tienda.com"),
        (&SHOP, "jefe@tienda.com"),
        (&ADMIN, "cliente@tienda.com"),
    ];
    for (side, email) in cases {
        let reply = request(&h, side, email).await;
        assert_ok(&reply);
    }
    assert!(h.mailer.sent().is_empty(), "{:?}", h.mailer.sent());
    assert!(rows(&h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn reset_request_mails_the_link_and_does_not_touch_the_password(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let user = seed_side(&h, side).await;
        let hash = db_hash(&h.pool, user.id).await;
        let reply = request(&h, side, &user.email).await;
        assert_ok(&reply);
        assert_eq!(db_hash(&h.pool, user.id).await, hash, "{}", side.name);
        assert!(can_login(&h, side, OLD_PW).await, "{}", side.name);
        let mail = h.mailer.sent().pop().unwrap();
        assert_eq!(mail.to, vec![user.email.clone()], "{}", side.name);
        assert_eq!(mail.subject, "Recuperación de contraseña", "{}", side.name);
        let token = reset_token(&mail);
        assert_eq!(token.len(), 43, "{}", side.name);
        assert!(
            token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "{token}"
        );
        assert_eq!(
            mail_text(&mail),
            format!(
                "Para elegir una contraseña nueva entrá a {}/recuperar?token={token}&cuenta={}. El link vence en 5 minutos y sirve una sola vez. Si no pediste el cambio, ignorá este mensaje.",
                side.base, side.cuenta
            ),
            "{}",
            side.name
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn link_base_has_no_duplicated_trailing_slash(pool: PgPool) {
    let mut config = dev_config();
    config.store_url = Some("http://tienda.test/".to_string());
    config.administrative_panel_url = Some("http://panel.test//".to_string());
    let h = Harness::with_config(config, pool);
    for (side, base) in [(&SHOP, "http://tienda.test"), (&ADMIN, "http://panel.test")] {
        let user = seed_side(&h, side).await;
        request(&h, side, &user.email).await;
        let link = reset_link(&h.mailer.sent().pop().unwrap());
        assert!(
            link.starts_with(&format!("{base}/recuperar?token=")),
            "{}: {link}",
            side.name
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_is_stored_hashed_with_a_five_minute_expiry(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, token) = start(&h, side).await;
        let all = rows(&h.pool).await;
        let row = all
            .iter()
            .find(|r| r.1 == user.id)
            .expect("fila del usuario");
        assert_eq!(row.2, sha256_hex(&token), "{}", side.name);
        assert_ne!(row.2, token);
        assert_eq!(row.2.len(), 64);
        assert!(!row.3, "recién creado no puede estar usado");
        assert!(
            row.0.starts_with('c') && row.0.len() == 25,
            "id cuid: {}",
            row.0
        );
        let seconds: f64 = sqlx::query_scalar(
            r#"SELECT EXTRACT(EPOCH FROM ("expiresAt" - (now() AT TIME ZONE 'UTC')))::float8
               FROM "PasswordResetToken" WHERE "userId" = $1"#,
        )
        .bind(user.id)
        .fetch_one(&h.pool)
        .await
        .unwrap();
        assert!(
            seconds > 270.0 && seconds <= 300.5,
            "{}: vence en {seconds}s",
            side.name
        );
        let leaked: i64 = sqlx::query_scalar(
            r#"SELECT count(*) FROM "PasswordResetToken" t WHERE t::text LIKE '%' || $1 || '%'"#,
        )
        .bind(&token)
        .fetch_one(&h.pool)
        .await
        .unwrap();
        assert_eq!(leaked, 0, "el token en claro está en la base");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_request_gets_a_different_token(pool: PgPool) {
    let h = Harness::new(pool);
    let user = seed_side(&h, &SHOP).await;
    request(&h, &SHOP, &user.email).await;
    let first = last_token(&h);
    request(&h, &SHOP, &user.email).await;
    let second = last_token(&h);
    assert_ne!(first, second);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_request_invalidates_the_previous_token(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let user = seed_side(&h, side).await;
        request(&h, side, &user.email).await;
        let first = last_token(&h);
        request(&h, side, &user.email).await;
        let second = last_token(&h);
        let mine: Vec<_> = rows(&h.pool)
            .await
            .into_iter()
            .filter(|r| r.1 == user.id)
            .collect();
        assert_eq!(mine.len(), 2, "{}", side.name);
        assert!(mine[0].3 && !mine[1].3, "{}: {mine:?}", side.name);
        let reply = confirm(&h, side, &first, NEW_PW).await;
        assert_invalid_reset_token(&reply);
        assert!(can_login(&h, side, OLD_PW).await);
        let reply = confirm(&h, side, &second, NEW_PW).await;
        assert_ok(&reply);
        assert!(can_login(&h, side, NEW_PW).await);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_request_does_not_invalidate_other_users_tokens(pool: PgPool) {
    let h = Harness::new(pool);
    let ana = seed(&h.pool, "ana@tienda.com", "CUSTOMER", OLD_PW, true).await;
    let luis = seed(&h.pool, "luis@tienda.com", "CUSTOMER", OLD_PW, true).await;
    request(&h, &SHOP, &ana.email).await;
    let ana_token = last_token(&h);
    request(&h, &SHOP, &luis.email).await;
    let luis_first = last_token(&h);
    request(&h, &SHOP, &luis.email).await;
    let all = rows(&h.pool).await;
    let ana_rows: Vec<_> = all.iter().filter(|r| r.1 == ana.id).collect();
    assert_eq!(ana_rows.len(), 1);
    assert!(!ana_rows[0].3);
    let reply = confirm(&h, &SHOP, &ana_token, NEW_PW).await;
    assert_ok(&reply);
    let reply = confirm(&h, &SHOP, &luis_first, NEW_PW).await;
    assert_invalid_reset_token(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn reset_request_survives_a_failing_mailer(pool: PgPool) {
    let h = Harness::with_mailer(pool, MemMailer::failing());
    for side in SIDES {
        let user = seed_side(&h, side).await;
        let reply = request(&h, side, &user.email).await;
        assert_ok(&reply);
        assert!(can_login(&h, side, OLD_PW).await);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn confirm_requires_token_and_new_password(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        for body in [
            json!({}),
            json!({"token": "abc"}),
            json!({"new_password": NEW_PW}),
            json!({"token": "", "new_password": NEW_PW}),
            json!({"token": "abc", "new_password": ""}),
            json!({"token": null, "new_password": null}),
        ] {
            let reply = h.post(side.confirm, &body).await;
            assert_missing_fields(&reply, &["token", "new_password"]);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn confirm_with_a_weak_password_is_rejected_first_and_keeps_the_token(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, token) = start(&h, side).await;
        for password in ["Ab123", "abcdef1", "ABCDEF1", "Ab1ññ"] {
            let reply = confirm(&h, side, &token, password).await;
            assert_weak_password(&reply);
            let reply = confirm(&h, side, "token-que-no-existe", password).await;
            assert_weak_password(&reply);
        }
        assert!(can_login(&h, side, OLD_PW).await, "{}", side.name);
        let all = rows(&h.pool).await;
        assert!(
            !all.iter().find(|r| r.1 == user.id).unwrap().3,
            "la contraseña débil gastó el token"
        );
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_ok(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn valid_confirm_changes_the_password_and_burns_the_token(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, token) = start(&h, side).await;
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_ok(&reply);
        let hash = db_hash(&h.pool, user.id).await;
        assert!(password_matches(NEW_PW, &hash), "{}", side.name);
        assert!(!password_matches(OLD_PW, &hash), "{}", side.name);
        assert!(touched_since_seed(&h.pool, user.id).await, "{}", side.name);
        assert!(can_login(&h, side, NEW_PW).await, "{}", side.name);
        assert!(!can_login(&h, side, OLD_PW).await, "{}", side.name);
        let all = rows(&h.pool).await;
        assert!(
            all.iter().find(|r| r.1 == user.id).unwrap().3,
            "{}",
            side.name
        );
        let again = confirm(&h, side, &token, "Otra98765").await;
        assert_invalid_reset_token(&again);
        assert!(password_matches(NEW_PW, &db_hash(&h.pool, user.id).await));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_tokens_are_invalid(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, _) = start(&h, side).await;
        let stored_hash = rows(&h.pool)
            .await
            .into_iter()
            .find(|r| r.1 == user.id)
            .unwrap()
            .2;
        for token in ["nada", "a".repeat(43).as_str(), stored_hash.as_str(), "   "] {
            let reply = confirm(&h, side, token, NEW_PW).await;
            assert_invalid_reset_token(&reply);
        }
        assert!(can_login(&h, side, OLD_PW).await);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn expired_token_is_invalid_and_a_fresh_one_is_valid(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, token) = start(&h, side).await;
        set_expiry(&h.pool, -1.0).await;
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_invalid_reset_token(&reply);
        assert!(password_matches(OLD_PW, &db_hash(&h.pool, user.id).await));
        set_expiry(&h.pool, 60.0).await;
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_ok(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_of_an_inactive_user_is_invalid(pool: PgPool) {
    let h = Harness::new(pool);
    for side in SIDES {
        let (user, token) = start(&h, side).await;
        set_active(&h.pool, user.id, false).await;
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_invalid_reset_token(&reply);
        assert!(password_matches(OLD_PW, &db_hash(&h.pool, user.id).await));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn token_of_a_deleted_user_is_invalid(pool: PgPool) {
    let h = Harness::new(pool);
    let (user, token) = start(&h, &SHOP).await;
    sqlx::query(r#"DELETE FROM "User" WHERE id = $1"#)
        .bind(user.id)
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = confirm(&h, &SHOP, &token, NEW_PW).await;
    assert_invalid_reset_token(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn token_of_the_other_role_is_invalid_and_not_consumed(pool: PgPool) {
    let h = Harness::new(pool);
    for (side, wrong) in [(&SHOP, &ADMIN), (&ADMIN, &SHOP)] {
        let (user, token) = start(&h, side).await;
        let reply = confirm(&h, wrong, &token, NEW_PW).await;
        assert_invalid_reset_token(&reply);
        assert!(password_matches(OLD_PW, &db_hash(&h.pool, user.id).await));
        let all = rows(&h.pool).await;
        assert!(!all.iter().find(|r| r.1 == user.id).unwrap().3);
        let reply = confirm(&h, side, &token, NEW_PW).await;
        assert_ok(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn confirm_does_not_touch_other_users(pool: PgPool) {
    let h = Harness::new(pool);
    let other = seed(&h.pool, "otro@tienda.com", "CUSTOMER", OLD_PW, true).await;
    let other_hash = db_hash(&h.pool, other.id).await;
    let (_, token) = start(&h, &SHOP).await;
    let reply = confirm(&h, &SHOP, &token, NEW_PW).await;
    assert_ok(&reply);
    assert_eq!(db_hash(&h.pool, other.id).await, other_hash);
}

#[sqlx::test(migrations = "./migrations")]
async fn error_bodies_for_invalid_tokens_carry_request_id(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h
        .send(
            json_rq(
                "POST",
                SHOP.confirm,
                &json!({"token": "x", "new_password": NEW_PW}),
            )
            .header("x-request-id", "rid-reset-1"),
        )
        .await;
    assert_invalid_reset_token(&reply);
    let body: Value = reply.json();
    assert_eq!(body["requestId"], json!("rid-reset-1"));
}

#[sqlx::test(migrations = "./migrations")]
async fn tokens_and_links_never_reach_the_logs(pool: PgPool) {
    let (logs, _guard) = capture();
    let h = Harness::new(pool);
    let (_, token) = start(&h, &SHOP).await;
    let reply = confirm(&h, &SHOP, &token, NEW_PW).await;
    assert_ok(&reply);
    let raw = logs.raw();
    assert!(!raw.is_empty(), "no se capturó ningún log");
    for secret in [token.as_str(), "recuperar?token", NEW_PW, OLD_PW] {
        assert!(!raw.contains(secret), "el log contiene {secret}: {raw}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn failing_mailer_does_not_leak_the_token_to_the_logs(pool: PgPool) {
    let (logs, _guard) = capture();
    let h = Harness::with_mailer(pool, MemMailer::failing());
    let user = seed_side(&h, &SHOP).await;
    request(&h, &SHOP, &user.email).await;
    let hash = rows(&h.pool).await.pop().map(|r| r.2).unwrap_or_default();
    let raw = logs.raw();
    assert!(!raw.contains("recuperar?token"), "{raw}");
    if !hash.is_empty() {
        assert!(!raw.contains(&hash), "{raw}");
    }
}
