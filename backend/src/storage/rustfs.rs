use std::time::Duration;

use async_trait::async_trait;
use rusty_s3::actions::{CreateBucket, HeadBucket, PutObject};
use rusty_s3::{Bucket, Credentials, Method, S3Action, UrlStyle};
use tokio::sync::OnceCell;

use super::{Storage, StorageError};
use crate::config::Config;

const SIGN_TTL: Duration = Duration::from_secs(60);
const REGION: &str = "us-east-1";
const RECEIPTS_BUCKET: &str = "comprobantes";

pub struct RustfsStorage {
    client: reqwest::Client,
    bucket: Bucket,
    receipts: Bucket,
    credentials: Credentials,
    public_base: String,
    bucket_name: String,
    ready: OnceCell<()>,
    receipts_ready: OnceCell<()>,
}

impl RustfsStorage {
    pub fn new(config: &Config) -> Result<RustfsStorage, StorageError> {
        crate::tls::install_crypto_provider();

        let scheme = if config.rustfs_use_ssl {
            "https"
        } else {
            "http"
        };
        let endpoint: reqwest::Url = format!(
            "{scheme}://{}:{}",
            config.rustfs_endpoint, config.rustfs_port
        )
        .parse()
        .map_err(|e| StorageError::Config(format!("RUSTFS_ENDPOINT: {e}")))?;
        let bucket = Bucket::new(
            endpoint.clone(),
            UrlStyle::Path,
            config.rustfs_bucket.clone(),
            REGION,
        )
        .map_err(|e| StorageError::Config(e.to_string()))?;
        let receipts = Bucket::new(endpoint, UrlStyle::Path, RECEIPTS_BUCKET, REGION)
            .map_err(|e| StorageError::Config(e.to_string()))?;
        let credentials = Credentials::new(
            config.rustfs_access_key.clone(),
            config.rustfs_secret_key.clone(),
        );
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| StorageError::Config(e.to_string()))?;

        Ok(RustfsStorage {
            client,
            bucket,
            receipts,
            credentials,
            public_base: public_base(config),
            bucket_name: config.rustfs_bucket.clone(),
            ready: OnceCell::new(),
            receipts_ready: OnceCell::new(),
        })
    }

    async fn create_if_missing(&self, bucket: &Bucket) -> Result<bool, StorageError> {
        let head_url = HeadBucket::new(bucket, Some(&self.credentials)).sign(SIGN_TTL);
        let head = self
            .client
            .head(head_url)
            .send()
            .await
            .map_err(|e| StorageError::Request(e.to_string()))?;
        if head.status().is_success() {
            return Ok(false);
        }
        if head.status().as_u16() != 404 {
            return Err(StorageError::Status {
                status: head.status().as_u16(),
                body: String::new(),
            });
        }
        let create_url = CreateBucket::new(bucket, &self.credentials).sign(SIGN_TTL);
        let created = self
            .client
            .put(create_url)
            .send()
            .await
            .map_err(|e| StorageError::Request(e.to_string()))?;
        if !created.status().is_success() {
            let status = created.status().as_u16();
            let body = created.text().await.unwrap_or_default();
            return Err(StorageError::Status { status, body });
        }
        Ok(true)
    }

    async fn put_object(
        &self,
        bucket: &Bucket,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), StorageError> {
        let content_type = if content_type.is_empty() {
            "application/octet-stream"
        } else {
            content_type
        };
        let mut action = PutObject::new(bucket, Some(&self.credentials), key);
        action.headers_mut().insert("content-type", content_type);
        let url = action.sign(SIGN_TTL);
        let response = self
            .client
            .put(url)
            .header("content-type", content_type)
            .body(bytes)
            .send()
            .await
            .map_err(|e| StorageError::Request(e.to_string()))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            return Err(StorageError::Status { status, body });
        }
        Ok(())
    }

    async fn ensure_bucket(&self) -> Result<(), StorageError> {
        if !self.create_if_missing(&self.bucket).await? {
            return Ok(());
        }

        let policy = serde_json::json!({
            "Version": "2012-10-17",
            "Statement": [{
                "Effect": "Allow",
                "Principal": "*",
                "Action": ["s3:GetObject"],
                "Resource": [format!("arn:aws:s3:::{}/*", self.bucket_name)],
            }],
        })
        .to_string();
        let policy_url = rusty_s3::signing::sign(
            &jiff::Timestamp::now(),
            Method::Put,
            self.bucket.base_url().clone(),
            self.credentials.key(),
            self.credentials.secret(),
            None,
            self.bucket.region(),
            SIGN_TTL.as_secs(),
            [("policy", "")].into_iter(),
            std::iter::empty(),
        );
        let applied = self
            .client
            .put(policy_url)
            .header("content-type", "application/json")
            .body(policy)
            .send()
            .await
            .map_err(|e| StorageError::Request(e.to_string()))?;
        if !applied.status().is_success() {
            let status = applied.status().as_u16();
            let body = applied.text().await.unwrap_or_default();
            return Err(StorageError::Status { status, body });
        }
        Ok(())
    }
}

