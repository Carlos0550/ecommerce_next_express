mod common;

use common::e1::*;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const ACCOUNTS: &str = "/api/bank-accounts";
const INVALID: &str = "Completá banco, titular y número en cada cuenta";

fn account(bank: &str) -> Value {
    json!({
        "bank_name": bank,
        "account_holder": "Titular de Prueba",
        "account_number": "000-111",
        "alias": "alias.de.prueba",
        "cbu": "0000000000000000000000",
    })
}

async fn put(w: &World, accounts: Value) -> Reply {
    w.send_json("PUT", ACCOUNTS, &json!({ "accounts": accounts }))
        .await
}

async fn saved(w: &World, accounts: Value) -> Vec<Value> {
    let reply = put(w, accounts).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(w.anonymous(ACCOUNTS).await.json(), body);
    body["accounts"].as_array().unwrap().clone()
}

fn banks(accounts: &[Value]) -> Vec<&str> {
    accounts
        .iter()
        .map(|a| a["bank_name"].as_str().unwrap())
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_shop_without_accounts_answers_an_empty_list(pool: PgPool) {
    let w = world(pool).await;
    for path in [ACCOUNTS, "/api/bank-accounts/"] {
        let reply = w.anonymous(path).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        assert_eq!(reply.json(), json!({"accounts": []}));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_saved_account_is_public_with_only_its_own_fields(pool: PgPool) {
    let w = world(pool).await;
    let accounts = saved(&w, json!([with(account("Banco A"), "extra", json!("x"))])).await;
    assert_eq!(accounts.len(), 1);
    assert!(!accounts[0]["id"].as_str().unwrap().is_empty());
    assert_eq!(without(accounts[0].clone(), "id"), account("Banco A"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_keeps_the_order_it_was_sent_in_and_replaces_the_previous_one(pool: PgPool) {
    let w = world(pool).await;
    let first = saved(
        &w,
        json!([account("Zeta"), account("Alfa"), account("Medio")]),
    )
    .await;
    assert_eq!(banks(&first), vec!["Zeta", "Alfa", "Medio"]);
    let second = saved(&w, json!([account("Medio"), account("Zeta")])).await;
    assert_eq!(banks(&second), vec!["Medio", "Zeta"]);
    assert_eq!(account_rows(&w.h.pool).await.len(), 2);
    assert!(saved(&w, json!([])).await.is_empty());
    assert!(account_rows(&w.h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn texts_are_trimmed_and_an_empty_alias_or_cbu_is_null(pool: PgPool) {
    let w = world(pool).await;
    let mut sent = account("  Banco A ");
    sent["account_holder"] = json!(" Titular de Prueba\n");
    sent["account_number"] = json!(" 000-111 ");
    for (raw, expected) in [
        (json!(""), Value::Null),
        (json!("   "), Value::Null),
        (Value::Null, Value::Null),
        (json!(" valor "), json!("valor")),
    ] {
        sent["alias"] = raw.clone();
        sent["cbu"] = raw.clone();
        let accounts = saved(&w, json!([sent])).await;
        let mut wanted = account("Banco A");
        wanted["alias"] = expected.clone();
        wanted["cbu"] = expected;
        assert_eq!(without(accounts[0].clone(), "id"), wanted, "{raw}");
    }
    let bare = without(without(account("Banco A"), "alias"), "cbu");
    let accounts = saved(&w, json!([bare])).await;
    assert_eq!(accounts[0]["alias"], Value::Null);
    assert_eq!(accounts[0]["cbu"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn one_invalid_account_rejects_the_whole_list_and_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    saved(&w, json!([account("Original")])).await;
    let before = account_rows(&w.h.pool).await;
    let mut invalid: Vec<Value> = vec![Value::Null, json!("texto"), json!(5), json!([])];
    for field in ["bank_name", "account_holder", "account_number"] {
        invalid.push(without(account("Banco B"), field));
        for value in [json!(""), json!("  "), Value::Null, json!(5)] {
            invalid.push(with(account("Banco B"), field, value));
        }
    }
    for field in ["alias", "cbu"] {
        for value in [json!(5), json!(true), json!(["a"])] {
            invalid.push(with(account("Banco B"), field, value));
        }
    }
    for bad in invalid {
        let reply = put(&w, json!([account("Banco A"), bad.clone()])).await;
        assert_app_error(&reply, 400, "invalid_bank_accounts", INVALID);
        assert_eq!(account_rows(&w.h.pool).await, before, "{bad}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_body_without_a_list_is_rejected_and_never_empties_the_accounts(pool: PgPool) {
    let w = world(pool).await;
    saved(&w, json!([account("Original")])).await;
    let before = account_rows(&w.h.pool).await;
    for raw in [Value::Null, json!("x"), json!({"0": {}}), json!(0)] {
        let reply = put(&w, raw).await;
        assert_app_error(&reply, 400, "invalid_bank_accounts", INVALID);
    }
    let without_key = w.send_json("PUT", ACCOUNTS, &json!({})).await;
    assert_app_error(&without_key, 400, "invalid_bank_accounts", INVALID);
    let without_body = w.h.authed("PUT", ACCOUNTS, &w.admin.token).await;
    assert_app_error(&without_body, 400, "invalid_bank_accounts", INVALID);
    assert_eq!(account_rows(&w.h.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_active_admin_changes_the_accounts(pool: PgPool) {
    let w = world(pool).await;
    let body = json!({"accounts": [account("Banco A")]});
    let anonymous = w.h.send(json_rq("PUT", ACCOUNTS, &body)).await;
    assert_auth_error(&anonymous, 401, "missing_bearer_token");
    let customer =
        w.h.authed_json("PUT", ACCOUNTS, &w.customer.token, &body)
            .await;
    assert_auth_error(&customer, 403, "forbidden");
    set_active(&w.h.pool, w.admin.id, false).await;
    let inactive = w.send_json("PUT", ACCOUNTS, &body).await;
    assert_auth_error(&inactive, 403, "account_inactive");
    assert!(account_rows(&w.h.pool).await.is_empty());
}
