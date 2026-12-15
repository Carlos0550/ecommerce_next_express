use super::input::{is_email_valid, normalize_name};
use super::password;
use crate::config::Config;
use crate::error::AppError;
use crate::state::AppState;

struct LocalAdmin<'a> {
    email: &'a str,
    password: &'a str,
    name: &'a str,
}

fn from_config(config: &Config) -> Result<LocalAdmin<'_>, &'static str> {
    let (Some(email), Some(password), Some(name)) = (
        config.local_admin_email.as_deref(),
        config.local_admin_password.as_deref(),
        config.local_admin_name.as_deref(),
    ) else {
        return Err("faltan LOCAL_ADMIN_EMAIL, LOCAL_ADMIN_PASSWORD o LOCAL_ADMIN_NAME");
    };
    if !is_email_valid(email) {
        return Err("LOCAL_ADMIN_EMAIL no es un email válido");
    }
    if !password::is_strong(password) {
        return Err(
            "LOCAL_ADMIN_PASSWORD necesita al menos 6 caracteres, una minúscula, una mayúscula y un número",
        );
    }
    Ok(LocalAdmin {
        email,
        password,
        name,
    })
}

pub async fn ensure(state: &AppState) -> Result<(), AppError> {
    if state.config.is_production {
        return Ok(());
    }
    let has_admin: bool =
        sqlx::query_scalar(r#"SELECT EXISTS (SELECT 1 FROM "User" WHERE role = 'ADMIN')"#)
            .fetch_one(&state.db)
            .await?;
    if has_admin {
        return Ok(());
    }
    let admin = match from_config(&state.config) {
        Ok(admin) => admin,
        Err(reason) => {
            tracing::warn!("no hay ningún admin y no se creó el local: {reason}");
            return Ok(());
        }
    };
    let hashed = password::hash(admin.password, state.config.bcrypt_salt_rounds).await?;
    let created: bool = sqlx::query_scalar(
        r#"INSERT INTO "User" (email, password, name, role, is_active, updated_at)
           VALUES ($1, $2, $3, 'ADMIN', true, now())
           ON CONFLICT (email) DO UPDATE
           SET role = 'ADMIN', is_active = true, updated_at = now()
           RETURNING xmax = 0"#,
    )
    .bind(admin.email)
    .bind(&hashed)
    .bind(normalize_name(admin.name))
    .fetch_one(&state.db)
    .await?;
    if created {
        tracing::info!("admin local creado con LOCAL_ADMIN_EMAIL");
    } else {
        tracing::info!(
            "el usuario de LOCAL_ADMIN_EMAIL ya existía: ahora es admin y conserva su contraseña"
        );
    }
    Ok(())
}
