pub mod docs;
pub mod health;
pub mod storage;

use axum::Router;

use crate::state::AppState;

pub fn router(production: bool) -> Router<AppState> {
    let mut router = Router::new()
        .merge(health::router())
        .merge(storage::router());
    if !production {
        router = router.merge(docs::router());
    }
    router
}
