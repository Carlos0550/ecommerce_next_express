# Backend (Rust)

API de Cinnamon en Rust (Axum, SQLx, Tokio, reqwest) sobre PostgreSQL. Mismo contrato HTTP que el backend Node anterior.

## Correr

```
cargo run
```

Variables de entorno (se leen de `backend/.env` si existe):

| Variable | Notas |
| --- | --- |
| `DATABASE_URL` | Obligatoria, `postgres://` o `postgresql://` |
| `JWT_SECRET` | Obligatoria |
| `JWT_EXPIRES_IN` | Default `7d` |
| `NODE_ENV` | `production` activa el modo producción |
| `PORT` | Default `3001` |
| `ALLOWED_ORIGINS` | Orígenes CORS separados por coma |
| `TRUST_PROXY` | Cantidad de proxies confiables para `X-Forwarded-For`, default `0` |
| `APP_TZ` | Default `America/Argentina/Buenos_Aires` |
| `BCRYPT_SALT_ROUNDS` | Default `10` |
| `UPLOADS_DIR` | Default `uploads` |
| `TEMP_UPLOADS_DIR` | Imágenes de los borradores de productos; default `<temp del sistema>/cinnamon-uploads`. Se borran los archivos de más de 24 h al arrancar y a las 04:00 |
| `PRODUCT_PURGE_STATE_FILE` | Fecha de la última purga de productos borrados; default `<temp del sistema>/cinnamon-product-purge-lastrun`. Si no existe, la purga corre al arrancar |
| `LOG_LEVEL` | Default `info` en producción y `debug` en desarrollo |
| `REDIS_URL`, `SALES_EMAIL_TO` | Opcionales |
| `RESEND_API_KEY`, `RESEND_FROM`, `STORE_URL`, `ADMINISTRATIVE_PANEL_URL` | Obligatorias en producción |
| `MINIO_ENDPOINT`, `MINIO_PORT`, `MINIO_USE_SSL`, `MINIO_ACCESS_KEY`, `MINIO_SECRET_KEY` | Obligatorias en producción |
| `MINIO_BUCKET` | Default `images` |

Al arrancar se aplican las migraciones de `migrations/`. Si la base ya tiene la tabla `_prisma_migrations`, la `0001_baseline.sql` se marca como aplicada sin ejecutarse.

`cinnamon-api healthcheck` se conecta a `127.0.0.1:PORT` y sale con 0 o 1 (lo usa el HEALTHCHECK de Docker).

En desarrollo, `/docs` y `/docs.json` sirven la documentación OpenAPI.

## Tests

Los tests corren contra PostgreSQL real:

```
docker compose --profile test up -d postgres-test
cargo nextest run
cargo llvm-cov nextest
```

Perfil de CI: `cargo nextest run --profile ci` (genera `junit.xml`).

## Calidad

```
cargo fmt
cargo clippy --all-targets -- -D warnings
```
