import { cache } from "react";
import { connection } from "next/server";
import type { Category, Product, FAQ } from "@/lib/types";
import type { Store } from "@/lib/shop/store-config";

const SSR_API_URL =
  process.env.INTERNAL_API_URL || process.env.NEXT_PUBLIC_API_URL || "http://backend:3000/api";
const STORE_TIMEOUT_MS = 5000;

function normalizeProduct<T extends { images?: unknown }>(p: T): T {
  const raw = (p as any)?.images;
  if (Array.isArray(raw)) {
    (p as any).images = raw.map((im: any, i: number) =>
      typeof im === "string" ? { id: `${i}`, url: im } : im,
    );
  }
  return p;
}

async function getJson<T>(path: string): Promise<T | null> {
  try {
    const res = await fetch(`${SSR_API_URL}${path}`, {
      next: { revalidate: 60 },
    });
    if (!res.ok) return null;
    return (await res.json()) as T;
  } catch {
    return null;
  }
}

export const fetchStore = cache(async (): Promise<Store | null> => {
  await connection();
  try {
    const res = await fetch(`${SSR_API_URL}/store`, {
      cache: "no-store",
      signal: AbortSignal.timeout(STORE_TIMEOUT_MS),
    });
    if (!res.ok) return null;
    const data = (await res.json()) as { store?: Store | null };
    return data?.store ?? null;
  } catch {
    return null;
  }
});

export async function fetchBestSellers(limit: number): Promise<Product[]> {
  const data = await getJson<{ products?: Product[] }>(
    `/products/public/best-sellers?limit=${limit}`,
  );
  return Array.isArray(data?.products) ? data.products.map(normalizeProduct) : [];
}

export async function fetchSelection(ids: string[]): Promise<Product[]> {
  if (ids.length === 0) return [];
  const data = await getJson<{ products?: Product[] }>(
    `/products/public/selection?ids=${encodeURIComponent(ids.join(",")).replace(/%2C/g, ",")}`,
  );
  return Array.isArray(data?.products) ? data.products.map(normalizeProduct) : [];
}

export async function loadHomeProducts(store: Store): Promise<Record<string, Product[]>> {
  const entries = await Promise.all(
    store.sections
      .filter((s) => s.type === "products" && !s.hidden)
      .map(async (s) => {
        if (s.type !== "products") return [s.id, []] as const;
        const { mode, count, product_ids } = s.data;
        const list =
          mode === "best_sellers"
            ? await fetchBestSellers(count)
            : mode === "manual"
              ? await fetchSelection(product_ids)
              : await fetchPublicProducts({ limit: count });
        return [s.id, list] as const;
      }),
  );
  return Object.fromEntries(entries);
}

export async function fetchPublicCategories(): Promise<Category[]> {
  const data = await getJson<any>("/products/public/categories");
  const list = data?.data ?? data?.categories ?? [];
  return Array.isArray(list) ? (list as Category[]) : [];
}

export async function fetchPublicProducts(params?: {
  categoryId?: number | string;
  title?: string;
  limit?: number;
  page?: number;
}): Promise<Product[]> {
  const qs = new URLSearchParams();
  if (params?.categoryId) qs.set("categoryId", String(params.categoryId));
  if (params?.title) qs.set("title", params.title);
  if (params?.page) qs.set("page", String(params.page));
  qs.set("limit", String(params?.limit ?? 48));
  const data = await getJson<any>(`/products/public?${qs}`);
  const list =
    data?.data?.products ??
    data?.products ??
    (Array.isArray(data?.data) ? data.data : null) ??
    [];
  return Array.isArray(list) ? (list as Product[]).map(normalizeProduct) : [];
}

export async function fetchPublicProductsPage(params?: {
  categoryId?: number | string;
  title?: string;
  limit?: number;
  page?: number;
}): Promise<{ products: Product[]; hasNextPage: boolean; page: number; totalPages: number }> {
  const qs = new URLSearchParams();
  if (params?.categoryId) qs.set("categoryId", String(params.categoryId));
  if (params?.title) qs.set("title", params.title);
  qs.set("page", String(params?.page ?? 1));
  qs.set("limit", String(params?.limit ?? 24));
  const data = await getJson<any>(`/products/public?${qs}`);
  const list = data?.data?.products ?? data?.products ?? [];
  const pag = data?.data?.pagination ?? data?.pagination ?? {};
  const products = Array.isArray(list) ? (list as Product[]).map(normalizeProduct) : [];
  return {
    products,
    hasNextPage: Boolean(pag.hasNextPage),
    page: Number(pag.page) || params?.page || 1,
    totalPages: Number(pag.totalPages) || 1,
  };
}

export async function fetchPublicProduct(id: string | number): Promise<Product | null> {
  const data = await getJson<any>(`/products/public/${id}`);
  if (!data || data.ok === false) return null;
  const product = (data.data?.product ?? data.product ?? data.data ?? data) as Product;
  return normalizeProduct(product);
}

export async function fetchFaqs(): Promise<FAQ[]> {
  const data = await getJson<any>("/faq");
  const list = data?.items ?? data?.faqs ?? data?.data ?? [];
  return Array.isArray(list) ? (list as FAQ[]) : [];
}
