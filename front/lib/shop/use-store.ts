"use client";

import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { normalizeStore, type Store } from "@/lib/shop/store-config";

export const STORE_KEY = ["shop", "store"];

export async function fetchStoreClient(): Promise<Store> {
  const { data } = await api.get<{ store?: Store }>("/store");
  const store = normalizeStore(data?.store);
  if (!store) throw new Error("store_unavailable");
  return store;
}

export function useStoreQuery() {
  return useQuery({ queryKey: STORE_KEY, queryFn: fetchStoreClient, staleTime: 30_000 });
}
