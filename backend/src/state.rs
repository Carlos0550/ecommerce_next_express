use std::sync::Arc;

use sqlx::PgPool;

use crate::config::Config;
use crate::mail::Mailer;
use crate::products::drafts::DraftStore;
use crate::storage::Storage;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub storage: Arc<dyn Storage>,
    pub mailer: Arc<dyn Mailer>,
    pub drafts: Arc<DraftStore>,
}

impl AppState {
    pub fn new(
        db: PgPool,
        config: Config,
        storage: Arc<dyn Storage>,
        mailer: Arc<dyn Mailer>,
    ) -> AppState {
        AppState {
            db,
            config: Arc::new(config),
            storage,
            mailer,
            drafts: Arc::new(DraftStore::default()),
        }
    }
}
