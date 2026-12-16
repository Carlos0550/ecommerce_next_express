"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";
import { toast } from "sonner";
import { useCartStore } from "@/stores/cart.store";
import { ShopIcon } from "@/components/shop/shop-icon";
import { playAddToCartSound } from "@/lib/sound";
import type { Product } from "@/lib/types";

export function AddToCart({ product }: { product: Product }) {
  const router = useRouter();
  const add = useCartStore((s) => s.add);
  const inCart = useCartStore(
    (s) => s.items.find((i) => i.product_id === product.id)?.quantity ?? 0,
  );
  const stock = Number(product.stock) || 0;
  const outOfStock = stock <= 0 || product.state === "out_stock";
  const remaining = Math.max(0, stock - inCart);
  const [qty, setQty] = useState(1);
  const [aviso, setAviso] = useState("");
  const canAddMore = !outOfStock && remaining > 0;
  const effectiveQty = Math.max(1, Math.min(qty, remaining));

  const inc = () => {
    if (effectiveQty >= remaining) {
      setAviso(`Máximo disponible: ${remaining}`);
      return;
    }
    setAviso("");
    setQty(effectiveQty + 1);
  };

  const dec = () => {
    setAviso("");
    setQty(Math.max(1, effectiveQty - 1));
  };

  const commit = () => {
    if (!canAddMore) return false;
    add(product, effectiveQty);
    playAddToCartSound();
    setQty(1);
    setAviso("");
    return true;
  };

  return (
    <>
      <div className="fila-cant">
        <div className="cant" role="group" aria-label="Cantidad">
          <button type="button" onClick={dec} disabled={effectiveQty <= 1 || !canAddMore} aria-label="Menos">
            <ShopIcon name="minus" />
          </button>
          <output aria-live="polite">{canAddMore ? effectiveQty : 0}</output>
          <button type="button" onClick={inc} disabled={!canAddMore} aria-label="Más">
            <ShopIcon name="plus" />
          </button>
        </div>
      </div>
      <p className="aviso-max" role="status" aria-live="polite">
        {aviso || (!outOfStock && remaining === 0 ? "Ya agregaste todo el stock disponible." : "")}
      </p>
      <div className="acciones">
        <button
          type="button"
          className="btn linea"
          disabled={!canAddMore}
          onClick={() => {
            if (commit()) toast.success("Agregado al carrito");
          }}
        >
          {outOfStock ? "Sin stock" : "Agregar al carrito"}
        </button>
        <button
          type="button"
          className="btn"
          disabled={!canAddMore}
          onClick={() => {
            if (commit()) router.push("/cart");
          }}
        >
          Comprar ahora
        </button>
      </div>
    </>
  );
}
