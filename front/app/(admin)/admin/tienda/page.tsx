"use client";

import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { AdminShell } from "@/components/admin/admin-shell";
import { LoadError } from "@/components/admin/load-error";
import { STORE_ADMIN_KEY, TiendaEditor } from "@/components/admin/tienda/tienda-editor";
import { normalizeStore } from "@/lib/shop/store-config";

export default function AdminTiendaPage() {
  const storeQ = useQuery({
    queryKey: STORE_ADMIN_KEY,
    queryFn: async () => {
      const { data } = await api.get<{ store: unknown }>("/store/admin");
      const store = normalizeStore(data.store);
      if (!store) throw new Error("invalid_response");
      return store;
    },
  });

  return (
    <AdminShell title="Tienda" subtitle="Paleta, anuncio, inicio y entregas de la tienda online">
      {!storeQ.data && storeQ.isPending ? (
        <div className="rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-10 text-center text-sm text-[var(--color-text-dim)]">
          Cargando…
        </div>
      ) : !storeQ.data ? (
        <LoadError message="No pudimos cargar la configuración de la tienda." onRetry={() => storeQ.refetch()} />
      ) : (
        <TiendaEditor saved={storeQ.data} />
      )}
    </AdminShell>
  );
}
