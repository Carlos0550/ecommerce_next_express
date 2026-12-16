import { api } from "@/lib/api";
import type { Category, Product } from "@/lib/types";
import type { ProductsData } from "@/lib/shop/store-config";

function withImages(list: unknown): Product[] {
  if (!Array.isArray(list)) return [];
  return (list as Product[]).map((p) => {
    const raw = p.images as unknown;
    if (Array.isArray(raw)) {
      return {
        ...p,
        images: raw.map((im, i) => (typeof im === "string" ? { id: i, url: im } : im)),
      } as Product;
    }
    return p;
  });
}

export async function fetchSectionProductsClient(data: ProductsData): Promise<Product[]> {
  if (data.mode === "best_sellers") {
    const res = await api.get<{ products?: unknown }>("/products/public/best-sellers", {
      params: { limit: data.count },
    });
    return withImages(res.data?.products);
  }
  if (data.mode === "manual") {
    if (data.product_ids.length === 0) return [];
    const res = await api.get<{ products?: unknown }>("/products/public/selection", {
      params: { ids: data.product_ids.join(",") },
    });
    return withImages(res.data?.products);
  }
  const res = await api.get<{ data?: { products?: unknown }; products?: unknown }>("/products/public", {
    params: { limit: data.count },
  });
  return withImages(res.data?.data?.products ?? res.data?.products);
}

export async function fetchCategoriesClient(): Promise<Category[]> {
  const res = await api.get<{ data?: unknown; categories?: unknown }>("/products/public/categories");
  const list = res.data?.data ?? res.data?.categories ?? [];
  return Array.isArray(list) ? (list as Category[]) : [];
}

export async function fetchSelectionClient(ids: (number | string)[]): Promise<Product[]> {
  const found: Product[] = [];
  for (let i = 0; i < ids.length; i += 8) {
    const res = await api.get<{ products?: unknown }>("/products/public/selection", {
      params: { ids: ids.slice(i, i + 8).join(",") },
    });
    if (!Array.isArray(res.data?.products)) throw new Error("selection_unavailable");
    found.push(...withImages(res.data.products));
  }
  return found;
}
