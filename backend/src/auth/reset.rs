use sqlx::Row;

use super::password;
use crate::error::AppError;
use crate::mail::Email;
use crate::state::AppState;

const RESET_TTL_MINUTES: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Realm {
    Admin,
    Shop,
}

impl Realm {
    pub fn role(self) -> &'static str {
        match self {
            Realm::Admin => "ADMIN",
            Realm::Shop => "CUSTOMER",
        }
    }

    fn account(self) -> &'static str {
        match self {
            Realm::Admin => "admin",
            Realm::Shop => "cliente",
        }
    }

    fn base_url(self, state: &AppState) -> Option<String> {
        let url = match self {
            Realm::Admin => state.config.administrative_panel_url.as_deref(),
            Realm::Shop => state.config.store_url.as_deref(),
        };
        url.map(|u| u.trim_end_matches('/').to_string())
            .filter(|u| !u.is_empty())
    }
}

pub async fn request(state: &AppState, realm: Realm, email: &str) -> Result<(), AppError> {
    let user: Option<(i32, String)> = sqlx::query_as(
        r#"SELECT id, email FROM "User"
           WHERE email = $1 AND role = $2::"UserRole" AND is_active
           LIMIT 1"#,
    )
    .bind(email)
    .bind(realm.role())
    .fetch_optional(&state.db)
    .await?;
    let Some((user_id, user_email)) = user else {
        return Ok(());
    };
    let Some(base) = realm.base_url(state) else {
        tracing::warn!(userId = user_id, "password_reset_without_base_url");
        return Ok(());
    };

    let token = password::random_token();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"UPDATE "PasswordResetToken" SET "usedAt" = timezone('utc', now())
           WHERE "userId" = $1 AND "usedAt" IS NULL"#,
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        r#"INSERT INTO "PasswordResetToken" (id, "userId", "tokenHash", "expiresAt")
           VALUES ($1, $2, $3, timezone('utc', now()) + make_interval(mins => $4))"#,
    )
    .bind(cuid::cuid1())
    .bind(user_id)
    .bind(password::sha256_hex(&token))
    .bind(RESET_TTL_MINUTES)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let link = format!("{base}/recuperar?token={token}&cuenta={}", realm.account());
    let email = Email {
        to: vec![user_email],
        subject: "Recuperación de contraseña".to_string(),
        text: Some(format!(
            "Para elegir una contraseña nueva entrá a {link}. El link vence en 5 minutos y sirve una sola vez. Si no pediste el cambio, ignorá este mensaje."
        )),
        html: None,
        from: None,
    };
    if let Err(error) = state.mailer.send(email).await {
        tracing::warn!(userId = user_id, error = %error, "password_reset_email_failed");
    }
    Ok(())
}

pub async fn confirm(
    state: &AppState,
    realm: Realm,
    token: &str,
    new_password: &str,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let claimed = sqlx::query(
        r#"UPDATE "PasswordResetToken" t SET "usedAt" = timezone('utc', now())
           FROM "User" u
           WHERE t."tokenHash" = $1
             AND t."usedAt" IS NULL
             AND t."expiresAt" > timezone('utc', now())
             AND u.id = t."userId"
             AND u.is_active
             AND u.role = $2::"UserRole"
           RETURNING t."userId""#,
    )
    .bind(password::sha256_hex(token))
    .bind(realm.role())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = claimed else {
        return Err(AppError::invalid_reset_token());
    };
    let user_id: i32 = row.try_get("userId")?;

    let hashed = password::hash(new_password, state.config.bcrypt_salt_rounds).await?;
    sqlx::query(r#"UPDATE "User" SET password = $1, updated_at = now() WHERE id = $2"#)
        .bind(hashed)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
