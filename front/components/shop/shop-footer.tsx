import Image from "next/image";
import Link from "next/link";
import { STORE } from "@/lib/shop/store";
import type { Category } from "@/lib/types";
import type { DeliveryOption } from "@/lib/shop/store-config";

const MAX_CATEGORIES = 8;

export function ShopFooter({
  categories,
  deliveryOptions,
}: {
  categories: Category[];
  deliveryOptions: DeliveryOption[];
}) {
  const entregas = deliveryOptions.filter((o) => o.active !== false);

  return (
    <footer className="pie">
      <div className="cont">
        <div className="pie-g">
          <div>
            <Image
              className="pie-logo"
              src={STORE.logo}
              width={132}
              height={132}
              alt="Cinnamon Make Up y Accesorios"
            />
          </div>
          <div>
            <h4>Categorías</h4>
            <ul>
              <li>
                <Link href="/categoria">Todo el catálogo</Link>
              </li>
              {categories.slice(0, MAX_CATEGORIES).map((c) => (
                <li key={c.id}>
                  <Link href={`/categoria/${c.slug ?? c.id}`}>{c.title}</Link>
                </li>
              ))}
            </ul>
          </div>
          <div>
            <h4>Ayuda</h4>
            <ul>
              <li>
                <Link href="/faq">Preguntas frecuentes</Link>
              </li>
              <li>
                <Link href="/account">Mi cuenta</Link>
              </li>
              <li>
                <Link href="/orders">Mis órdenes</Link>
              </li>
            </ul>
          </div>
          <div>
            <h4>Entregas</h4>
            <ul>
              {entregas.length > 0 ? (
                entregas.map((o) => (
                  <li className="txt" key={o.id}>
                    {o.name}
                  </li>
                ))
              ) : (
                <li className="txt">Entrega a coordinar</li>
              )}
            </ul>
          </div>
        </div>
        <div className="pie-fin">
          © {new Date().getFullYear()} {STORE.name} · {STORE.city}, Misiones, Argentina
        </div>
      </div>
    </footer>
  );
}
