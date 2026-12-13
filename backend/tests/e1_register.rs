mod common;

use common::e1::*;
use common::*;
use rstest::rstest;
use serde_json::{Value, json};
use sqlx::PgPool;

const USER_KEYS: [&str; 13] = [
    "created_at",
    "email",
    "id",
    "is_active",
    "name",
    "phone",
    "profile_image",
    "role",
    "shipping_city",
    "shipping_postal_code",
    "shipping_province",
    "shipping_street",
    "updated_at",
];

fn sorted_keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

fn expected_keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn from(ip: u32, rq: Rq) -> Rq {
    rq.ip(&format!("10.2.0.{ip}"))
}

fn register_body(email: &str, name: &str, password: &str) -> Value {
    json!({"email": email, "name": name, "password": password})
}

async fn register(h: &Harness, ip: u32, body: &Value) -> Reply {
    h.send(from(ip, json_rq("POST", "/api/shop/register", body)))
        .await
}

async fn admin_register(h: &Harness, token: &str, body: &Value) -> Reply {
    h.authed_json("POST", "/api/admin/register", token, body)
        .await
}

async fn new_user(h: &Harness, token: &str, body: &Value) -> Reply {
    h.authed_json("POST", "/api/new", token, body).await
}

#[rstest]
#[case("/api/shop/register")]
#[case("/api/register")]
#[tokio::test]
async fn register_requires_email_name_and_password(#[case] path: &str) {
    let bodies = [
        json!({"email": "a@tienda.com", "password": "Clave123"}),
        json!({"email": "a@tienda.com", "name": "", "password": "Clave123"}),
        json!({"email": "a@tienda.com", "name": null, "password": "Clave123"}),
        json!({"email": "a@tienda.com", "name": "Ana"}),
        json!({"email": "a@tienda.com", "name": "Ana", "password": ""}),
        json!({"email": "a@tienda.com", "name": "Ana", "password": null}),
        json!({"email": "a@tienda.com", "name": "", "password": "Clave123", "asAdmin": true}),
    ];
    for body in bodies.iter() {
        let reply = call(&app_with_dead_db(), json_rq("POST", path, body)).await;
        assert_missing_fields(&reply, &["email", "name", "password"]);
    }
}

#[tokio::test]
async fn shop_register_requires_email_too() {
    for body in [
        json!({"name": "Ana", "password": "Clave123"}),
        json!({"email": "", "name": "Ana", "password": "Clave123"}),
        json!({"email": null, "name": "Ana", "password": "Clave123"}),
        json!({}),
    ] {
        let reply = call(
            &app_with_dead_db(),
            json_rq("POST", "/api/shop/register", &body),
        )
        .await;
        assert_missing_fields(&reply, &["email", "name", "password"]);
    }
}

#[rstest]
#[case(json!({}))]
#[case(json!({"name": "Ana", "password": "Clave123"}))]
#[case(json!({"email": null, "name": "Ana", "password": "Clave123"}))]
#[case(json!({"email": "", "name": "Ana", "password": "Clave123"}))]
#[case(json!({"email": "no-es-mail", "name": "Ana", "password": "Clave123"}))]
#[case(json!({"email": "ana@tienda", "name": "Ana", "password": "Clave123"}))]
#[case(json!({"email": "ana@@tienda.com", "name": "Ana", "password": "Clave123"}))]
#[tokio::test]
async fn api_register_validates_the_email_first(#[case] body: Value) {
    let reply = call(&app_with_dead_db(), json_rq("POST", "/api/register", &body)).await;
    assert_app_error(&reply, 400, "invalid_email", "Email inválido");
}

#[rstest]
#[case("Ab1")]
#[case("Ab123")]
#[case("abcdef1")]
#[case("ABCDEF1")]
#[case("Abcdefg")]
#[case("abcdefgh")]
#[case("ABCDEFGH")]
#[case("12345678")]
#[case("!!!!!!!!")]
#[case("Ab1ññ")]
#[case("ñÑ1ñÑñ")]
#[case("ÁÉÍ1óú")]
#[case("Ab1!!")]
#[case("      ")]
#[tokio::test]
async fn weak_passwords_are_rejected_before_touching_the_db(#[case] password: &str) {
    for path in ["/api/shop/register", "/api/register"] {
        let body = register_body("ana@tienda.com", "Ana", password);
        let reply = call(&app_with_dead_db(), json_rq("POST", path, &body)).await;
        assert_weak_password(&reply);
    }
}

