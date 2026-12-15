# Cinnamon - Docker + Makefile

Stack de desarrollo completo con un solo comando: **Frontend (Next.js)**, **Backend (Rust: Axum + SQLx)**, **PostgreSQL 18**, **Redis** y **RustFS** (almacenamiento S3). Sin perfiles ni `.env` previos.

## Requisitos

- Docker >= 24
- Docker Compose v2
- make

## Quick start

```bash
make up                     # levanta dev con hot reload
make logs                   # ver logs
make down                   # detener
```

**No hace falta ningún `.env`**: el compose trae la configuración de desarrollo (Postgres, Redis y RustFS apuntan a los contenedores). `backend/.env` y `front/.env` son opcionales y se leen si existen, por ejemplo para `RESEND_API_KEY`; lo que el compose define explícitamente (base, Redis, storage) tiene prioridad. Las variables del backend están en `backend/README.md`. Para cambiar puertos o credenciales, un `.env` opcional en la raíz (`BACKEND_PORT`, `FRONTEND_PORT`, `POSTGRES_PORT`, `REDIS_PORT`, `RUSTFS_API_PORT`, `RUSTFS_CONSOLE_PORT`, `RUSTFS_ACCESS_KEY`, `RUSTFS_SECRET_KEY`, `JWT_SECRET`).

**Admin local**: para que el backend cree el primer admin al levantar el stack, completá `backend/.env` (git lo ignora):

```
LOCAL_ADMIN_EMAIL=
LOCAL_ADMIN_PASSWORD=
LOCAL_ADMIN_NAME=
```

Solo actúa si no hay ningún admin, y nunca en producción. La contraseña necesita al menos 6 caracteres, una minúscula, una mayúscula y un número; si tiene `$` o `#`, va entre comillas simples. Si falta algo, el stack levanta igual y el motivo queda en `make logs`. Si cambiás `backend/.env` con el stack levantado, volvé a correr `make up`.

| Servicio         | URL / conexión                                         |
|------------------|--------------------------------------------------------|
| Frontend         | http://localhost:3001                                  |
| Backend          | http://localhost:3000                                  |
| RustFS (S3)      | http://localhost:9000                                  |
| RustFS consola   | http://localhost:9001 (`rustfsadmin` / `rustfsadmin`)  |
| PostgreSQL       | `postgres://cinnamon:cinnamon@localhost:5440/cinnamon` |
| Redis            | `redis://localhost:6379`                               |

El backend crea el bucket `images` (lectura pública) en la primera subida. Las URLs de las imágenes salen como `http://localhost:9000/images/...` (`RUSTFS_PUBLIC_URL`), porque el navegador no resuelve el host interno `rustfs`.

## Comandos

| Comando          | Acción                                              |
|------------------|-----------------------------------------------------|
| `make up`        | Levanta el stack de **desarrollo** (hot reload)     |
| `make up-build`  | Reconstruye imágenes y levanta en dev               |
| `make down`      | Detiene y elimina contenedores (conserva volúmenes) |
| `make stop`      | Solo detiene servicios                              |
| `make restart`   | Reinicia todos los servicios                        |
| `make logs`      | Logs en vivo de todos los servicios                 |
| `make clean`     | Limpia contenedores y red (conserva volúmenes)      |
| `make clean-all` | ⚠️ Limpia TODO: contenedores, imágenes y volúmenes  |

## Desarrollo

- Backend: `backend/Dockerfile.dev` con **cargo-watch**: recompila y reinicia al cambiar `src/`, `migrations/` o `templates/`, que se montan en el contenedor. Si cambiás `Cargo.toml` o `Cargo.lock`, reiniciá el servicio (`make restart`).
- Frontend: `front/Dockerfile.dev` con el **dev server de Next.js**: sincroniza `app/`, `components/`, `lib/`, `stores/`, `public/` y la configuración, con polling para detectar cambios.

## Producción

Las imágenes de producción salen de `backend/Dockerfile` (binario `cinnamon-api` sobre Debian slim, healthcheck con `cinnamon-api healthcheck`) y `front/Dockerfile` (Next standalone). Cómo se despliegan está en `NORTHFLANK.md`.

## Migraciones

Son de **SQLx** y viven en `backend/migrations/`. Se aplican **solas al arrancar el backend**. Si la base viene del backend Node (tiene `_prisma_migrations`), la `0001_baseline.sql` se marca como aplicada sin ejecutarse, porque el esquema ya está.

Para crear una nueva, agregá `backend/migrations/NNNN_descripcion.sql` con el número siguiente.

## Tests

El backend se testea contra la base `cinnamon_test` del mismo contenedor de Postgres, que se crea sola la primera vez que se inicializa el volumen (`docker/postgres/01-test-db.sql`). Con el stack arriba (`make up`):

```bash
cd backend && cargo nextest run     # usa postgres://cinnamon:cinnamon@127.0.0.1:5440/cinnamon_test (backend/.cargo/config.toml)
```

Si el volumen de Postgres ya existía antes de este cambio, creá la base una vez con `docker compose exec postgres psql -U cinnamon -c "CREATE DATABASE cinnamon_test"`.

El frontend usa Vitest: `cd front && npm test`. La suite completa corre en GitHub Actions (`.github/workflows/hd-tests.yml`) en cada PR a `dev` y `main`.

## Estructura

```
.
├── Makefile
├── docker-compose.yml
├── NORTHFLANK.md
├── docker/postgres/       # init de Postgres (base de tests)
├── backend/
│   ├── .env               # variables del backend
│   ├── Dockerfile         # producción (multi-stage)
│   ├── Dockerfile.dev     # desarrollo (cargo-watch)
│   ├── migrations/        # SQLx
│   └── templates/         # mails
└── front/
    ├── .env               # variables del frontend
    ├── Dockerfile         # producción (standalone)
    └── Dockerfile.dev     # desarrollo (hot reload)
```

## Volúmenes nombrados

- `postgres_data`, `redis_data` — datos de Postgres y Redis
- `rustfs_data` — objetos de RustFS
- `backend_uploads` — uploads locales
- `backend_logs` — logs rotados
- `backend_target`, `backend_cargo` — caché de compilación de Rust

Para destruir todos los volúmenes: `make clean-all`.
