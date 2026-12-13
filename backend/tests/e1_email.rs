mod common;

use common::e1::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

const PALETTES: [(&str, &str, &str, &str, &str, &str); 8] = [
    (
        "kuromi", "#0B0A0D", "#141118", "#F4EEFB", "#A99BBE", "#C9A4FF",
    ),
    (
        "mono", "#FAFAFA", "#FFFFFF", "#0B0A0D", "#5C5862", "#0B0A0D",
    ),
    (
        "blush", "#FDF7F5", "#FFFFFF", "#2A1A1F", "#7A5A63", "#D16B86",
    ),
    (
        "sage", "#F7F8F4", "#FFFFFF", "#1F2A1A", "#5C6E54", "#6F8E5A",
    ),
    (
        "ocean", "#F4F8FA", "#FFFFFF", "#0F2A33", "#4E6A75", "#1F87A6",
    ),
    (
        "sunset", "#FFF7F0", "#FFFFFF", "#2A1810", "#6B4F40", "#E16B3B",
    ),
    (
        "midnight", "#07090F", "#0F1422", "#EEF3FF", "#94A6C9", "#6FA4FF",
    ),
    (
        "argentina",
        "#E8F1F9",
        "#FFFFFF",
        "#0F2A45",
        "#4A6680",
        "#3A7CB8",
    ),
];

const EMAILS: &[(&str, bool)] = &[
    ("a@b.co", true),
    ("user.name+tag@sub.example.com", true),
    ("\"quoted local\"@example.com", true),
    ("\"a\\\"b\"@example.com", true),
    ("ñandú@example.com", true),
    ("a@xn--bcher-kva.example", true),
    ("a@b.xn--p1ai", true),
    ("x@mañana.com", true),
    ("a@例え.jp", true),
    ("\"ñ\"@b.com", true),
    ("\"a\u{1}\"@b.com", true),
    ("\"a\"@b.com", true),
    ("a@b.c", false),
    ("a@b.123", false),
    ("a@-b.com", false),
    ("a@b-.com", false),
    ("a@b..com", false),
    ("a@b_c.com", false),
    ("a b@c.com", false),
    (".a@b.com", false),
    ("a.@b.com", false),
    ("a..b@c.com", false),
    ("\"unterminated@b.com", false),
    ("a@", false),
    ("@b.com", false),
    ("a@b.com ", false),
    ("a@b.c o m", false),
    ("\"a\\\"@b.com", false),
    ("a@b.com.", false),
    ("a@.com", false),
    ("a@b", false),
    ("a@b.x1", false),
    ("a@b.co1", false),
    ("a@b.éé", true),
    ("a@\u{ff22}.com", false),
    ("\"\\\u{7f}\"@b.com", true),
    ("\"a b\"@b.com", true),
    ("\"a\u{9}b\"@b.com", true),
    ("a@1.2.3.4", false),
    ("a@[1.2.3.4]", false),
    ("a@b.xn", true),
    ("a@b.xn--", false),
    ("a@b.XN--P1AI", true),
    ("a@b.é", false),
    ("a@b..", false),
    ("\"\\\"@b.com", false),
    ("\"@\"@b.com", true),
    ("a@b@c.com", false),
    ("a\"b@c.com", false),
    (" a@b.com", false),
    ("a@x.yy", true),
    ("\"\u{a0}\"@b.com", true),
    ("a\u{a0}@b.com", false),
];

fn from_ip(n: usize, rq: Rq) -> Rq {
    rq.ip(&format!("10.4.{}.{}", n / 200, n % 200 + 1))
}

#[sqlx::test(migrations = "./migrations")]
async fn every_palette_themes_the_welcome_mail(pool: PgPool) {
    let h = Harness::new(pool);
    for (n, (name, bg, bg_elev, text, text_dim, accent)) in PALETTES.iter().enumerate() {
        sqlx::query(r#"DELETE FROM "BusinessData""#)
            .execute(&h.pool)
            .await
            .unwrap();
        seed_business(&h.pool, "Mi Tienda", name).await;
        let email = format!("paleta{n}@tienda.com");
        let body = json!({"email": email, "name": "paleta", "password": "Clave123"});
        let reply = h
            .send(from_ip(n, json_rq("POST", "/api/shop/register", &body)))
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{name}: {}", reply.text());
        let html = mail_html(h.mailer.sent().last().unwrap());
        for color in [bg, bg_elev, text, text_dim, accent] {
            assert!(html.contains(color), "{name}: falta {color}");
        }
        assert!(!html.contains("{{"), "{name}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn api_login_email_format_matches_validator_js(pool: PgPool) {
    let h = Harness::new(pool);
    let mut cases: Vec<(String, bool)> = EMAILS.iter().map(|(e, v)| (e.to_string(), *v)).collect();
    cases.push((format!("a@{}.com", "x".repeat(63)), true));
    cases.push((format!("a@{}.com", "x".repeat(64)), false));
    cases.push((format!("{}@b.com", "a".repeat(64)), true));
    cases.push((format!("{}@b.com", "a".repeat(65)), false));
    cases.push((format!("a@{}.com", "x.".repeat(130)), false));
    for (n, (email, valid)) in cases.iter().enumerate() {
        let body = json!({"email": email, "password": "Clave123"});
        let reply = h
            .send(from_ip(n, json_rq("POST", "/api/login", &body)))
            .await;
        if *valid {
            assert_invalid_credentials(&reply);
        } else {
            assert_app_error(&reply, 400, "invalid_email", "Email inválido");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn array_bodies_behave_like_empty_objects(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h.post("/api/shop/login", &json!([1, 2])).await;
    assert_invalid_credentials(&reply);
    let reply = h.post("/api/shop/register", &json!([])).await;
    assert_missing_fields(&reply, &["email", "name", "password"]);
    let reply = h
        .post("/api/shop/password/reset", &json!([{"email": "a@a.com"}]))
        .await;
    assert_missing_fields(&reply, &["email"]);
}
