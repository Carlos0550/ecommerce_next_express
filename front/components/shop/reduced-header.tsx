"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useAuthStore, isAdmin } from "@/stores/auth.store";

export function ReducedHeader() {
  const pathname = usePathname();
  const user = useAuthStore((s) => s.user);
  const accountHref = user ? (isAdmin(user) ? "/admin" : "/account") : "/login";

  return (
    <header className="cab cab-reducida">
      <div className="cont">
        <div className="cab-fila">
          <Link href="/" className="marca" aria-label="Cinnamon Make Up y Accesorios">
            <b>Cinnamon</b>
            <small>Make up &amp; accesorios</small>
          </Link>
          <nav className="cab-acc" aria-label="Mi cuenta">
            <Link
              href={accountHref}
              className="caps texto-acc"
              aria-current={pathname === "/account" ? "page" : undefined}
            >
              Mi cuenta
            </Link>
            <Link
              href="/orders"
              className="caps texto-acc"
              aria-current={pathname === "/orders" ? "page" : undefined}
            >
              Mis órdenes
            </Link>
          </nav>
        </div>
      </div>
    </header>
  );
}
