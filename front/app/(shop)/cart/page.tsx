"use client";

import Image from "next/image";
import Link from "next/link";
import { useCartStore } from "@/stores/cart.store";
import { ShopIcon } from "@/components/shop/shop-icon";
import { StoreClosed } from "@/components/shop/store-closed";
import { storageUrl } from "@/lib/api";
import { freeShippingGap } from "@/lib/shop/store-config";
import { useStoreQuery } from "@/lib/shop/use-store";
import { CART_CHANGED_NOTICE, useCartSync } from "@/lib/shop/use-cart-sync";
import { formatARS } from "@/lib/utils";

export default function CartPage() {
  const items = useCartStore((s) => s.items);
  const setQty = useCartStore((s) => s.setQty);
  const remove = useCartStore((s) => s.remove);
  const storeQ = useStoreQuery();
  const { changed } = useCartSync();

  const available = items.filter((i) => !i.unavailable);
  const subtotal = available.reduce((n, i) => n + i.price * i.quantity, 0);
  const count = available.reduce((n, i) => n + i.quantity, 0);
  const gap = freeShippingGap(storeQ.data?.delivery_options ?? [], subtotal);

  if (storeQ.data?.visible === false) return <StoreClosed />;

  if (items.length === 0) {
    return (
      <div className="cont">
        <div className="pg-t">
          <h1>Tu carrito</h1>
        </div>
        <div className="vacio">
          <h2>Tu carrito está vacío</h2>
          <p>Sumá productos desde el catálogo y volvé para terminar la compra.</p>
          <Link className="btn" href="/">
            Ver productos
          </Link>
        </div>
      </div>
    );
  }

  return (
    <div className="cont">
      <div className="pg-t">
        <h1>Tu carrito</h1>
        <p>
          {count} {count === 1 ? "producto" : "productos"}
        </p>
      </div>
      {changed && (
        <p className="res-falta" role="status" style={{ marginBottom: 20 }}>
          {CART_CHANGED_NOTICE}
        </p>
      )}
      <div className="carrito">
        <div>
          {items.map((item) => {
            const atMax = typeof item.stock === "number" && item.quantity >= item.stock;
            return (
              <div className="ci" key={item.product_id}>
                <Link
                  className={`ci-img${item.image ? "" : " sin-foto"}`}
                  href={`/producto/${item.product_id}`}
                  data-nombre={item.image ? undefined : item.title}
                  aria-label={`Ver ${item.title}`}
                >
                  {item.image && (
                    <Image src={storageUrl(item.image)} alt="" fill sizes="96px" />
                  )}
                </Link>
                <div>
                  <h3>{item.title}</h3>
                  {item.unavailable ? (
                    <p className="aviso-max" role="status">
                      Ya no está disponible
                    </p>
                  ) : (
                    <div className="un">{formatARS(item.price)} c/u</div>
                  )}
                  <div className="ci-ctl">
                    {!item.unavailable && (
                    <div className="cant" role="group" aria-label={`Cantidad de ${item.title}`}>
                      <button
                        type="button"
                        aria-label="Menos"
                        disabled={item.quantity <= 1}
                        onClick={() => setQty(item.product_id, Math.max(1, item.quantity - 1))}
                      >
                        <ShopIcon name="minus" />
                      </button>
                      <output aria-live="polite">{item.quantity}</output>
                      <button
                        type="button"
                        aria-label="Más"
                        disabled={atMax}
                        onClick={() => setQty(item.product_id, item.quantity + 1)}
                      >
                        <ShopIcon name="plus" />
                      </button>
                    </div>
                    )}
                    <button
                      type="button"
                      className="quitar"
                      aria-label={`Quitar ${item.title}`}
                      onClick={() => remove(item.product_id)}
                    >
                      Quitar
                    </button>
                  </div>
                  {atMax && !item.unavailable && (
                    <p className="aviso-max" role="status">
                      Máximo disponible: {item.stock}
                    </p>
                  )}
                </div>
                <div className="ci-tot">{item.unavailable ? "" : formatARS(item.price * item.quantity)}</div>
              </div>
            );
          })}
        </div>
        <aside className="resumen" aria-label="Resumen">
          <h2>Resumen</h2>
          <div className="res-f">
            <span>Subtotal</span>
            <span>{formatARS(subtotal)}</span>
          </div>
          <p className="res-nota">Entrega: la elegís en el siguiente paso</p>
          {gap && (
            <p className="res-falta">
              Te faltan {formatARS(gap.missing)} para el envío gratis con «{gap.name}»
            </p>
          )}
          {available.length === 0 ? (
            <span className="btn bloque" aria-disabled="true">
              Finalizar compra
            </span>
          ) : (
            <Link className="btn bloque" href="/checkout">
              Finalizar compra
            </Link>
          )}
          <Link className="btn linea bloque" href="/categoria">
            Seguir comprando
          </Link>
        </aside>
      </div>
    </div>
  );
}
