# Cinnamon - Docker + Makefile

Stack de desarrollo con **Backend (Rust: Axum + SQLx)** y **Frontend (Next.js)**. PostgreSQL y MinIO no se levantan acá: el backend usa los que diga `backend/.env`.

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

**No hay `.env` raíz obligatorio**: cada app tiene el suyo (`backend/.env` y `front/.env`) y el compose los lee con `env_file`. Las variables del backend están en `backend/README.md`. Los puertos y URLs públicas usan los defaults de `docker-compose.yml`; para sobrescribir alguno, creá un `.env` opcional en la raíz (Compose lo lee solo si existe).

| Servicio  | URL                   |
|-----------|-----------------------|
| Frontend  | http://localhost:3001 |
| Backend   | http://localhost:3000 |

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

El backend se testea contra un PostgreSQL 18 propio, que solo se levanta con el perfil `test` (puerto `127.0.0.1:5440`, sin fsync y en memoria):

```bash
docker compose --profile test up -d --wait postgres-test
cd backend && DATABASE_URL=postgres://cinnamon:cinnamon@127.0.0.1:5440/cinnamon cargo nextest run
```

El frontend usa Vitest: `cd front && npm test`. La suite completa corre en GitHub Actions (`.github/workflows/hd-tests.yml`) en cada PR a `dev` y `main`.

## Estructura

```
.
├── Makefile
├── docker-compose.yml
├── NORTHFLANK.md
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

- `backend_uploads` — uploads locales
- `backend_logs` — logs rotados
- `backend_target`, `backend_cargo` — caché de compilación de Rust

Para destruir todos los volúmenes: `make clean-all`.
