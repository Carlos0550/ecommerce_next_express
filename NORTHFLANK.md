# Despliegue en Northflank

Un proyecto con **2 servicios** y **2 addons**:

| Pieza | Tipo | Desde |
|---|---|---|
| `cinnamon-backend` | Servicio (build desde Git) | `backend/Dockerfile`, contexto `backend/` |
| `cinnamon-front` | Servicio (build desde Git) | `front/Dockerfile`, contexto `front/` |
| PostgreSQL 18 | Addon | — |
| RustFS | Almacenamiento S3, con acceso público y TLS | — |

No hace falta Redis.

La mudanza de datos desde el servidor actual no está en esta guía.

## 1. Addons

1. **PostgreSQL**, versión 18. Su URI de conexión va a `DATABASE_URL` del backend: vinculá el addon a un *secret group* del backend o copiá la URI (las claves exactas las muestra el addon en *Connection details*).
2. **RustFS** (almacenamiento S3), con el puerto S3 **público y con TLS**. Anotá el host público, el usuario y la clave. El bucket no hace falta crearlo: el backend lo crea al arrancar y le pone lectura anónima, para que las imágenes se vean por URL directa.

## 2. Servicio `cinnamon-backend`

- Build: `backend/Dockerfile`, contexto `backend/`.
- Puerto: `3000`, HTTP, público (el front y los navegadores lo llaman).
- Health check: HTTP `GET /api/health` en el puerto 3000, o el `HEALTHCHECK` de la imagen (`/app/cinnamon-api healthcheck`).
- Las migraciones de `backend/migrations/` se aplican solas al arrancar.

Variables:

| Variable | Valor |
|---|---|
| `NODE_ENV` | `production` |
| `PORT` | `3000` |
| `DATABASE_URL` | URI del addon PostgreSQL |
| `JWT_SECRET` | Secreto largo y aleatorio |
| `ALLOWED_ORIGINS` | URL pública del front, p. ej. `https://tienda.example.com` |
| `TRUST_PROXY` | `1` (Northflank pone un proxy delante; con `0` el rate limit vería a todos con la IP del proxy) |
| `STORE_URL` | URL pública del front (los links de reseteo de clientes van a `<STORE_URL>/recuperar`) |
| `ADMINISTRATIVE_PANEL_URL` | URL pública del front también: el panel vive en `/admin` del mismo front |
| `RESEND_API_KEY`, `RESEND_FROM` | Cuenta de Resend para los mails |
| `SALES_EMAIL_TO` | Opcional: a quién avisar de cada venta |
| `RUSTFS_ENDPOINT` | Host público de RustFS, sin `https://` |
| `RUSTFS_PORT` | `443` |
| `RUSTFS_USE_SSL` | `true` |
| `RUSTFS_ACCESS_KEY`, `RUSTFS_SECRET_KEY` | Credenciales de RustFS (nada de `rustfsadmin`) |
| `RUSTFS_BUCKET` | `images` (o el que prefieras) |
| `APP_TZ` | `America/Argentina/Buenos_Aires` |

Las URLs de las imágenes se arman con `https://<RUSTFS_ENDPOINT>/<RUSTFS_BUCKET>/...`: por eso el endpoint tiene que ser el público.

`PRODUCT_PURGE_STATE_FILE` guarda cuándo corrió la purga de productos borrados (los de más de 30 días). Sin volumen vive en `/tmp` y se pierde en cada deploy, así que la purga corre al arrancar cada vez: es inofensivo. Si preferís que corra solo cada 30 días, montá un volumen (por ejemplo en `/data`) y poné `PRODUCT_PURGE_STATE_FILE=/data/purge-lastrun`. Un volumen limita el servicio a una instancia.

Las imágenes de los borradores de productos (`TEMP_UPLOADS_DIR`) también viven en `/tmp`: si el contenedor se reinicia, los borradores se pierden, como antes.

## 3. Servicio `cinnamon-front`

- Build: `front/Dockerfile`, contexto `front/`.
- Puerto: `3001`, HTTP, público.
- Health check: TCP al puerto 3001, o el `HEALTHCHECK` de la imagen.

**Build arguments** (Next los congela en el build: si cambian, hay que volver a buildear):

| Argumento | Valor |
|---|---|
| `NEXT_PUBLIC_API_URL` | URL pública del backend + `/api`, p. ej. `https://api.example.com/api` |
| `NEXT_PUBLIC_SITE_URL` | URL pública del front |
| `NEXT_PUBLIC_STORAGE_URL` | Opcional. Sin valor usa `<NEXT_PUBLIC_API_URL>/storage` |
| `IMAGES_REMOTE_HOSTS` | Host público de RustFS (separá con comas si hay más de uno). Sin esto, `next/image` rechaza las imágenes del bucket |

**Variables de runtime**:

| Variable | Valor |
|---|---|
| `INTERNAL_API_URL` | Opcional. URL del backend por la red privada del proyecto, p. ej. `http://cinnamon-backend:3000/api`, para que el render del servidor no salga a internet. Sin valor usa `NEXT_PUBLIC_API_URL` |

## 4. Dominios

Asigná un dominio a cada servicio (o usá los que da Northflank) y completá con ellos `ALLOWED_ORIGINS`, `STORE_URL` y `ADMINISTRATIVE_PANEL_URL` del backend, y `NEXT_PUBLIC_API_URL` y `NEXT_PUBLIC_SITE_URL` del front. Si cambia el dominio del front, rebuildeá el front y reiniciá el backend.

## 5. Comprobación

1. `GET https://<backend>/api/health` responde 200.
2. El front abre la home y el catálogo (vacío si la base es nueva).
3. Entrá a `/admin/login`, cargá un producto con imagen y verificá que la imagen se vea en la tienda.
4. Pedí un reseteo de contraseña y verificá que el link del mail abra `/recuperar?token=...&cuenta=...` del front.
