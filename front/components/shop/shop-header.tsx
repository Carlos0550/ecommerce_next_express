"use client";

import Link from "next/link";
import { usePathname, useRouter, useSearchParams } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useCartStore } from "@/stores/cart.store";
import { useAuthStore, isAdmin } from "@/stores/auth.store";
import { ShopIcon } from "@/components/shop/shop-icon";
import type { Category } from "@/lib/types";

const MAX_CATEGORIES = 6;

export function ShopHeader({
  categories,
  estatica = false,
}: {
  categories: Category[];
  estatica?: boolean;
}) {
  const pathname = usePathname();
  const router = useRouter();
  const searchParams = useSearchParams();
  const count = useCartStore((s) => s.items.reduce((n, i) => (i.unavailable ? n : n + i.quantity), 0));
  const user = useAuthStore((s) => s.user);
  const [q, setQ] = useState("");
  const [abierto, setAbierto] = useState(false);
  const mobileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setQ(searchParams?.get("q") ?? "");
  }, [searchParams]);

  useEffect(() => {
    if (abierto) mobileInput.current?.focus();
  }, [abierto]);

  const onSearch = (e: React.FormEvent) => {
    e.preventDefault();
    const term = q.trim();
    setAbierto(false);
    router.push(term ? `/categoria?q=${encodeURIComponent(term)}` : "/categoria");
  };

  const accountHref = user ? (isAdmin(user) ? "/admin" : "/account") : "/login";
  const current = (href: string) => (pathname === href ? "page" : undefined);

  const buscador = (id: string) => (
    <>
      <label className="solo-lectores" htmlFor={id}>
        Buscar productos
      </label>
      <input
        id={id}
        type="search"
        name="q"
        placeholder="Buscar productos"
        autoComplete="off"
        value={q}
        onChange={(e) => setQ(e.target.value)}
        ref={id === "q-mov" ? mobileInput : undefined}
      />
      <button type="submit" aria-label="Buscar">
        <ShopIcon name="search" />
      </button>
    </>
  );

  return (
    <header className={`cab${estatica ? " estatica" : ""}`}>
      <div className="cont">
        <div className="cab-fila">
          <div className="cab-izq">
            <form className="cab-buscar" role="search" onSubmit={onSearch}>
              {buscador("q-desk")}
            </form>
            <button
              type="button"
              className="ib cab-lupa"
              aria-label="Abrir buscador"
              aria-expanded={abierto}
              onClick={() => setAbierto((a) => !a)}
            >
              <ShopIcon name="search" />
            </button>
          </div>
          <Link href="/" className="marca" aria-label="Cinnamon Make Up y Accesorios, ir al inicio">
            <b>Cinnamon</b>
            <small>Make up &amp; accesorios</small>
          </Link>
          <div className="cab-acc">
            <Link href={accountHref} className="ib cab-cuenta" aria-label="Mi cuenta">
              <ShopIcon name="user" />
            </Link>
            <Link
              href="/cart"
              className="ib"
              aria-label={`Carrito, ${count} ${count === 1 ? "producto" : "productos"}`}
              suppressHydrationWarning
            >
              <ShopIcon name="bag" />
              <span className="cnt" suppressHydrationWarning>
                {count}
              </span>
            </Link>
          </div>
        </div>
      </div>
      <div className={`buscar-movil${abierto ? " abierto" : ""}`}>
        <div className="cont">
          <form role="search" onSubmit={onSearch}>
            {buscador("q-mov")}
          </form>
        </div>
      </div>
      <nav className="menu" aria-label="Principal">
        <div className="cont">
          <ul>
            <li>
              <Link className="caps" href="/" aria-current={current("/")}>
                Inicio
              </Link>
            </li>
            <li>
              <Link className="caps" href="/categoria" aria-current={current("/categoria")}>
                Catálogo
              </Link>
            </li>
            {categories.slice(0, MAX_CATEGORIES).map((c) => {
              const href = `/categoria/${c.slug ?? c.id}`;
              return (
                <li key={c.id}>
                  <Link className="caps" href={href} aria-current={current(href)}>
                    {c.title}
                  </Link>
                </li>
              );
            })}
          </ul>
        </div>
      </nav>
    </header>
  );
}
