mod common;

use std::time::Duration;

use common::e1::*;
use common::e2::product;
use common::e3::*;
use common::e4::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const SAVE: &str = "/api/sales/save";
const SUBJECT: &str = "Nueva venta realizada";
const ACCENTS: [(&str, &str); 4] = [
    ("sage", "#6F8E5A"),
    ("ocean", "#1F87A6"),
    ("midnight", "#6FA4FF"),
    ("sunset", "#E16B3B"),
];

async fn save(w: &World, body: &Value) -> Reply {
    w.send_json("POST", SAVE, body).await
}

async fn shop(w: &World) {
    product(&w.h.pool, "pa", "100.00", 10).await;
    product(&w.h.pool, "pb", "50.00", 10).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sale_mail_goes_to_every_active_admin_with_subject_text_and_themed_html(pool: PgPool) {
    let w = world(pool).await;
    shop(&w).await;
    seed_admin(&w.h.pool, "otra@tienda.com").await;
    seed(&w.h.pool, "baja@tienda.com", "ADMIN", ADMIN_PW, false).await;
    seed_business(&w.h.pool, "Mi Tienda", "sage").await;
    let mut body = sale_body(&["pa", "pa", "pb"]);
    body["user_sale"] = json!({"user_id": w.customer.id.to_string()});
    body["payment_method"] = json!("TARJETA");
    body["source"] = json!("WEB");
    let id = saved_id(&save(&w, &body).await);
    let mails = wait_for_mails(&w.h, 1).await;
    let mail = &mails[0];
    assert_eq!(
        sorted_recipients(mail),
        strs(&["jefe@tienda.com", "otra@tienda.com"])
    );
    assert_eq!(mail.subject, SUBJECT);
    assert_eq!(
        mail.text.as_deref(),
        Some("Nueva venta realizada - 3 productos - Total: 250")
    );
    let html = mail_html(mail);
    assert!(html.contains(&id), "falta el id de la venta: {html}");
    assert!(html.contains("Mi Tienda"), "{html}");
    assert!(html.contains("#6F8E5A"), "paleta activa: {html}");
    assert!(html.contains("Producto pa"), "{html}");
    assert!(html.contains("Producto pb"), "{html}");
    assert!(html.contains(&w.customer.email), "{html}");
    assert!(html.contains("WEB"), "{html}");
    assert!(html.contains("TARJETA"), "{html}");
    assert!(!html.contains("{{"), "{html}");
    assert_eq!(w.h.mailer.sent().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_mail_counts_one_line_per_manual_item_and_uses_the_exact_total(pool: PgPool) {
    let w = world(pool).await;
    let body = manual_body(json!([
        {"quantity": 2, "title": "Alfajor", "price": 150.5},
        {"quantity": 1, "title": "Cafe", "price": 99.99},
    ]));
    let id = saved_id(&save(&w, &body).await);
    let mail = wait_for_mails(&w.h, 1).await.remove(0);
    assert_eq!(
        mail.text.as_deref(),
        Some("Nueva venta realizada - 2 productos - Total: 400.99")
    );
    let html = mail_html(&mail);
    assert!(html.contains(&id), "{html}");
    assert!(html.contains("Alfajor"), "{html}");
    assert!(html.contains("Cafe"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_mail_without_a_business_uses_the_default_name_and_palette(pool: PgPool) {
    let w = world(pool).await;
    shop(&w).await;
    saved_id(&save(&w, &sale_body(&["pa"])).await);
    let mail = wait_for_mails(&w.h, 1).await.remove(0);
    let html = mail_html(&mail);
    assert!(html.contains("Tienda online"), "{html}");
    assert!(html.contains("#C9A4FF"), "{html}");
    assert!(!html.contains("{{"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn each_active_palette_themes_the_sale_mail(pool: PgPool) {
    let w = world(pool).await;
    shop(&w).await;
    for (n, (palette, accent)) in ACCENTS.iter().enumerate() {
        sqlx::query(r#"DELETE FROM "BusinessData""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        let name = format!("Negocio {palette}");
        seed_business(&w.h.pool, &name, palette).await;
        saved_id(&save(&w, &sale_body(&["pa"])).await);
        let mails = wait_for_mails(&w.h, n + 1).await;
        let html = mail_html(mails.last().unwrap());
        assert!(html.contains(accent), "{palette}: falta {accent}");
        assert!(html.contains(&name), "{palette}: falta {name}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_win_over_the_configured_sales_address(pool: PgPool) {
    let mut config = dev_config();
    config.sales_email_to = Some("ventas@tienda.test".to_string());
    let w = world_with(Harness::with_config(config, pool)).await;
    shop(&w).await;
    saved_id(&save(&w, &sale_body(&["pa"])).await);
    let mail = wait_for_mails(&w.h, 1).await.remove(0);
    assert_eq!(mail.to, strs(&["jefe@tienda.com"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn without_admin_emails_the_sales_address_is_used(pool: PgPool) {
    let mut config = dev_config();
    config.sales_email_to = Some("ventas@tienda.test".to_string());
    let h = Harness::with_config(config, pool);
    let admin = seed_admin(&h.pool, "").await;
    product(&h.pool, "pa", "100.00", 10).await;
    let reply = h
        .authed_json("POST", SAVE, &admin.token, &sale_body(&["pa"]))
        .await;
    saved_id(&reply);
    let mail = wait_for_mails(&h, 1).await.remove(0);
    assert_eq!(mail.to, strs(&["ventas@tienda.test"]));
    assert_eq!(mail.subject, SUBJECT);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_admin_emails_or_sales_address_the_sender_address_is_used(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "").await;
    product(&h.pool, "pa", "100.00", 10).await;
    let reply = h
        .authed_json("POST", SAVE, &admin.token, &sale_body(&["pa"]))
        .await;
    saved_id(&reply);
    let mail = wait_for_mails(&h, 1).await.remove(0);
    assert_eq!(mail.to, strs(&["Cinnamon <no-reply@cinnamon.test>"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn without_any_recipient_nothing_is_sent_and_a_warning_is_logged(pool: PgPool) {
    let (logs, _guard) = capture();
    let mut config = dev_config();
    config.resend_from = None;
    config.sales_email_to = None;
    let h = Harness::with_config(config, pool);
    let admin = seed_admin(&h.pool, "").await;
    product(&h.pool, "pa", "100.00", 10).await;
    let reply = h
        .authed_json("POST", SAVE, &admin.token, &sale_body(&["pa"]))
        .await;
    let id = saved_id(&reply);
    wait_for_warn(&logs).await;
    assert!(h.mailer.sent().is_empty());
    assert_eq!(sale_ids(&h.pool).await, vec![id]);
    assert_eq!(stock_of(&h.pool, "pa").await, 9);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_mailer_is_only_logged_and_the_sale_stands(pool: PgPool) {
    let (logs, _guard) = capture();
    let w = world_with(Harness::with_mailer(pool, MemMailer::failing())).await;
    shop(&w).await;
    let id = saved_id(&save(&w, &sale_body(&["pa", "pa"])).await);
    wait_for_log(&logs, "sale_email_send_failed").await;
    assert!(
        logs.raw().contains(&id),
        "el log no trae la venta: {}",
        logs.raw()
    );
    assert_eq!(sale_ids(&w.h.pool).await, vec![id]);
    assert_eq!(stock_of(&w.h.pool, "pa").await, 8);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_mailer_that_never_answers_does_not_delay_the_response(pool: PgPool) {
    let app = hanging_app(pool.clone());
    let admin = seed_admin(&pool, "jefe@tienda.com").await;
    product(&pool, "pa", "100.00", 10).await;
    let rq = authed_json("POST", SAVE, &admin.token, &sale_body(&["pa"]));
    let reply = tokio::time::timeout(Duration::from_secs(3), call(&app, rq))
        .await
        .expect("la respuesta esperó al correo");
    saved_id(&reply);
    assert_eq!(stock_of(&pool, "pa").await, 9);
}

#[sqlx::test(migrations = "./migrations")]
async fn rejected_sales_send_no_mail(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pz", "100.00", 0).await;
    let rejected = [
        sale_body(&["pz"]),
        sale_body(&["ghost"]),
        sale_body(&[]),
        json!({"payment_method": "X"}),
    ];
    for body in rejected {
        let reply = save(&w, &body).await;
        assert!(reply.status.is_client_error(), "{}", reply.text());
    }
    let ok = saved_id(
        &save(
            &w,
            &manual_body(json!([{"quantity": 1, "title": "x", "price": 1}])),
        )
        .await,
    );
    let mails = wait_for_mails(&w.h, 1).await;
    assert_eq!(mails.len(), 1);
    assert!(mail_html(&mails[0]).contains(&ok));
}
