"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useCartStore } from "@/stores/cart.store";
import { ShopIcon, type ShopIconName } from "@/components/shop/shop-icon";

const ITEMS: { href: string; label: string; icon: ShopIconName }[] = [
  { href: "/", label: "Inicio", icon: "home" },
  { href: "/categoria", label: "Catálogo", icon: "grid" },
  { href: "/cart", label: "Carrito", icon: "bag" },
  { href: "/orders", label: "Órdenes", icon: "orders" },
  { href: "/account", label: "Cuenta", icon: "user" },
];

export function ShopBottomBar() {
  const pathname = usePathname();
  const count = useCartStore((s) => s.items.reduce((n, i) => (i.unavailable ? n : n + i.quantity), 0));

  const isActive = (href: string) => {
    if (href === "/") return pathname === "/";
    if (href === "/categoria") return pathname.startsWith("/categoria") || pathname.startsWith("/producto");
    if (href === "/cart") return pathname === "/cart" || pathname === "/checkout";
    return pathname.startsWith(href);
  };

  return (
    <nav className="nav-m" aria-label="Navegación móvil">
      {ITEMS.map((i) => (
        <Link key={i.href} href={i.href} aria-current={isActive(i.href) ? "page" : undefined}>
          <ShopIcon name={i.icon} />
          <span>{i.label}</span>
          {i.icon === "bag" && (
            <span className="cnt" suppressHydrationWarning>
              {count}
            </span>
          )}
        </Link>
      ))}
    </nav>
  );
}
