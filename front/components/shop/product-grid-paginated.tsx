"use client";

import { useState } from "react";
import { ProductCard } from "@/components/shop/product-card";
import { API_URL } from "@/lib/api";
import type { Product } from "@/lib/types";

type Props = {
  initialProducts: Product[];
  initialHasMore: boolean;
  limit?: number;
  categoryId?: string | number;
  title?: string;
};

function normalizeImages<T extends { images?: unknown }>(p: T): T {
  const raw = (p as any)?.images;
  if (Array.isArray(raw)) {
    (p as any).images = raw.map((im: any, i: number) =>
      typeof im === "string" ? { id: `${i}`, url: im } : im,
    );
  }
  return p;
}

export function ProductGridPaginated({
  initialProducts,
  initialHasMore,
  limit = 24,
  categoryId,
  title,
}: Props) {
  const [products, setProducts] = useState<Product[]>(initialProducts);
  const [page, setPage] = useState(1);
  const [hasMore, setHasMore] = useState(initialHasMore);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function loadMore() {
    if (loading || !hasMore) return;
    setLoading(true);
    setError(null);
    try {
      const nextPage = page + 1;
      const qs = new URLSearchParams();
      qs.set("page", String(nextPage));
      qs.set("limit", String(limit));
      if (categoryId) qs.set("categoryId", String(categoryId));
      if (title) qs.set("title", title);
      const res = await fetch(`${API_URL}/products/public?${qs.toString()}`);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = await res.json();
      const list: Product[] = data?.data?.products ?? data?.products ?? [];
      const pag = data?.data?.pagination ?? data?.pagination ?? {};
      setProducts((prev) => [...prev, ...list.map(normalizeImages)]);
      setPage(nextPage);
      setHasMore(Boolean(pag.hasNextPage));
    } catch {
      setError("No pudimos cargar más productos. Reintentá.");
    } finally {
      setLoading(false);
    }
  }

  return (
    <>
      <div className="grilla-prod">
        {products.map((p) => (
          <ProductCard key={p.id} product={p} />
        ))}
      </div>
      {(hasMore || error) && (
        <div className="mas">
          {error && <p className="res-nota">{error}</p>}
          {hasMore && (
            <button type="button" className="btn linea" onClick={loadMore} disabled={loading}>
              {loading ? "Cargando…" : "Ver más"}
            </button>
          )}
        </div>
      )}
    </>
  );
}