#[tokio::test]
async fn weak_password_wins_over_admin_registration_disabled() {
    let body =
        json!({"email": "ana@tienda.com", "name": "Ana", "password": "debil", "asAdmin": true});
    let reply = call(
        &app_with_dead_db(),
        json_rq("POST", "/api/shop/register", &body),
    )
    .await;
    assert_weak_password(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn weak_password_wins_over_email_already_registered(pool: PgPool) {
    let h = Harness::new(pool);
    seed_customer(&h.pool, "ana@tienda.com").await;
    let reply = register(&h, 1, &register_body("ana@tienda.com", "Ana", "debil")).await;
    assert_weak_password(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_register_creates_the_customer(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = register(
        &h,
        1,
        &register_body("Ana@Tienda.COM", "  María López  ", "Clave123"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    let id = id_of(&h.pool, "Ana@Tienda.COM").await.expect("fila creada");
    assert_eq!(
        body["user"],
        json!({"id": id, "email": "Ana@Tienda.COM", "name": "maría lópez"})
    );
    assert!(body["user"]["id"].is_number());
    assert_eq!(sorted_keys(&body), expected_keys(&["ok", "token", "user"]));
    assert_eq!(body["ok"], json!(true));
    assert_eq!(
        text_col(&h.pool, id, "role").await.as_deref(),
        Some("CUSTOMER")
    );
    assert_eq!(
        text_col(&h.pool, id, "name").await.as_deref(),
        Some("maría lópez")
    );
    assert_eq!(
        text_col(&h.pool, id, "is_active").await.as_deref(),
        Some("true")
    );
    assert_eq!(text_col(&h.pool, id, "profile_image").await, None);
    let hash = db_hash(&h.pool, id).await;
    assert_ne!(hash, "Clave123");
    assert!(password_matches("Clave123", &hash));
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_register_token_is_a_customer_token_without_image(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = register(&h, 1, &register_body("ana@tienda.com", "Ana", "Clave123")).await;
    let body = reply.json();
    let id = id_of(&h.pool, "ana@tienda.com").await.unwrap();
    let token = body["token"].as_str().unwrap();
    let claims = decode_token(token);
    assert_eq!(
        sorted_keys(&claims),
        expected_keys(&["email", "exp", "iat", "name", "role", "sub", "subjectType"])
    );
    assert_eq!(claims["sub"], json!(id.to_string()));
    assert_eq!(claims["email"], json!("ana@tienda.com"));
    assert_eq!(claims["name"], json!("ana"));
    assert_eq!(claims["role"], json!("CUSTOMER"));
    assert_eq!(claims["subjectType"], json!("user"));
    assert_eq!(token_ttl_seconds(token), 604_800);
    let reply = h.authed("GET", "/api/shop/validate-token", token).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn api_register_behaves_like_shop_register(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h
        .send(from(
            1,
            json_rq(
                "POST",
                "/api/register",
                &register_body("ana@tienda.com", " Ana ", "Clave123"),
            ),
        ))
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let id = id_of(&h.pool, "ana@tienda.com").await.unwrap();
    assert_eq!(
        reply.json()["user"],
        json!({"id": id, "email": "ana@tienda.com", "name": "ana"})
    );
    assert_eq!(
        text_col(&h.pool, id, "role").await.as_deref(),
        Some("CUSTOMER")
    );
    assert_eq!(only_mail(&h).to, vec!["ana@tienda.com".to_string()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn strong_passwords_are_accepted_and_log_in(pool: PgPool) {
    let h = Harness::new(pool);
    let passwords = [
        "Ab1234",
        "Ab1!@#$",
        "Contraseña1",
        "Ab1ñññ",
        "Aa1 aa",
        "aB3-_.,;",
    ];
    for (n, password) in passwords.iter().enumerate() {
        let email = format!("fuerte{n}@tienda.com");
        let reply = register(&h, n as u32 + 1, &register_body(&email, "Fuerte", password)).await;
        assert_eq!(reply.status.as_u16(), 200, "{password}: {}", reply.text());
        let login = h
            .post(
                "/api/shop/login",
                &json!({"email": email, "password": password}),
            )
            .await;
        assert_eq!(login.status.as_u16(), 200, "{password}: {}", login.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn as_admin_truthy_is_403_and_creates_nothing(pool: PgPool) {
    let h = Harness::new(pool);
    let truthy = [
        json!(true),
        json!("yes"),
        json!("false"),
        json!(1),
        json!({"a": 1}),
    ];
    for (n, value) in truthy.iter().enumerate() {
        let body =
            json!({"email": "x@tienda.com", "name": "X", "password": "Clave123", "asAdmin": value});
        let reply = register(&h, n as u32 + 1, &body).await;
        assert_app_error(
            &reply,
            403,
            "admin_registration_disabled",
            "El registro de administradores no está habilitado",
        );
    }
    assert_eq!(user_count(&h.pool).await, 0);
    assert!(h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn as_admin_falsy_registers_a_customer(pool: PgPool) {
    let h = Harness::new(pool);
    let falsy = [json!(false), json!(0), json!(""), json!(null)];
    for (n, value) in falsy.iter().enumerate() {
        let email = format!("falsy{n}@tienda.com");
        let body = json!({"email": email, "name": "X", "password": "Clave123", "asAdmin": value});
        let reply = register(&h, n as u32 + 1, &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{value}: {}", reply.text());
        let id = id_of(&h.pool, &email).await.unwrap();
        assert_eq!(
            text_col(&h.pool, id, "role").await.as_deref(),
            Some("CUSTOMER")
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn taken_email_is_409_for_any_role_and_state(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    seed_admin(&h.pool, "admin@tienda.com").await;
    seed(&h.pool, "off@tienda.com", "CUSTOMER", CUSTOMER_PW, false).await;
    let before = user_count(&h.pool).await;
    let hash_before = db_hash(&h.pool, customer.id).await;
    for (n, email) in ["cliente@tienda.com", "admin@tienda.com", "off@tienda.com"]
        .iter()
        .enumerate()
    {
        let reply = register(&h, n as u32 + 1, &register_body(email, "Otro", "Clave123")).await;
        assert_app_error(
            &reply,
            409,
            "email_already_registered",
            "El correo ya está registrado",
        );
    }
    assert_eq!(user_count(&h.pool).await, before);
    assert_eq!(db_hash(&h.pool, customer.id).await, hash_before);
    assert!(h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn shop_register_sends_the_welcome_mail_with_defaults(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = register(
        &h,
        1,
        &register_body("ana@tienda.com", "ana maria", "Clave123"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200);
    let mail = only_mail(&h);
    assert_eq!(mail.to, vec!["ana@tienda.com".to_string()]);
    assert_eq!(mail.subject, "Bienvenido/a a Tienda online");
    assert_eq!(
        mail_text(&mail),
        "Hola Ana Maria, tu contraseña es: Clave123"
    );
    let html = mail_html(&mail);
    assert!(html.contains("Ana Maria"), "{html}");
    assert!(
        html.contains("Tu contraseña de acceso es: <strong>Clave123</strong>"),
        "{html}"
    );
    assert!(html.contains("Tienda online"), "{html}");
    assert!(html.contains("#C9A4FF"), "paleta kuromi por defecto");
    assert!(
        !html.contains("{{"),
        "quedaron marcas sin reemplazar: {html}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn welcome_mail_uses_the_business_and_its_active_palette(pool: PgPool) {
    let h = Harness::new(pool);
    seed_business(&h.pool, "Kuromi Shop", "ocean").await;
    register(&h, 1, &register_body("ana@tienda.com", "ana", "Clave123")).await;
    let mail = only_mail(&h);
    assert_eq!(mail.subject, "Bienvenido/a a Kuromi Shop");
    let html = mail_html(&mail);
    for expected in [
        "Kuromi Shop",
        "Calle Falsa 123",
        "Rosario",
        "Santa Fe",
        "#1F87A6",
        "#F4F8FA",
    ] {
        assert!(html.contains(expected), "falta {expected}: {html}");
    }
    assert!(!html.contains("#C9A4FF"), "no debería usar kuromi: {html}");
    assert!(!html.contains("{{"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_palette_falls_back_to_kuromi(pool: PgPool) {
    let h = Harness::new(pool);
    seed_business(&h.pool, "Mi Negocio", "no-existe").await;
    register(&h, 1, &register_body("ana@tienda.com", "ana", "Clave123")).await;
    let html = mail_html(&only_mail(&h));
    assert!(html.contains("#C9A4FF"), "{html}");
    assert!(html.contains("Mi Negocio"));
}

#[sqlx::test(migrations = "./migrations")]
async fn register_survives_a_failing_mailer(pool: PgPool) {
    let h = Harness::with_mailer(pool, MemMailer::failing());
    let reply = register(&h, 1, &register_body("ana@tienda.com", "Ana", "Clave123")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert!(reply.json()["token"].is_string());
    assert!(id_of(&h.pool, "ana@tienda.com").await.is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_creates_an_admin_with_all_columns_but_password(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = admin_register(
        &h,
        &admin.token,
        &json!({"email": "nuevo@tienda.com", "name": "  Pedro Gomez "}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    let user = &body["user"];
    assert_eq!(sorted_keys(user), expected_keys(&USER_KEYS));
    let id = id_of(&h.pool, "nuevo@tienda.com").await.unwrap();
    assert_eq!(user["id"], json!(id));
    assert!(user["id"].is_number());
    assert_eq!(user["email"], json!("nuevo@tienda.com"));
    assert_eq!(user["name"], json!("pedro gomez"));
    assert_eq!(user["role"], json!("ADMIN"));
    assert_eq!(user["is_active"], json!(true));
    for key in [
        "profile_image",
        "phone",
        "shipping_city",
        "shipping_postal_code",
        "shipping_province",
        "shipping_street",
    ] {
        assert_eq!(user[key], Value::Null, "{key}");
    }
    assert!(is_iso_ms(&user["created_at"]), "{}", user["created_at"]);
    assert!(is_iso_ms(&user["updated_at"]), "{}", user["updated_at"]);
    assert_eq!(
        text_col(&h.pool, id, "role").await.as_deref(),
        Some("ADMIN")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_mails_a_generated_password_that_works(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    admin_register(
        &h,
        &admin.token,
        &json!({"email": "nuevo@tienda.com", "name": "pedro gomez"}),
    )
    .await;
    let mail = only_mail(&h);
    assert_eq!(mail.to, vec!["nuevo@tienda.com".to_string()]);
    assert_eq!(mail.subject, "Bienvenido/a a Tienda online");
    let text = mail_text(&mail);
    assert!(
        text.starts_with("Hola Pedro Gomez, tu contraseña es: "),
        "{text}"
    );
    let password = password_from_text(&text);
    assert!(is_generated_shape(&password), "{password}");
    let html = mail_html(&mail);
    assert!(
        html.contains(&format!(
            "Tu contraseña de acceso es: <strong>{password}</strong>"
        )),
        "{html}"
    );
    let id = id_of(&h.pool, "nuevo@tienda.com").await.unwrap();
    assert!(password_matches(&password, &db_hash(&h.pool, id).await));
    let login = h
        .post(
            "/api/admin/login",
            &json!({"email": "nuevo@tienda.com", "password": password}),
        )
        .await;
    assert_eq!(login.status.as_u16(), 200, "{}", login.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn generated_passwords_always_satisfy_the_rule(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    for n in 0..60 {
        let reply = admin_register(
            &h,
            &admin.token,
            &json!({"email": format!("gen{n}@tienda.com"), "name": "gen"}),
        )
        .await;
        assert_eq!(reply.status.as_u16(), 200, "{n}: {}", reply.text());
    }
    let sent = h.mailer.sent();
    assert_eq!(sent.len(), 60);
    for mail in sent {
        let password = password_from_text(&mail_text(&mail));
        assert!(is_generated_shape(&password), "{password}");
        assert!(is_strong(&password), "{password} no cumple la regla");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_requires_email_and_name(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    for body in [
        json!({}),
        json!({"name": "Pedro"}),
        json!({"email": "a@tienda.com"}),
        json!({"email": "", "name": "Pedro"}),
        json!({"email": "a@tienda.com", "name": ""}),
        json!({"email": null, "name": null}),
    ] {
        let reply = admin_register(&h, &admin.token, &body).await;
        assert_missing_fields(&reply, &["email", "name"]);
    }
    assert_eq!(user_count(&h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_does_not_validate_the_email_format(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = admin_register(
        &h,
        &admin.token,
        &json!({"email": "sin-formato", "name": "x"}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert!(id_of(&h.pool, "sin-formato").await.is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_taken_email_is_409(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    seed_customer(&h.pool, "cliente@tienda.com").await;
    for email in ["cliente@tienda.com", "jefe@tienda.com"] {
        let reply = admin_register(&h, &admin.token, &json!({"email": email, "name": "x"})).await;
        assert_app_error(
            &reply,
            409,
            "email_already_registered",
            "El correo ya está registrado",
        );
    }
    assert_eq!(user_count(&h.pool).await, 2);
    assert!(h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_register_survives_a_failing_mailer(pool: PgPool) {
    let h = Harness::with_mailer(pool, MemMailer::failing());
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = admin_register(
        &h,
        &admin.token,
        &json!({"email": "n@tienda.com", "name": "n"}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert!(id_of(&h.pool, "n@tienda.com").await.is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_requires_name_email_and_role_id(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    for body in [
        json!({}),
        json!({"email": "a@tienda.com", "role_id": 2}),
        json!({"name": "A", "role_id": 2}),
        json!({"name": "A", "email": "a@tienda.com"}),
        json!({"name": "A", "email": "a@tienda.com", "role_id": 0}),
        json!({"name": "A", "email": "a@tienda.com", "role_id": null}),
        json!({"name": "", "email": "a@tienda.com", "role_id": 2}),
        json!({"name": "A", "email": "", "role_id": 2}),
    ] {
        let reply = new_user(&h, &admin.token, &body).await;
        assert_missing_fields(&reply, &["name", "email", "role_id"]);
    }
    assert_eq!(user_count(&h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_role_id_one_is_admin_everything_else_customer(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let cases = [
        (json!(1), "ADMIN"),
        (json!("1"), "ADMIN"),
        (json!(2), "CUSTOMER"),
        (json!(99), "CUSTOMER"),
        (json!(-1), "CUSTOMER"),
        (json!("abc"), "CUSTOMER"),
    ];
    for (n, (role_id, role)) in cases.iter().enumerate() {
        let email = format!("rol{n}@tienda.com");
        let reply = new_user(
            &h,
            &admin.token,
            &json!({"name": "Rol", "email": email, "role_id": role_id}),
        )
        .await;
        assert_eq!(reply.status.as_u16(), 200, "{role_id}: {}", reply.text());
        assert_eq!(reply.json()["user"]["role"], json!(role), "{role_id}");
        let id = id_of(&h.pool, &email).await.unwrap();
        assert_eq!(
            text_col(&h.pool, id, "role").await.as_deref(),
            Some(*role),
            "{role_id}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_returns_every_column_but_password(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = new_user(
        &h,
        &admin.token,
        &json!({"name": "  Laura PEREZ ", "email": "laura@tienda.com", "role_id": 2, "phone": "  11 5555 0000 "}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    let user = &body["user"];
    assert_eq!(sorted_keys(user), expected_keys(&USER_KEYS));
    let id = id_of(&h.pool, "laura@tienda.com").await.unwrap();
    assert_eq!(user["id"], json!(id));
    assert_eq!(user["name"], json!("laura perez"));
    assert_eq!(user["phone"], json!("11 5555 0000"));
    assert_eq!(user["role"], json!("CUSTOMER"));
    assert_eq!(user["is_active"], json!(true));
    assert!(is_iso_ms(&user["created_at"]));
    assert!(is_iso_ms(&user["updated_at"]));
    assert_eq!(
        text_col(&h.pool, id, "phone").await.as_deref(),
        Some("11 5555 0000")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_phone_is_optional_and_stringified(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    for (n, (phone, expected)) in [
        (None, None),
        (Some(json!("")), None),
        (Some(json!(1155550000_i64)), Some("1155550000")),
    ]
    .into_iter()
    .enumerate()
    {
        let email = format!("tel{n}@tienda.com");
        let mut body = json!({"name": "T", "email": email, "role_id": 2});
        if let Some(phone) = phone {
            body["phone"] = phone;
        }
        let reply = new_user(&h, &admin.token, &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        let id = id_of(&h.pool, &email).await.unwrap();
        assert_eq!(
            text_col(&h.pool, id, "phone").await.as_deref(),
            expected,
            "{n}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_does_not_validate_email_and_rejects_duplicates(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = new_user(
        &h,
        &admin.token,
        &json!({"name": "A", "email": "sin-formato", "role_id": 2}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let reply = new_user(
        &h,
        &admin.token,
        &json!({"name": "B", "email": "sin-formato", "role_id": 1}),
    )
    .await;
    assert_app_error(
        &reply,
        409,
        "email_already_registered",
        "El correo ya está registrado",
    );
    let reply = new_user(
        &h,
        &admin.token,
        &json!({"name": "B", "email": "jefe@tienda.com", "role_id": 1}),
    )
    .await;
    assert_app_error(
        &reply,
        409,
        "email_already_registered",
        "El correo ya está registrado",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn new_admin_mail_carries_the_temporary_password(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    new_user(
        &h,
        &admin.token,
        &json!({"name": "nuevo admin", "email": "na@tienda.com", "role_id": 1}),
    )
    .await;
    let mail = only_mail(&h);
    assert_eq!(mail.to, vec!["na@tienda.com".to_string()]);
    assert_eq!(mail.subject, "Bienvenido/a a Tienda online");
    assert_eq!(
        mail_text(&mail),
        "Hola Nuevo Admin, bienvenido/a a Tienda online"
    );
    let html = mail_html(&mail);
    let password = html
        .split("Tu contraseña temporal es: ")
        .nth(1)
        .unwrap_or_else(|| panic!("el html no trae la contraseña: {html}"))
        .chars()
        .take(16)
        .collect::<String>();
    assert!(is_generated_shape(&password), "{password}");
    assert!(is_strong(&password), "{password}");
    assert!(html.contains("Nuevo Admin"));
    assert!(!html.contains("{{"));
    let login = h
        .post(
            "/api/admin/login",
            &json!({"email": "na@tienda.com", "password": password}),
        )
        .await;
    assert_eq!(login.status.as_u16(), 200, "{}", login.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn new_customer_mail_has_no_password(pool: PgPool) {
    let h = Harness::new(pool);
    seed_business(&h.pool, "Kuromi Shop", "sage").await;
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    new_user(
        &h,
        &admin.token,
        &json!({"name": "ana lopez", "email": "ana@tienda.com", "role_id": 2}),
    )
    .await;
    let mail = only_mail(&h);
    assert_eq!(mail.subject, "Bienvenido/a a Kuromi Shop");
    assert_eq!(
        mail_text(&mail),
        "Hola Ana Lopez, bienvenido/a a Kuromi Shop"
    );
    let html = mail_html(&mail);
    assert!(
        html.contains("Ana Lopez") && html.contains("Kuromi Shop"),
        "{html}"
    );
    assert!(!html.contains("temporal"), "{html}");
    assert!(!html.contains("{{"), "{html}");
    let id = id_of(&h.pool, "ana@tienda.com").await.unwrap();
    assert!(!password_matches("", &db_hash(&h.pool, id).await));
}

#[sqlx::test(migrations = "./migrations")]
async fn new_user_survives_a_failing_mailer(pool: PgPool) {
    let h = Harness::with_mailer(pool, MemMailer::failing());
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = new_user(
        &h,
        &admin.token,
        &json!({"name": "n", "email": "n@tienda.com", "role_id": 1}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert!(id_of(&h.pool, "n@tienda.com").await.is_some());
}