fn public_base(config: &Config) -> String {
    if let Some(url) = &config.rustfs_public_url {
        return url.clone();
    }
    let protocol = if config.rustfs_use_ssl {
        "https"
    } else {
        "http"
    };
    let omit_port = (config.rustfs_use_ssl && config.rustfs_port == 443)
        || (!config.rustfs_use_ssl && config.rustfs_port == 80);
    if omit_port {
        format!("{protocol}://{}", config.rustfs_endpoint)
    } else {
        format!(
            "{protocol}://{}:{}",
            config.rustfs_endpoint, config.rustfs_port
        )
    }
}

#[async_trait]
impl Storage for RustfsStorage {
    async fn put(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<String, StorageError> {
        if let Err(error) = self
            .ready
            .get_or_try_init(|| async { self.ensure_bucket().await })
            .await
        {
            tracing::warn!(error = %error, "no se pudo verificar el bucket de almacenamiento");
        }
        self.put_object(&self.bucket, key, bytes, content_type)
            .await?;
        Ok(self.public_url(key))
    }

    async fn delete(&self, key: &str) -> Result<(), StorageError> {
        let url = self
            .bucket
            .delete_object(Some(&self.credentials), key)
            .sign(SIGN_TTL);
        let response = self
            .client
            .delete(url)
            .send()
            .await
            .map_err(|e| StorageError::Request(e.to_string()))?;
        let status = response.status();
        if status.is_success() || status.as_u16() == 404 {
            return Ok(());
        }
        let body = response.text().await.unwrap_or_default();
        Err(StorageError::Status {
            status: status.as_u16(),
            body,
        })
    }

    fn public_url(&self, key: &str) -> String {
        format!("{}/{}/{}", self.public_base, self.bucket_name, key)
    }

    fn public_base(&self) -> String {
        self.public_base.clone()
    }

    fn bucket(&self) -> String {
        self.bucket_name.clone()
    }

    fn key_from_url(&self, url: &str) -> Option<String> {
        let prefix = format!("{}/{}/", self.public_base, self.bucket_name);
        let rest = url.strip_prefix(&prefix)?;
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        if rest.is_empty() {
            None
        } else {
            Some(rest.to_string())
        }
    }

    async fn put_receipt(
        &self,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), StorageError> {
        if let Err(error) = self
            .receipts_ready
            .get_or_try_init(|| async { self.create_if_missing(&self.receipts).await.map(|_| ()) })
            .await
        {
            tracing::warn!(error = %error, "no se pudo verificar el bucket de comprobantes");
        }
        self.put_object(&self.receipts, key, bytes, content_type)
            .await
    }

    async fn signed_url(&self, key: &str, expires_in: Duration) -> Result<String, StorageError> {
        let url = self
            .receipts
            .get_object(Some(&self.credentials), key)
            .sign(expires_in);
        Ok(url.to_string())
    }
}
