mod common;

use common::e1::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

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
