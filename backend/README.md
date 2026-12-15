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
| `LOCAL_ADMIN_EMAIL`, `LOCAL_ADMIN_PASSWORD`, `LOCAL_ADMIN_NAME` | Opcionales, solo fuera de producción. Si al arrancar no hay ningún admin, se crea uno con estos datos; si el email ya es de un cliente, pasa a admin y conserva su contraseña |
| `RUSTFS_ENDPOINT`, `RUSTFS_PORT`, `RUSTFS_USE_SSL`, `RUSTFS_ACCESS_KEY`, `RUSTFS_SECRET_KEY` | Obligatorias en producción |
| `RUSTFS_BUCKET` | Default `images` |
| `RUSTFS_PUBLIC_URL` | Opcional. Base de las URLs públicas de los objetos (`http://localhost:9000`) cuando difiere del endpoint por el que el backend llega al storage, como en Docker. Sin esto se arma con `RUSTFS_ENDPOINT`/`RUSTFS_PORT` |

Al arrancar se aplican las migraciones de `migrations/`. Si la base ya tiene la tabla `_prisma_migrations`, la `0001_baseline.sql` se marca como aplicada sin ejecutarse.

`cinnamon-api healthcheck` se conecta a `127.0.0.1:PORT` y sale con 0 o 1 (lo usa el HEALTHCHECK de Docker).

En desarrollo, `/docs` y `/docs.json` sirven la documentación OpenAPI.

## Tests

Los tests corren contra PostgreSQL real:

```
docker compose up -d --wait postgres
cargo nextest run
cargo llvm-cov nextest
```

Perfil de CI: `cargo nextest run --profile ci` (genera `junit.xml`).

## Calidad

```
cargo fmt
cargo clippy --all-targets -- -D warnings
```
