mod rustfs;

use std::time::Duration;

use async_trait::async_trait;

pub use rustfs::RustfsStorage;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("configuración de almacenamiento inválida: {0}")]
    Config(String),
    #[error("error de red con el almacenamiento: {0}")]
    Request(String),
    #[error("el almacenamiento respondió {status}: {body}")]
    Status { status: u16, body: String },
}

#[async_trait]
pub trait Storage: Send + Sync {
    async fn put(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<String, StorageError>;

    async fn delete(&self, key: &str) -> Result<(), StorageError>;

    fn public_url(&self, key: &str) -> String;

    fn public_base(&self) -> String;

    fn bucket(&self) -> String;

    fn key_from_url(&self, url: &str) -> Option<String>;

    async fn put_receipt(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), StorageError>;

    async fn signed_url(&self, key: &str, expires_in: Duration) -> Result<String, StorageError>;
}
