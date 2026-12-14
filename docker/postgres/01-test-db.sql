-- Base aparte para la suite de tests del backend (cargo nextest).
-- Solo corre cuando el volumen de Postgres se crea por primera vez.
CREATE DATABASE cinnamon_test OWNER cinnamon;
