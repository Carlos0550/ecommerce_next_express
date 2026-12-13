mod common;

use common::e1::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

const ADMIN_CHANGE: &str = "/api/admin/password/change";
const SHOP_CHANGE: &str = "/api/shop/password/change";

const WEAK: [&str; 12] = [
    "Ab1",
    "Ab123",
    "abcdef1",
    "ABCDEF1",
    "Abcdefg",
    "abcdefgh",
    "12345678",
    "!!!!!!!!",
    "Ab1ññ",
    "ñÑ1ñÑñ",
    "ÁÉÍ1óú",
    "Ab1!!",
];

const STRONG: [&str; 6] = [
    "Ab1234",
    "Ab1!@#$",
    "Contraseña1",
    "Ab1ñññ",
    "Aa1 aa",
    "Zz9_-.,;",
];

#[sqlx::test(migrations = "./migrations")]
async fn change_requires_old_and_new_password(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    for body in [
        json!({}),
        json!({"old_password": ADMIN_PW}),
        json!({"new_password": "Nueva1234"}),
        json!({"old_password": "", "new_password": "Nueva1234"}),
        json!({"old_password": ADMIN_PW, "new_password": ""}),
        json!({"old_password": null, "new_password": null}),
    ] {
        for (path, token) in [(ADMIN_CHANGE, &admin.token), (SHOP_CHANGE, &customer.token)] {
            let reply = h.authed_json("POST", path, token, &body).await;
            assert_missing_fields(&reply, &["old_password", "new_password"]);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_change_updates_the_password(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    let other = seed_admin(&h.pool, "otro@tienda.com").await;
    let other_hash = db_hash(&h.pool, other.id).await;
    let reply = h
        .authed_json(
            "POST",
            ADMIN_CHANGE,
            &admin.token,
            &json!({"old_password": ADMIN_PW, "new_password": "Nueva1234"}),
        )
        .await;
    assert_ok(&reply);
    let hash = db_hash(&h.pool, admin.id).await;
    assert!(password_matches("Nueva1234", &hash));
    assert!(!password_matches(ADMIN_PW, &hash));
    assert!(touched_since_seed(&h.pool, admin.id).await);
    assert_eq!(db_hash(&h.pool, other.id).await, other_hash);
    let old_login = h
        .post(
            "/api/admin/login",
            &json!({"email": "admin@tienda.com", "password": ADMIN_PW}),
        )
        .await;
    assert_invalid_credentials(&old_login);
    let new_login = h
        .post(
            "/api/admin/login",
            &json!({"email": "admin@tienda.com", "password": "Nueva1234"}),
        )
        .await;
    assert_eq!(new_login.status.as_u16(), 200, "{}", new_login.text());
    let still_valid = h.authed("GET", "/api/auth/validate", &admin.token).await;
    assert_eq!(still_valid.status.as_u16(), 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_change_updates_the_password_for_customers_and_admins(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    for (user, old) in [(&customer, CUSTOMER_PW), (&admin, ADMIN_PW)] {
        let reply = h
            .authed_json(
                "POST",
                SHOP_CHANGE,
                &user.token,
                &json!({"old_password": old, "new_password": "Nueva1234"}),
            )
            .await;
        assert_ok(&reply);
        let hash = db_hash(&h.pool, user.id).await;
        assert!(password_matches("Nueva1234", &hash), "{}", user.email);
        assert!(!password_matches(old, &hash), "{}", user.email);
        assert!(touched_since_seed(&h.pool, user.id).await);
    }
    let login = h
        .post(
            "/api/shop/login",
            &json!({"email": "cliente@tienda.com", "password": "Nueva1234"}),
        )
        .await;
    assert_eq!(login.status.as_u16(), 200, "{}", login.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_old_password_is_401_and_changes_nothing(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let admin_hash = db_hash(&h.pool, admin.id).await;
    let customer_hash = db_hash(&h.pool, customer.id).await;
    for (path, token) in [(ADMIN_CHANGE, &admin.token), (SHOP_CHANGE, &customer.token)] {
        let reply = h
            .authed_json(
                "POST",
                path,
                token,
                &json!({"old_password": "Incorrecta1", "new_password": "Nueva1234"}),
            )
            .await;
        assert_app_error(
            &reply,
            401,
            "invalid_old_password",
            "La contraseña actual es incorrecta",
        );
    }
    assert_eq!(db_hash(&h.pool, admin.id).await, admin_hash);
    assert_eq!(db_hash(&h.pool, customer.id).await, customer_hash);
}

#[sqlx::test(migrations = "./migrations")]
async fn weak_new_password_is_rejected_before_checking_the_old_one(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let admin_hash = db_hash(&h.pool, admin.id).await;
    let customer_hash = db_hash(&h.pool, customer.id).await;
    for password in WEAK {
        for (path, token, old) in [
            (ADMIN_CHANGE, &admin.token, ADMIN_PW),
            (SHOP_CHANGE, &customer.token, CUSTOMER_PW),
            (ADMIN_CHANGE, &admin.token, "Incorrecta1"),
            (SHOP_CHANGE, &customer.token, "Incorrecta1"),
        ] {
            let reply = h
                .authed_json(
                    "POST",
                    path,
                    token,
                    &json!({"old_password": old, "new_password": password}),
                )
                .await;
            assert_weak_password(&reply);
        }
    }
    assert_eq!(db_hash(&h.pool, admin.id).await, admin_hash);
    assert_eq!(db_hash(&h.pool, customer.id).await, customer_hash);
}

#[sqlx::test(migrations = "./migrations")]
async fn strong_new_passwords_are_accepted_in_sequence(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let mut admin_old = ADMIN_PW.to_string();
    let mut customer_old = CUSTOMER_PW.to_string();
    for password in STRONG {
        let reply = h
            .authed_json(
                "POST",
                ADMIN_CHANGE,
                &admin.token,
                &json!({"old_password": admin_old, "new_password": password}),
            )
            .await;
        assert_ok(&reply);
        assert!(
            password_matches(password, &db_hash(&h.pool, admin.id).await),
            "{password}"
        );
        admin_old = password.to_string();
        let reply = h
            .authed_json(
                "POST",
                SHOP_CHANGE,
                &customer.token,
                &json!({"old_password": customer_old, "new_password": password}),
            )
            .await;
        assert_ok(&reply);
        assert!(
            password_matches(password, &db_hash(&h.pool, customer.id).await),
            "{password}"
        );
        customer_old = password.to_string();
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn old_weak_password_can_still_be_the_old_one(pool: PgPool) {
    let h = Harness::new(pool);
    let user = seed(&h.pool, "viejo@tienda.com", "CUSTOMER", "abc", true).await;
    let reply = h
        .authed_json(
            "POST",
            SHOP_CHANGE,
            &user.token,
            &json!({"old_password": "abc", "new_password": "Nueva1234"}),
        )
        .await;
    assert_ok(&reply);
    assert!(password_matches(
        "Nueva1234",
        &db_hash(&h.pool, user.id).await
    ));
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_change_is_forbidden_for_customers(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let hash = db_hash(&h.pool, customer.id).await;
    let reply = h
        .authed_json(
            "POST",
            ADMIN_CHANGE,
            &customer.token,
            &json!({"old_password": CUSTOMER_PW, "new_password": "Nueva1234"}),
        )
        .await;
    assert_auth_error(&reply, 403, "forbidden");
    assert_eq!(db_hash(&h.pool, customer.id).await, hash);
}

#[sqlx::test(migrations = "./migrations")]
async fn change_without_token_is_unauthorized(pool: PgPool) {
    let h = Harness::new(pool);
    for path in [ADMIN_CHANGE, SHOP_CHANGE] {
        let reply = h
            .post(
                path,
                &json!({"old_password": ADMIN_PW, "new_password": "Nueva1234"}),
            )
            .await;
        assert_auth_error(&reply, 401, "missing_bearer_token");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn passwords_never_reach_the_logs(pool: PgPool) {
    let (logs, _guard) = capture();
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "admin@tienda.com").await;
    h.post(
        "/api/admin/login",
        &json!({"email": "admin@tienda.com", "password": ADMIN_PW}),
    )
    .await;
    let reply = h
        .authed_json(
            "POST",
            ADMIN_CHANGE,
            &admin.token,
            &json!({"old_password": ADMIN_PW, "new_password": "Secreta9876"}),
        )
        .await;
    assert_ok(&reply);
    h.post(
        "/api/shop/register",
        &json!({"email": "nuevo@tienda.com", "name": "Nuevo", "password": "Registro4321"}),
    )
    .await;
    let raw = logs.raw();
    assert!(!raw.is_empty(), "no se capturó ningún log");
    for secret in [
        ADMIN_PW,
        "Secreta9876",
        "Registro4321",
        admin.token.as_str(),
    ] {
        assert!(!raw.contains(secret), "el log contiene {secret}: {raw}");
    }
}
