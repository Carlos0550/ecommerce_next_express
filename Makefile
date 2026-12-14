.PHONY: help up up-build down stop restart logs clean clean-all

COMPOSE := docker compose

help: ## Mostrar esta ayuda
	@echo "Cinnamon - comandos disponibles:"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'
	@echo ""

up: ## Levantar TODO: front, back, Postgres, Redis y RustFS (hot reload)
	@echo "🚀 Levantando stack de desarrollo..."
	$(COMPOSE) up -d --wait
	@echo ""
	@echo "✅ Stack levantado. URLs:"
	@echo "   Frontend:        http://localhost:3001"
	@echo "   Backend:         http://localhost:3000"
	@echo "   RustFS (S3):     http://localhost:9000"
	@echo "   RustFS consola:  http://localhost:9001  (rustfsadmin / rustfsadmin)"
	@echo "   Postgres:        postgres://cinnamon:cinnamon@localhost:5440/cinnamon"
	@echo "   Redis:           redis://localhost:6379"
	@echo ""
	@echo "   Ejecuta 'make logs' para ver los logs en vivo"

up-build: ## Levantar TODO reconstruyendo imágenes
	@echo "🔨 Levantando stack (rebuild)..."
	$(COMPOSE) up -d --build --wait

down: ## Detener el stack (conserva volúmenes)
	@echo "🛑 Deteniendo stack..."
	$(COMPOSE) down

stop: ## Detener servicios sin removerlos
	$(COMPOSE) stop

restart: ## Reiniciar todos los servicios
	$(COMPOSE) restart

logs: ## Ver logs de todos los servicios
	$(COMPOSE) logs -f --tail=100

clean: ## Detener y remover contenedores y red (conserva volúmenes)
	@echo "🧹 Limpiando contenedores y red..."
	$(COMPOSE) down --remove-orphans
	@echo "✅ Contenedores y red eliminados (volúmenes conservados)"

clean-all: ## ⚠️  Limpiar TODO: contenedores, redes, imágenes y volúmenes
	@echo "⚠️  Esto eliminará también los volúmenes (Postgres, Redis, RustFS, uploads, logs y caché de compilación del backend)."
	@echo "   Presiona Ctrl-C para abortar en 5s..."
	@sleep 5
	@echo "🧹 Limpiando todo..."
	$(COMPOSE) down --remove-orphans --volumes
	docker rmi -f $(shell docker images -q --filter "reference=*cinnamon*" 2>/dev/null) 2>/dev/null || true
	@echo "✅ Limpieza completa"
