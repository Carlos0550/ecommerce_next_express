mod common;

use cinnamon_api::error::AppError;
use cinnamon_api::sales::{ManualProduct, SaleItem, SaveSale, save_sale};
use common::e1::*;
use common::e2::{looks_like_cuid, product};
use common::e4::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn item(id: &str, quantity: i64, options: Option<Value>) -> SaleItem {
    SaleItem {
        product_id: id.to_string(),
        quantity,
        options,
    }
}

fn base(source: &str) -> SaveSale {
    SaveSale {
        payment_method: "EFECTIVO".to_string(),
        source: source.to_string(),
        ..SaveSale::default()
    }
}

fn with_items(source: &str, items: Vec<SaleItem>) -> SaveSale {
    SaveSale {
        items,
        ..base(source)
    }
}

fn manual(rows: Vec<ManualProduct>) -> SaveSale {
    SaveSale {
        loaded_manually: true,
        manual_products: rows,
        ..base("CAJA")
    }
}

fn row(title: &str, quantity: i64, price: f64) -> ManualProduct {
    ManualProduct {
        quantity,
        title: title.to_string(),
        price,
        options: None,
    }
}

fn rendered(error: &AppError) -> Value {
    error.render(None, false)
}

async fn shop(d: &Direct) {
    product(&d.pool, "pa", "100.00", 5).await;
    product(&d.pool, "pb", "50.50", 3).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn items_replace_product_ids_and_carry_quantity_and_options(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let options = json!([{"name": "Talle", "value": "M"}]);
    let mut input = with_items(
        "WEB",
        vec![item("pa", 3, Some(options.clone())), item("pb", 2, None)],
    );
    input.product_ids = vec!["no-existe".to_string()];
    let id = save_sale(&d.state, input).await.unwrap();
    assert!(looks_like_cuid(&json!(id)));
    assert_eq!(stock_of(&d.pool, "pa").await, 2);
    assert_eq!(stock_of(&d.pool, "pb").await, 1);
    let row = sale_row(&d.pool, &id).await.unwrap();
    assert_eq!(row["source"], json!("WEB"));
    assert_eq!(row["total_text"], json!("401.00"));
    assert_json_loose(
        &row["items"],
        &json!([
            {"id": "pa", "title": "Producto pa", "price": 300, "quantity": 3, "options": options},
            {"id": "pb", "title": "Producto pb", "price": 101, "quantity": 2},
        ]),
    );
    assert_eq!(links_of(&d.pool, &id).await, strs(&["pa", "pb"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn skipping_the_stock_decrement_leaves_stock_and_state_alone_even_when_short(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let before = product_snapshot(&d.pool).await;
    let input = SaveSale {
        skip_stock_decrement: true,
        ..with_items("WEB", vec![item("pa", 99, None), item("pb", 1, None)])
    };
    let id = save_sale(&d.state, input).await.unwrap();
    assert_eq!(product_snapshot(&d.pool).await, before);
    let row = sale_row(&d.pool, &id).await.unwrap();
    assert_eq!(row["total_text"], json!("9950.50"));
    assert_json_loose(
        &row["items"],
        &json!([
            {"id": "pa", "title": "Producto pa", "price": 9900, "quantity": 99},
            {"id": "pb", "title": "Producto pb", "price": 50.5, "quantity": 1},
        ]),
    );
    let by_ids = SaveSale {
        skip_stock_decrement: true,
        product_ids: vec!["pa".to_string(), "pa".to_string()],
        ..base("CAJA")
    };
    save_sale(&d.state, by_ids).await.unwrap();
    assert_eq!(product_snapshot(&d.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn item_quantities_below_one_count_as_one(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let input = with_items("CAJA", vec![item("pa", 0, None), item("pb", -5, None)]);
    let id = save_sale(&d.state, input).await.unwrap();
    assert_eq!(stock_of(&d.pool, "pa").await, 4);
    assert_eq!(stock_of(&d.pool, "pb").await, 2);
    let row = sale_row(&d.pool, &id).await.unwrap();
    assert_eq!(row["total_text"], json!("150.50"));
    assert_json_loose(
        &row["items"],
        &json!([
            {"id": "pa", "title": "Producto pa", "price": 100, "quantity": 1},
            {"id": "pb", "title": "Producto pb", "price": 50.5, "quantity": 1},
        ]),
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn repeated_items_of_a_product_are_grouped_for_the_stock(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let input = with_items("CAJA", vec![item("pa", 2, None), item("pa", 3, None)]);
    let id = save_sale(&d.state, input).await.unwrap();
    assert_eq!(stock_of(&d.pool, "pa").await, 0);
    assert_eq!(state_of(&d.pool, "pa").await, "out_stock");
    let row = sale_row(&d.pool, &id).await.unwrap();
    assert_eq!(row["items"].as_array().unwrap().len(), 2);
    assert_eq!(links_of(&d.pool, &id).await, strs(&["pa"]));
    assert_eq!(row["total_text"], json!("500.00"));
}

#[sqlx::test(migrations = "./migrations")]
async fn items_with_too_much_stock_demand_fail_and_roll_back(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let before = product_snapshot(&d.pool).await;
    let input = with_items(
        "CAJA",
        vec![
            item("pb", 1, None),
            item("pa", 2, None),
            item("pa", 4, None),
        ],
    );
    let error = save_sale(&d.state, input).await.unwrap_err();
    let body = rendered(&error);
    assert_eq!(body["error"], json!("conflict"));
    assert_eq!(body["message"], json!("insufficient_stock"));
    assert_eq!(body["details"], json!({"product_id": "pa", "requested": 6}));
    assert_eq!(sale_count(&d.pool).await, 0);
    assert_eq!(product_snapshot(&d.pool).await, before);
    let missing = with_items("CAJA", vec![item("pa", 1, None), item("fantasma", 1, None)]);
    let error = save_sale(&d.state, missing).await.unwrap_err();
    let body = rendered(&error);
    assert_eq!(body["error"], json!("product_not_found"));
    assert_eq!(body["message"], json!("Producto no encontrado: fantasma"));
    assert_eq!(body["details"], json!({"productId": "fantasma"}));
    assert_eq!(product_snapshot(&d.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_items_keep_their_options_when_called_internally(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let options = json!([{"name": "Sabor", "value": "dulce"}]);
    let input = manual(vec![
        ManualProduct {
            options: Some(options.clone()),
            ..row("Alfajor", 2, 10.5)
        },
        row("Cafe", 1, 3.0),
    ]);
    let id = save_sale(&d.state, input).await.unwrap();
    let stored = sale_row(&d.pool, &id).await.unwrap();
    assert_eq!(stored["total_text"], json!("24.00"));
    assert_json_loose(
        &stored["items"],
        &json!([
            {"id": "", "title": "Alfajor", "price": 21, "quantity": 2, "options": options},
            {"id": "", "title": "Cafe", "price": 3, "quantity": 1},
        ]),
    );
    assert_json_loose(
        &stored["manualProducts"],
        &json!([
            {"quantity": 2, "title": "Alfajor", "price": 10.5, "options": options},
            {"quantity": 1, "title": "Cafe", "price": 3},
        ]),
    );
    assert_eq!(stock_of(&d.pool, "pa").await, 5);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sale_date_sets_the_local_day_and_keeps_the_time_of_day(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let cases = [
        ("2024-03-05", "2024-03-05"),
        ("2024-03-05 10:00", "2024-03-05"),
        ("2024-02-31", "2024-03-02"),
        ("2023-02-31", "2023-03-03"),
        ("2024-13-45", "2025-02-14"),
    ];
    for (text, expected) in cases {
        let input = SaveSale {
            sale_date: Some(text.to_string()),
            skip_stock_decrement: true,
            ..with_items("CAJA", vec![item("pb", 1, None)])
        };
        let id = save_sale(&d.state, input).await.unwrap();
        assert_eq!(created_local_date(&d.pool, &id).await, expected, "{text}");
        assert!(created_time_gap_secs(&d.pool, &id).await < 120.0, "{text}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unparseable_sale_date_is_an_internal_error_and_saves_nothing(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let before = product_snapshot(&d.pool).await;
    for text in ["garbage", "2024-1-5", "20240105", ""] {
        let input = SaveSale {
            sale_date: Some(text.to_string()),
            ..with_items("CAJA", vec![item("pb", 1, None)])
        };
        let outcome = save_sale(&d.state, input).await;
        if text.is_empty() {
            outcome.unwrap();
            continue;
        }
        let body = rendered(&outcome.unwrap_err());
        assert_eq!(body["error"], json!("internal_error"), "{text}");
        assert_eq!(body["message"], json!("Invalid time value"), "{text}");
    }
    assert_eq!(sale_count(&d.pool).await, 1);
    assert_ne!(product_snapshot(&d.pool).await, before);
}

const USER_CASES: [(&str, Option<i32>); 18] = [
    ("16", Some(16)),
    (" 16 ", Some(16)),
    ("16.0", Some(16)),
    ("0x10", Some(16)),
    ("0X10", Some(16)),
    ("0o20", Some(16)),
    ("0b10000", Some(16)),
    ("1.6e1", Some(16)),
    ("0xZZ", None),
    ("0x", None),
    ("16abc", None),
    ("16.5", None),
    ("17", None),
    ("-16", None),
    ("0", None),
    ("", None),
    ("Infinity", None),
    ("99999999999", None),
];

async fn user_ids_case(pool: PgPool, cases: &[(&str, Option<i32>)]) {
    let d = direct(pool);
    shop(&d).await;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, name, password, role, is_active, created_at, updated_at)
           VALUES (16, 'diez@tienda.com', 'diez', 'x', 'CUSTOMER', true, now(), now())"#,
    )
    .execute(&d.pool)
    .await
    .unwrap();
    for (text, expected) in cases {
        let input = SaveSale {
            user_id: Some(text.to_string()),
            skip_stock_decrement: true,
            ..with_items("CAJA", vec![item("pb", 0, None)])
        };
        let id = save_sale(&d.state, input).await.unwrap();
        let stored = sale_row(&d.pool, &id).await.unwrap();
        assert_eq!(stored["userId"], json!(expected), "{text:?}");
    }
}

macro_rules! user_id_groups {
    ($($name:ident: $from:expr, $to:expr;)*) => {$(
        #[sqlx::test(migrations = "./migrations")]
        async fn $name(pool: PgPool) {
            user_ids_case(pool, &USER_CASES[$from..$to]).await;
        }
    )*};
}

user_id_groups! {
    user_ids_in_plain_and_padded_decimal_form: 0, 3;
    user_ids_in_hex_octal_binary_and_exponent_form: 3, 8;
    user_ids_that_are_not_valid_numbers: 8, 12;
    user_ids_that_are_valid_numbers_of_missing_users: 12, 18;
}

#[sqlx::test(migrations = "./migrations")]
async fn non_finite_numbers_never_reach_the_database(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let error = save_sale(&d.state, manual(vec![row("X", 1, f64::NAN)]))
        .await
        .unwrap_err();
    assert_eq!(
        rendered(&error)["error"],
        json!("database_validation_error")
    );
    let error = save_sale(&d.state, manual(vec![row("X", 1, f64::INFINITY)]))
        .await
        .unwrap_err();
    assert_eq!(
        rendered(&error)["error"],
        json!("database_validation_error")
    );
    assert_eq!(sale_count(&d.pool).await, 0);
    for tax in [f64::NAN, 0.0, -0.0] {
        let input = SaveSale {
            tax: Some(tax),
            ..manual(vec![row("X", 2, 5.0)])
        };
        let id = save_sale(&d.state, input).await.unwrap();
        let stored = sale_row(&d.pool, &id).await.unwrap();
        assert_eq!(stored["total_text"], json!("10.00"), "{tax}");
        assert_eq!(stored["tax_text"], json!("0.00"), "{tax}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn amounts_that_do_not_fit_the_column_are_a_database_error(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    let rows = [
        row("X", 1, 1e30),
        row("X", 1, 1e11),
        row("X", 4_000_000_000, 4_000_000_000.0),
    ];
    for line in rows {
        let error = save_sale(&d.state, manual(vec![line])).await.unwrap_err();
        let body = rendered(&error);
        assert_eq!(body["error"], json!("database_error"), "{body}");
        assert_eq!(body["message"], json!("Error de base de datos"));
    }
    assert_eq!(sale_count(&d.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_mail_lists_options_and_never_injects_markup_from_titles(pool: PgPool) {
    let d = direct(pool);
    shop(&d).await;
    sqlx::query(
        r#"UPDATE "Products" SET title = '<b>Taza</b> & "grande" {x} it''s' WHERE id = 'pb'"#,
    )
    .execute(&d.pool)
    .await
    .unwrap();
    let options = json!([
        {"name": "Talle", "value": "M"},
        {"name": "Colores", "values": ["rojo", "azul"]},
    ]);
    let input = with_items(
        "CAJA",
        vec![
            item("pa", 3, Some(options)),
            item("pb", 1, Some(json!("x"))),
        ],
    );
    save_sale(&d.state, input).await.unwrap();
    let mail = wait_for_sent(&d.mailer, 1).await.remove(0);
    let html = mail_html(&mail);
    assert!(
        html.contains("Producto pa x3 (Talle: M, Colores: rojo,azul)"),
        "{html}"
    );
    assert!(!html.contains("<b>"), "{html}");
    assert!(!html.contains("{{"), "{html}");
    assert_eq!(
        mail.text.as_deref(),
        Some("Nueva venta realizada - 2 productos - Total: 350.5")
    );
}

const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
];

async fn expected_stamp(pool: &PgPool, zone: &str, id: &str) -> (i32, String) {
    let parts: (i32, i32, i32, i32, i32) = sqlx::query_as(
        r#"SELECT extract(day FROM t)::int, extract(month FROM t)::int,
                  extract(year FROM t)::int, extract(hour FROM t)::int,
                  extract(minute FROM t)::int
           FROM (SELECT created_at AT TIME ZONE $1 AS t FROM "Sales" WHERE id = $2) q"#,
    )
    .bind(zone)
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap();
    let (day, month, year, hour, minute) = parts;
    let twelve = match hour {
        0 => 12,
        1..=12 => hour,
        _ => hour - 12,
    };
    let suffix = if hour < 12 { "a. m." } else { "p. m." };
    let text = format!(
        "{day} {} {year}, {twelve}:{minute:02} {suffix}",
        MONTHS[(month - 1) as usize]
    );
    (hour, text)
}

async fn hours_case(pool: PgPool, offsets: std::ops::RangeInclusive<i32>) {
    product(&pool, "pa", "10.00", 1000).await;
    for offset in offsets {
        let zone = match offset {
            0 => "Etc/GMT".to_string(),
            n if n > 0 => format!("Etc/GMT-{n}"),
            n => format!("Etc/GMT+{}", -n),
        };
        let mut config = dev_config();
        config.app_tz = zone.clone();
        let d = direct_with(config, pool.clone());
        let id = save_sale(&d.state, with_items("CAJA", vec![item("pa", 1, None)]))
            .await
            .unwrap();
        let (_, expected) = expected_stamp(&pool, &zone, &id).await;
        let mail = wait_for_sent(&d.mailer, 1).await.remove(0);
        let html = mail_html(&mail);
        assert!(html.contains(&expected), "{zone}: falta {expected}");
    }
}

macro_rules! hour_groups {
    ($($name:ident: $from:expr, $to:expr;)*) => {$(
        #[sqlx::test(migrations = "./migrations")]
        async fn $name(pool: PgPool) {
            hours_case(pool, $from..=$to).await;
        }
    )*};
}

hour_groups! {
    the_mail_date_in_zones_utc_minus_12_to_minus_9: -12, -9;
    the_mail_date_in_zones_utc_minus_8_to_minus_5: -8, -5;
    the_mail_date_in_zones_utc_minus_4_to_minus_1: -4, -1;
    the_mail_date_in_zones_utc_to_plus_3: 0, 3;
    the_mail_date_in_zones_utc_plus_4_to_plus_7: 4, 7;
    the_mail_date_in_zones_utc_plus_8_to_plus_12: 8, 12;
}

async fn months_case(pool: PgPool, months: std::ops::RangeInclusive<usize>) {
    product(&pool, "pa", "10.00", 1000).await;
    for month in months {
        let d = direct(pool.clone());
        let input = SaveSale {
            sale_date: Some(format!("2025-{month:02}-15")),
            ..with_items("CAJA", vec![item("pa", 1, None)])
        };
        let id = save_sale(&d.state, input).await.unwrap();
        let (_, expected) = expected_stamp(&pool, "America/Argentina/Buenos_Aires", &id).await;
        assert!(expected.starts_with(&format!("15 {} 2025", MONTHS[month - 1])));
        let mail = wait_for_sent(&d.mailer, 1).await.remove(0);
        assert!(
            mail_html(&mail).contains(&expected),
            "{month}: falta {expected}"
        );
    }
}

macro_rules! month_groups {
    ($($name:ident: $from:expr, $to:expr;)*) => {$(
        #[sqlx::test(migrations = "./migrations")]
        async fn $name(pool: PgPool) {
            months_case(pool, $from..=$to).await;
        }
    )*};
}

month_groups! {
    the_mail_names_january_to_march: 1, 3;
    the_mail_names_april_to_june: 4, 6;
    the_mail_names_july_to_september: 7, 9;
    the_mail_names_october_to_december: 10, 12;
}
