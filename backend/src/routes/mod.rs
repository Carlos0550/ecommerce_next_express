pub mod auth;
pub mod bank_accounts;
pub mod banner;
pub mod cart;
pub mod cuentas_corrientes;
pub mod docs;
pub mod egresos;
pub mod faq;
pub mod health;
pub mod orders;
pub mod products;
pub mod profile;
pub mod sales;
pub mod storage;
pub mod users;

use axum::Router;

use crate::state::AppState;

pub fn router(production: bool) -> Router<AppState> {
    let mut router = Router::new()
        .merge(health::router())
        .merge(storage::router())
        .merge(auth::router())
        .merge(users::router())
        .merge(profile::router())
        .merge(faq::router())
        .merge(cart::router())
        .merge(banner::router())
        .merge(bank_accounts::router())
        .merge(egresos::router())
        .merge(sales::router())
        .merge(orders::router())
        .merge(cuentas_corrientes::router())
        .merge(products::router());
    if !production {
        router = router.merge(docs::router());
    }
    router
}
