"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useCartStore } from "@/stores/cart.store";
import { fetchSelectionClient } from "@/lib/shop/client-products";

export const CART_CHANGED_NOTICE =
  "Actualizamos tu carrito: cambió el precio o la disponibilidad de algunos productos.";

export function useCartSync() {
  const [changed, setChanged] = useState(false);
  const running = useRef(false);

  const sync = useCallback(async () => {
    const ids = useCartStore.getState().items.map((i) => i.product_id);
    if (ids.length === 0 || running.current) return false;
    running.current = true;
    try {
      const products = await fetchSelectionClient(ids);
      const did = useCartStore.getState().syncProducts(products, ids);
      if (did) setChanged(true);
      return did;
    } catch {
      return false;
    } finally {
      running.current = false;
    }
  }, []);

  useEffect(() => {
    void sync();
  }, [sync]);

  return { changed, sync };
}
