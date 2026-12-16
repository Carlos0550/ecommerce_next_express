"use client";

import { Suspense, useEffect, useRef, useState } from "react";
import { Announcement } from "@/components/shop/announcement";
import { HomeView } from "@/components/shop/home/home-view";
import { ShopFooter } from "@/components/shop/shop-footer";
import { ShopHeader } from "@/components/shop/shop-header";
import { ShopScope } from "@/components/shop/shop-scope";
import { StoreClosed } from "@/components/shop/store-closed";
import { fetchCategoriesClient, fetchSectionProductsClient } from "@/lib/shop/client-products";
import { normalizeStore, type Store } from "@/lib/shop/store-config";
import type { Category, Product } from "@/lib/types";

function blockNavigation(e: React.SyntheticEvent) {
  const target = e.target as HTMLElement | null;
  if (target?.closest("a, button, form")) {
    e.preventDefault();
    e.stopPropagation();
  }
}

export default function VistaPreviaPage() {
  const [store, setStore] = useState<Store | null>(null);
  const [categories, setCategories] = useState<Category[]>([]);
  const [products, setProducts] = useState<Record<string, Product[]>>({});
  const cache = useRef(new Map<string, Product[]>());

  useEffect(() => {
    const onMessage = (e: MessageEvent) => {
      if (e.origin !== window.location.origin) return;
      const data = e.data as { type?: unknown; store?: unknown } | null;
      if (!data || typeof data !== "object" || data.type !== "cinnamon:vista-previa") return;
      const next = normalizeStore(data.store);
      if (next) setStore(next);
    };
    window.addEventListener("message", onMessage);
    window.parent.postMessage({ type: "cinnamon:vista-previa-lista" }, window.location.origin);
    fetchCategoriesClient()
      .then(setCategories)
      .catch(() => undefined);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  useEffect(() => {
    if (!store) return;
    let alive = true;
    for (const section of store.sections) {
      if (section.type !== "products" || section.hidden) continue;
      const key = `${section.id}|${JSON.stringify(section.data)}`;
      const cached = cache.current.get(key);
      if (cached) {
        setProducts((prev) => (prev[section.id] === cached ? prev : { ...prev, [section.id]: cached }));
        continue;
      }
      fetchSectionProductsClient(section.data)
        .then((list) => {
          cache.current.set(key, list);
          if (alive) setProducts((prev) => ({ ...prev, [section.id]: list }));
        })
        .catch(() => undefined);
    }
    return () => {
      alive = false;
    };
  }, [store]);

  if (!store) return null;

  return (
    <ShopScope palette={store.palette}>
      <div onClickCapture={blockNavigation} onSubmitCapture={blockNavigation}>
        {store.visible === false ? (
          <main id="main">
            <StoreClosed />
          </main>
        ) : (
          <>
            <Announcement announcement={store.announcement} />
            <Suspense fallback={null}>
              <ShopHeader categories={categories} estatica />
            </Suspense>
            <main id="main">
              <HomeView store={store} categories={categories} products={products} />
            </main>
            <ShopFooter categories={categories} deliveryOptions={store.delivery_options} />
          </>
        )}
      </div>
    </ShopScope>
  );
}
