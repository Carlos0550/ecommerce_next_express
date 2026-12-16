"use client";

import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { Icon } from "@/components/brand";
import { formatARS, cn } from "@/lib/utils";
import { fetchSelectionClient } from "@/lib/shop/client-products";
import type { Product } from "@/lib/types";
import { fieldId, moveItem } from "./draft";
import { iconBtn, inputCls } from "./fields";

export const MAX_MANUAL = 8;

export function ProductPicker({
  path,
  ids,
  onChange,
  error,
}: {
  path: string;
  ids: string[];
  onChange: (ids: string[]) => void;
  error?: string;
}) {
  const [search, setSearch] = useState("");
  const [term, setTerm] = useState("");
  const [names, setNames] = useState<Record<string, string>>({});
  const id = fieldId(path);

  useEffect(() => {
    const t = setTimeout(() => setTerm(search.trim()), 250);
    return () => clearTimeout(t);
  }, [search]);

  const resultsQ = useQuery({
    queryKey: ["tienda", "productos", term],
    queryFn: async () => {
      const params = new URLSearchParams({ page: "1", limit: "30" });
      if (term) params.set("title", term);
      const { data } = await api.get<{ products?: Product[]; data?: { products?: Product[] } }>(
        `/products?${params}`,
      );
      return (data.data ?? data).products ?? [];
    },
  });

  const missing = ids.filter((i) => !(i in names));
  const namesQ = useQuery({
    queryKey: ["tienda", "seleccion", missing.join(",")],
    enabled: missing.length > 0,
    queryFn: async () => fetchSelectionClient(missing),
  });

  const results = useMemo(() => resultsQ.data ?? [], [resultsQ.data]);
  const label = (pid: string): string | undefined => {
    if (pid in names) return names[pid];
    return namesQ.data?.find((p) => String(p.id) === pid)?.title;
  };

  const selected = new Set(ids);
  const toggle = (pid: string, title: string) => {
    if (selected.has(pid)) onChange(ids.filter((x) => x !== pid));
    else if (ids.length < MAX_MANUAL) {
      setNames((n) => ({ ...n, [pid]: title }));
      onChange([...ids, pid]);
    }
  };
  const full = ids.length >= MAX_MANUAL;

  return (
    <div className="flex flex-col">
      <div className="mb-1.5 flex items-baseline justify-between text-[11px] font-semibold text-[var(--color-text-dim)]">
        <span>Productos elegidos</span>
        <span className="tabular-nums" id={`${id}-count`}>
          {ids.length}/{MAX_MANUAL}
        </span>
      </div>

      {ids.length === 0 ? (
        <div
          className={cn(
            "rounded-xl border border-dashed p-3 text-center text-[12px] text-[var(--color-text-dim)]",
            error ? "border-[var(--color-danger)]" : "border-[var(--color-border)]",
          )}
        >
          Todavía no elegiste ninguno. Buscalos abajo.
        </div>
      ) : (
        <ol className="flex flex-col gap-1.5" aria-label="Productos elegidos">
          {ids.map((pid, i) => {
            const name = label(pid) ?? (namesQ.isError ? "No pudimos cargar el nombre" : namesQ.isSuccess ? `Producto ${pid} (no disponible)` : "Cargando…");
            return (
              <li
                key={pid}
                className="flex items-center gap-2 rounded-lg border border-[var(--color-border)] bg-[var(--color-bg-input)] px-2.5 py-1.5 text-[12px]"
              >
                <span className="w-4 text-[11px] tabular-nums text-[var(--color-text-dim)]">{i + 1}</span>
                <span className="min-w-0 flex-1 truncate font-medium text-[var(--color-text)]">{name}</span>
                <button
                  type="button"
                  className={iconBtn}
                  disabled={i === 0}
                  aria-label={`Subir ${name}`}
                  onClick={() => onChange(moveItem(ids, i, i - 1))}
                >
                  <Icon name="chevronUp" size={14} />
                </button>
                <button
                  type="button"
                  className={iconBtn}
                  disabled={i === ids.length - 1}
                  aria-label={`Bajar ${name}`}
                  onClick={() => onChange(moveItem(ids, i, i + 1))}
                >
                  <Icon name="chevronDown" size={14} />
                </button>
                <button
                  type="button"
                  className={iconBtn}
                  aria-label={`Quitar ${name}`}
                  onClick={() => onChange(ids.filter((x) => x !== pid))}
                >
                  <Icon name="close" size={14} />
                </button>
              </li>
            );
          })}
        </ol>
      )}
      {error && (
        <span role="alert" className="mt-1 text-[11px] font-medium text-[var(--color-danger)]">
          {error}
        </span>
      )}

      <div className="relative mt-3">
        <input
          id={id}
          type="search"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Buscar en el catálogo…"
          aria-label="Buscar productos en el catálogo"
          aria-invalid={error ? true : undefined}
          className={cn(inputCls, "pl-9")}
        />
        <Icon
          name="search"
          size={14}
          className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--color-text-dim)]"
        />
      </div>
      <div className="mt-2 max-h-[240px] overflow-y-auto rounded-xl border border-[var(--color-border)]">
        {resultsQ.isPending ? (
          <div className="p-4 text-center text-[12px] text-[var(--color-text-dim)]">Cargando…</div>
        ) : resultsQ.isError ? (
          <div role="alert" className="p-4 text-center text-[12px] text-[var(--color-danger)]">
            No pudimos cargar el catálogo.{" "}
            <button type="button" className="underline" onClick={() => resultsQ.refetch()}>
              Reintentar
            </button>
          </div>
        ) : results.length === 0 ? (
          <div className="p-4 text-center text-[12px] text-[var(--color-text-dim)]">Sin resultados.</div>
        ) : (
          <ul className="divide-y divide-[var(--color-border)]">
            {results.map((p) => {
              const pid = String(p.id);
              const on = selected.has(pid);
              const disabled = !on && full;
              return (
                <li key={pid}>
                  <button
                    type="button"
                    role="checkbox"
                    aria-checked={on}
                    disabled={disabled}
                    onClick={() => toggle(pid, p.title)}
                    className={cn(
                      "flex w-full items-center gap-3 px-3 py-2 text-left text-[12px] transition disabled:opacity-40",
                      on ? "bg-[var(--color-accent-soft)]" : "hover:bg-[var(--color-bg-input)]",
                    )}
                  >
                    <span
                      className={cn(
                        "flex h-4 w-4 shrink-0 items-center justify-center rounded border",
                        on
                          ? "border-[var(--color-accent)] bg-[var(--color-accent)] text-[var(--color-button-text)]"
                          : "border-[var(--color-border-strong)]",
                      )}
                    >
                      {on && <Icon name="check" size={10} />}
                    </span>
                    <span className="min-w-0 flex-1 truncate font-medium text-[var(--color-text)]">{p.title}</span>
                    <span className="shrink-0 text-[11px] tabular-nums text-[var(--color-text-dim)]">
                      {formatARS(Number(p.price))}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>
      {full && (
        <span className="mt-1 text-[11px] text-[var(--color-text-dim)]">
          Llegaste al máximo de {MAX_MANUAL} productos.
        </span>
      )}
    </div>
  );
}
