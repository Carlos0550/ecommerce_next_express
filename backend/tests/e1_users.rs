mod common;

use common::e1::*;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};

async fn seed_many(pool: &PgPool, count: i32, role: &str, prefix: &str) {
    sqlx::query(
        r#"INSERT INTO "User" (email, name, password, role, is_active, created_at, updated_at)
           SELECT $3::text || g::text || '@tienda.com', $3::text || ' ' || g::text, 'sin-hash', $1::"UserRole", true,
                  timestamptz '2021-01-01 00:00:00+00' + make_interval(mins => g), now()
           FROM generate_series(1, $2) g"#,
    )
    .bind(role)
    .bind(count)
    .bind(prefix)
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_named(
    pool: &PgPool,
    email: &str,
    name: &str,
    role: &str,
    minutes: i32,
    active: bool,
) -> i32 {
    sqlx::query_scalar(
        r#"INSERT INTO "User" (email, name, password, role, is_active, created_at, updated_at)
           VALUES ($1, $2, 'sin-hash', $3::"UserRole", $4,
                   timestamptz '2022-01-01 00:00:00+00' + make_interval(mins => $5), now())
           RETURNING id"#,
    )
    .bind(email)
    .bind(name)
    .bind(role)
    .bind(active)
    .bind(minutes)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn list(h: &Harness, token: &str, query: &str) -> Value {
    let reply = h
        .authed("GET", &format!("/api/auth/users{query}"), token)
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
    reply.json()
}

fn emails(body: &Value) -> Vec<String> {
    body["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["email"].as_str().unwrap().to_string())
        .collect()
}

fn emails_of(prefix: &str, from: i32, to: i32) -> Vec<String> {
    let range: Vec<i32> = if from >= to {
        (to..=from).rev().collect()
    } else {
        (from..=to).collect()
    };
    range
        .iter()
        .map(|n| format!("{prefix}{n}@tienda.com"))
        .collect()
}

async fn world(pool: PgPool) -> (Harness, Seed) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    seed_many(&h.pool, 25, "CUSTOMER", "cli").await;
    (h, admin)
}

#[sqlx::test(migrations = "./migrations")]
async fn default_list_is_customers_newest_first_with_ten_per_page(pool: PgPool) {
    let (h, admin) = world(pool).await;
    let body = list(&h, &admin.token, "").await;
    assert_eq!(body["ok"], json!(true));
    assert_eq!(emails(&body), emails_of("cli", 25, 16));
    assert_eq!(
        body["pagination"],
        json!({"total": 25, "page": 1, "limit": 10, "totalPages": 3, "hasNextPage": true, "hasPrevPage": false})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn listed_users_have_exactly_the_public_fields_with_string_ids(pool: PgPool) {
    let (h, admin) = world(pool).await;
    let id = insert_named(&h.pool, "off@tienda.com", "apagado", "CUSTOMER", 5, false).await;
    sqlx::query(r#"UPDATE "User" SET phone = '1155550000' WHERE id = $1"#)
        .bind(id)
        .execute(&h.pool)
        .await
        .unwrap();
    let body = list(&h, &admin.token, "?limit=2").await;
    assert_eq!(
        body["users"][0],
        json!({
            "id": id.to_string(),
            "name": "apagado",
            "email": "off@tienda.com",
            "role": "CUSTOMER",
            "phone": "1155550000",
            "is_active": false
        })
    );
    let second = &body["users"][1];
    assert!(second["id"].is_string());
    assert_eq!(second["phone"], Value::Null);
    assert_eq!(second["is_active"], json!(true));
    let mut keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["email", "id", "is_active", "name", "phone", "role"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn pagination_walks_the_whole_list(pool: PgPool) {
    let (h, admin) = world(pool).await;
    let cases = [
        (
            "?page=1&limit=10",
            emails_of("cli", 25, 16),
            1,
            10,
            3,
            true,
            false,
        ),
        (
            "?page=2&limit=10",
            emails_of("cli", 15, 6),
            2,
            10,
            3,
            true,
            true,
        ),
        (
            "?page=3&limit=10",
            emails_of("cli", 5, 1),
            3,
            10,
            3,
            false,
            true,
        ),
        (
            "?page=1&limit=25",
            emails_of("cli", 25, 1),
            1,
            25,
            1,
            false,
            false,
        ),
        (
            "?page=5&limit=5",
            emails_of("cli", 5, 1),
            5,
            5,
            5,
            false,
            true,
        ),
        (
            "?page=2&limit=7",
            emails_of("cli", 18, 12),
            2,
            7,
            4,
            true,
            true,
        ),
    ];
    for (query, expected, page, limit, total_pages, next, prev) in cases {
        let body = list(&h, &admin.token, query).await;
        assert_eq!(emails(&body), expected, "{query}");
        assert_eq!(
            body["pagination"],
            json!({"total": 25, "page": page, "limit": limit, "totalPages": total_pages, "hasNextPage": next, "hasPrevPage": prev}),
            "{query}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn page_and_limit_are_clamped_like_node(pool: PgPool) {
    let (h, admin) = world(pool).await;
    let cases = [
        ("?limit=1000", 100, 1, 25),
        ("?limit=100", 100, 1, 25),
        ("?limit=101", 100, 1, 25),
        ("?limit=0", 10, 1, 10),
        ("?limit=-5", 1, 1, 1),
        ("?limit=abc", 10, 1, 10),
        ("?limit=", 10, 1, 10),
        ("?page=0", 10, 1, 10),
        ("?page=-3", 10, 1, 10),
        ("?page=abc", 10, 1, 10),
        ("?page=", 10, 1, 10),
    ];
    for (query, limit, page, count) in cases {
        let body = list(&h, &admin.token, query).await;
        assert_eq!(body["pagination"]["limit"], json!(limit), "{query}");
        assert_eq!(body["pagination"]["page"], json!(page), "{query}");
        assert_eq!(body["users"].as_array().unwrap().len(), count, "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn page_past_the_end_is_empty(pool: PgPool) {
    let (h, admin) = world(pool).await;
    let body = list(&h, &admin.token, "?page=99").await;
    assert_eq!(body["users"], json!([]));
    assert_eq!(
        body["pagination"],
        json!({"total": 25, "page": 99, "limit": 10, "totalPages": 3, "hasNextPage": false, "hasPrevPage": true})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn empty_result_has_one_page(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let body = list(&h, &admin.token, "").await;
    assert_eq!(body["users"], json!([]));
    assert_eq!(
        body["pagination"],
        json!({"total": 0, "page": 1, "limit": 10, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn type_filter_admin_lists_admins_and_anything_else_lists_customers(pool: PgPool) {
    let (h, admin) = world(pool).await;
    insert_named(&h.pool, "adm2@tienda.com", "admin dos", "ADMIN", 1, true).await;
    insert_named(&h.pool, "adm3@tienda.com", "admin tres", "ADMIN", 2, true).await;
    let body = list(&h, &admin.token, "?type=admin").await;
    assert_eq!(
        emails(&body),
        vec!["adm3@tienda.com", "adm2@tienda.com", "jefe@tienda.com"]
    );
    assert_eq!(body["pagination"]["total"], json!(3));
    assert!(
        body["users"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u["role"] == "ADMIN")
    );
    for query in ["?type=ADMIN", "?type=Admin"] {
        let body = list(&h, &admin.token, query).await;
        assert_eq!(body["pagination"]["total"], json!(3), "{query}");
    }
    for query in ["", "?type=customer", "?type=", "?type=x", "?type=admins"] {
        let body = list(&h, &admin.token, query).await;
        assert_eq!(body["pagination"]["total"], json!(25), "{query}");
        assert!(
            body["users"]
                .as_array()
                .unwrap()
                .iter()
                .all(|u| u["role"] == "CUSTOMER"),
            "{query}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn search_matches_name_or_email_ignoring_case_and_spaces(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    insert_named(&h.pool, "ana@correo.com", "Ana Lopez", "CUSTOMER", 1, true).await;
    insert_named(&h.pool, "pedro@ANAHI.com", "Pedro", "CUSTOMER", 2, true).await;
    insert_named(&h.pool, "luis@x.com", "Luis", "CUSTOMER", 3, true).await;
    insert_named(&h.pool, "zoe@x.com", "Zoe Banana", "CUSTOMER", 4, true).await;
    insert_named(&h.pool, "ana-admin@x.com", "Ana Admin", "ADMIN", 5, true).await;
    let cases: [(&str, Vec<&str>); 8] = [
        (
            "?search=ANA",
            vec!["zoe@x.com", "pedro@ANAHI.com", "ana@correo.com"],
        ),
        (
            "?search=ana",
            vec!["zoe@x.com", "pedro@ANAHI.com", "ana@correo.com"],
        ),
        ("?search=%20luis%20", vec!["luis@x.com"]),
        ("?search=lopez", vec!["ana@correo.com"]),
        ("?search=%40x.com", vec!["zoe@x.com", "luis@x.com"]),
        ("?search=zzz", vec![]),
        ("?search=ana&type=admin", vec!["ana-admin@x.com"]),
        ("?search=ana&limit=1&page=2", vec!["pedro@ANAHI.com"]),
    ];
    for (query, expected) in cases {
        let body = list(&h, &admin.token, query).await;
        assert_eq!(emails(&body), expected, "{query}");
    }
    let body = list(&h, &admin.token, "?search=ana").await;
    assert_eq!(body["pagination"]["total"], json!(3));
    let body = list(&h, &admin.token, "?search=zzz").await;
    assert_eq!(body["pagination"]["totalPages"], json!(1));
    let body = list(&h, &admin.token, "?search=%20%20%20").await;
    assert_eq!(body["pagination"]["total"], json!(4));
}

#[sqlx::test(migrations = "./migrations")]
async fn disable_and_enable_flip_is_active(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    let other = seed_customer(&h.pool, "otro@tienda.com").await;
    let reply = h
        .authed(
            "PUT",
            &format!("/api/auth/users/{}/disable", user.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    assert!(!db_active(&h.pool, user.id).await);
    assert!(db_active(&h.pool, other.id).await);
    assert!(touched_since_seed(&h.pool, user.id).await);
    let blocked = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_auth_error(&blocked, 403, "account_inactive");
    let login = h
        .post(
            "/api/shop/login",
            &json!({"email": "cliente@tienda.com", "password": CUSTOMER_PW}),
        )
        .await;
    assert_invalid_credentials(&login);
    let again = h
        .authed(
            "PUT",
            &format!("/api/auth/users/{}/disable", user.id),
            &admin.token,
        )
        .await;
    assert_ok(&again);
    let reply = h
        .authed(
            "PUT",
            &format!("/api/auth/users/{}/enable", user.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    assert!(db_active(&h.pool, user.id).await);
    let back = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_eq!(back.status.as_u16(), 200);
    let login = h
        .post(
            "/api/shop/login",
            &json!({"email": "cliente@tienda.com", "password": CUSTOMER_PW}),
        )
        .await;
    assert_eq!(login.status.as_u16(), 200, "{}", login.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn enable_reactivates_an_inactive_admin_account(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let off = seed(&h.pool, "off@tienda.com", "ADMIN", ADMIN_PW, false).await;
    let reply = h
        .authed(
            "PUT",
            &format!("/api/auth/users/{}/enable", off.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    assert!(db_active(&h.pool, off.id).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_can_disable_itself_and_loses_access(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = h
        .authed(
            "PUT",
            &format!("/api/auth/users/{}/disable", admin.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    let next = h.authed("GET", "/api/auth/users", &admin.token).await;
    assert_auth_error(&next, 403, "account_inactive");
}

#[sqlx::test(migrations = "./migrations")]
async fn disable_enable_delete_of_an_unknown_user_is_404(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    for (method, suffix) in [("PUT", "/disable"), ("PUT", "/enable"), ("DELETE", "")] {
        let reply = h
            .authed(
                method,
                &format!("/api/auth/users/987654{suffix}"),
                &admin.token,
            )
            .await;
        assert_app_error(&reply, 404, "user_not_found", "Usuario no encontrado");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn non_numeric_ids_are_a_database_validation_error(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let before = user_count(&h.pool).await;
    for (method, suffix) in [("PUT", "/disable"), ("PUT", "/enable"), ("DELETE", "")] {
        for id in ["abc", "1.5", "-", "1e3x"] {
            let reply = h
                .authed(
                    method,
                    &format!("/api/auth/users/{id}{suffix}"),
                    &admin.token,
                )
                .await;
            assert_app_error(
                &reply,
                400,
                "database_validation_error",
                "Datos inválidos para la base de datos",
            );
        }
    }
    assert_eq!(user_count(&h.pool).await, before);
    assert!(db_active(&h.pool, admin.id).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn non_integer_page_or_limit_is_a_database_validation_error(pool: PgPool) {
    let (h, admin) = world(pool).await;
    for query in ["?page=1.5", "?limit=2.5", "?page=2.25&limit=3"] {
        let reply = h
            .authed("GET", &format!("/api/auth/users{query}"), &admin.token)
            .await;
        assert_app_error(
            &reply,
            400,
            "database_validation_error",
            "Datos inválidos para la base de datos",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_removes_the_user_and_nothing_else(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    let other = seed_customer(&h.pool, "otro@tienda.com").await;
    let reply = h
        .authed(
            "DELETE",
            &format!("/api/auth/users/{}", user.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    assert!(id_of(&h.pool, "cliente@tienda.com").await.is_none());
    assert!(id_of(&h.pool, "otro@tienda.com").await.is_some());
    assert_eq!(user_count(&h.pool).await, 2);
    let gone = h.authed("GET", "/api/validate-token", &user.token).await;
    assert_auth_error(&gone, 401, "user_not_found");
    let again = h
        .authed(
            "DELETE",
            &format!("/api/auth/users/{}", user.id),
            &admin.token,
        )
        .await;
    assert_app_error(&again, 404, "user_not_found", "Usuario no encontrado");
    assert!(db_active(&h.pool, other.id).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_can_delete_itself(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    seed_admin(&h.pool, "otro@tienda.com").await;
    let reply = h
        .authed(
            "DELETE",
            &format!("/api/auth/users/{}", admin.id),
            &admin.token,
        )
        .await;
    assert_ok(&reply);
    let next = h.authed("GET", "/api/auth/users", &admin.token).await;
    assert_auth_error(&next, 401, "user_not_found");
}

async fn count_where(pool: &PgPool, sql: &str, id: i32) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn user_id_of(pool: &PgPool, sql: &str) -> Option<i32> {
    sqlx::query_scalar(AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_cascades_and_nulls_the_references(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    let id = user.id;
    for sql in [
        r#"INSERT INTO "Cart" ("userId") VALUES ($1)"#,
        r#"INSERT INTO "Orders" (id, "userId", payment_method) VALUES ('ord1', $1, 'EFECTIVO')"#,
        r#"INSERT INTO "Sales" (id, payment_method, source, "userId") VALUES ('sale1', 'EFECTIVO', 'CAJA', $1)"#,
        r#"INSERT INTO "PasswordResetToken" (id, "userId", "tokenHash", "expiresAt") VALUES ('tok1', $1, 'hash1', now())"#,
    ] {
        sqlx::query(sql).bind(id).execute(&h.pool).await.unwrap();
    }
    sqlx::query(r#"INSERT INTO "EgresosCategories" (id, title) VALUES ('cat1', 'Varios')"#)
        .execute(&h.pool)
        .await
        .unwrap();
    sqlx::query(
        r#"INSERT INTO "Egresos" (id, title, payment_method, "categoryId", egreso_date, updated_at, "userId")
           VALUES ('eg1', 'luz', 'EFECTIVO', 'cat1', date '2026-01-01', now(), $1)"#,
    )
    .bind(id)
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h
        .authed("DELETE", &format!("/api/auth/users/{id}"), &admin.token)
        .await;
    assert_ok(&reply);
    assert_eq!(
        count_where(
            &h.pool,
            r#"SELECT count(*) FROM "Cart" WHERE "userId" = $1"#,
            id
        )
        .await,
        0
    );
    assert_eq!(
        count_where(
            &h.pool,
            r#"SELECT count(*) FROM "PasswordResetToken" WHERE "userId" = $1"#,
            id
        )
        .await,
        0
    );
    for (table, row) in [("Orders", "ord1"), ("Sales", "sale1"), ("Egresos", "eg1")] {
        let sql = format!(r#"SELECT "userId" FROM "{table}" WHERE id = '{row}'"#);
        assert_eq!(user_id_of(&h.pool, &sql).await, None, "{table}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_of_a_user_with_a_whatsapp_session_is_a_409_and_keeps_everything(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    sqlx::query(r#"INSERT INTO "WhatsAppSession" (phone, "userId", state) VALUES ('5491100000000', $1, 'idle')"#)
        .bind(user.id)
        .execute(&h.pool)
        .await
        .unwrap();
    sqlx::query(r#"INSERT INTO "Cart" ("userId") VALUES ($1)"#)
        .bind(user.id)
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = h
        .authed(
            "DELETE",
            &format!("/api/auth/users/{}", user.id),
            &admin.token,
        )
        .await;
    assert_app_error(
        &reply,
        409,
        "foreign_key_violation",
        "Violación de referencia",
    );
    assert!(id_of(&h.pool, "cliente@tienda.com").await.is_some());
    assert_eq!(
        count_where(
            &h.pool,
            r#"SELECT count(*) FROM "Cart" WHERE "userId" = $1"#,
            user.id
        )
        .await,
        1
    );
}
