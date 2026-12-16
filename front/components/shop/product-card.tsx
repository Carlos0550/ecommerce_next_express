"use client";

import Image from "next/image";
import Link from "next/link";
import { storageUrl } from "@/lib/api";
import { formatARS } from "@/lib/utils";
import { useCartStore } from "@/stores/cart.store";
import { playAddToCartSound } from "@/lib/sound";
import type { Product } from "@/lib/types";

export function ProductCard({ product }: { product: Product }) {
  const img = product.images?.[0]?.url;
  const href = `/producto/${product.slug ?? product.id}`;
  const add = useCartStore((s) => s.add);
  const inCart = useCartStore(
    (s) => s.items.find((i) => i.product_id === product.id)?.quantity ?? 0,
  );
  const stock = Number(product.stock) || 0;
  const outOfStock = stock <= 0 || product.state === "out_stock";
  const reachedMax = !outOfStock && inCart >= stock;

  const handleAdd = () => {
    if (outOfStock || reachedMax) return;
    add(product, 1);
    playAddToCartSound();
  };

  return (
    <article className="tarj">
      <div className={`tarj-img${img ? "" : " sin-foto"}`} data-nombre={img ? undefined : product.title}>
        <Link href={href} tabIndex={-1} aria-hidden="true">
          {img && (
            <Image
              src={storageUrl(img)}
              alt={product.title}
              fill
              sizes="(max-width: 700px) 50vw, (max-width: 1100px) 33vw, 300px"
            />
          )}
        </Link>
        {outOfStock && <span className="etiqueta">Sin stock</span>}
      </div>
      <div className="tarj-cat">{product.category?.title}</div>
      <Link className="tarj-nom" href={href} title={product.title}>
        {product.title}
      </Link>
      <div className="tarj-prec">{formatARS(Number(product.price))}</div>
      <button
        type="button"
        className="btn linea"
        onClick={handleAdd}
        disabled={outOfStock}
        aria-disabled={reachedMax || undefined}
      >
        Agregar al carrito
      </button>
      <p className="aviso-max" role="status" aria-live="polite">
        {reachedMax ? `Máximo disponible: ${stock}` : ""}
      </p>
    </article>
  );
}
