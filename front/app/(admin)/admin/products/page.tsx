"use client";

import { useEffect, useRef, useState } from "react";
import Image from "next/image";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Ellipsis } from "lucide-react";
import { toast } from "sonner";
import { api, storageUrl, unwrapError } from "@/lib/api";
import { formatARS, cn } from "@/lib/utils";
import { parsePrice } from "@/lib/price";
import { appendFiles } from "@/lib/product-upload/storage";
import { AdminShell } from "@/components/admin/admin-shell";
import { ConfirmDialog } from "@/components/admin/confirm-dialog";
import { Icon } from "@/components/brand";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import type { Category, Product } from "@/lib/types";

function productImages(p: Product): string[] {
  const raw = p.images as unknown as Array<string | { url?: string }> | undefined;
  if (!Array.isArray(raw)) return [];
  return raw
    .map((im) => (typeof im === "string" ? im : im?.url ?? ""))
    .filter((u): u is string => !!u);
}

type Pagination = {
  total: number;
  page: number;
  limit: number;
  totalPages: number;
};
type ProductsResponse = {
  ok: boolean;
  products?: Product[];
  pagination?: Pagination;
  data?: {
    products?: Product[];
    pagination?: Pagination;
  };
};

type StatusFilter = "all" | "active" | "inactive" | "out_stock";

const STATUS_OPTIONS: Array<{ v: StatusFilter; label: string }> = [
  { v: "all", label: "Todos" },
  { v: "active", label: "En tienda" },
  { v: "inactive", label: "Ocultos" },
  { v: "out_stock", label: "Sin stock" },
];

const GRID_FULL =
  "grid-cols-[36px_minmax(0,2.5fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)_80px_110px] max-sm:grid-cols-[1fr_1fr_auto]";
const GRID_TRASH =
  "grid-cols-[minmax(0,2.5fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)_110px] max-sm:grid-cols-[1fr_1fr_auto]";

function keepState(p: Product) {
  return p.state === "inactive" || p.state === "draft" ? { state: p.state } : {};
}

function putBody(p: Product, over: Record<string, unknown>) {
  return {
    title: p.title,
    price: Number(p.price),
    stock: Number(p.stock ?? 0),
    ...over,
    ...keepState(p),
  };
}

function parseStock(text: string): number | null {
  const t = text.trim();
  return /^\d+$/.test(t) ? Number(t) : null;
}

export default function AdminProductsPage() {
  const qc = useQueryClient();
  const router = useRouter();
  const [page, setPage] = useState(1);
  const [categoryId, setCategoryId] = useState<string | null>(null);
  const [status, setStatus] = useState<StatusFilter>("all");
  const [trashView, setTrashView] = useState(false);
  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [viewTarget, setViewTarget] = useState<Product | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [moreOpen, setMoreOpen] = useState(false);
  const [catMenuOpen, setCatMenuOpen] = useState(false);
  const [dragging, setDragging] = useState(false);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const catMenuRef = useRef<HTMLDivElement | null>(null);

  const clearSelection = () => setSelected(new Set());

  useEffect(() => {
    const next = searchInput.trim();
    if (next === search) return;
    const t = setTimeout(() => {
      setSearch(next);
      setPage(1);
      setSelected(new Set());
    }, 300);
    return () => clearTimeout(t);
  }, [searchInput, search]);

  useEffect(() => {
    if (!moreOpen && !catMenuOpen) return;
    const onClick = (e: MouseEvent) => {
      const t = e.target as Node;
      if (moreRef.current && !moreRef.current.contains(t)) setMoreOpen(false);
      if (catMenuRef.current && !catMenuRef.current.contains(t)) {
        setCatMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onClick);
    return () => document.removeEventListener("mousedown", onClick);
  }, [moreOpen, catMenuOpen]);

  useEffect(() => {
    if (trashView) return;
    let depth = 0;
    const hasFiles = (e: DragEvent) =>
      Array.from(e.dataTransfer?.types ?? []).includes("Files");
    const onEnter = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      depth += 1;
      setDragging(true);
    };
    const onOver = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      setDragging(true);
    };
    const onLeave = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      depth = Math.max(0, depth - 1);
      if (depth === 0) setDragging(false);
    };
    const onDrop = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      depth = 0;
      setDragging(false);
      const files = Array.from(e.dataTransfer?.files ?? []);
      void appendFiles(files).then(({ added }) => {
        if (added > 0) router.push("/admin/products/new?continuar=1");
        else toast.error("Ninguno de los archivos es una foto válida");
      });
    };
    document.addEventListener("dragenter", onEnter);
    document.addEventListener("dragover", onOver);
    document.addEventListener("dragleave", onLeave);
    document.addEventListener("drop", onDrop);
    return () => {
      document.removeEventListener("dragenter", onEnter);
      document.removeEventListener("dragover", onOver);
      document.removeEventListener("dragleave", onLeave);
      document.removeEventListener("drop", onDrop);
    };
  }, [trashView, router]);

  const productsQ = useQuery({
    queryKey: ["products", { page, categoryId, status, search, trashView }],
    queryFn: async () => {
      const params = new URLSearchParams({
        page: String(page),
        limit: "20",
      });
      if (categoryId) params.set("categoryId", categoryId);
      if (search) params.set("title", search);
      if (trashView) {
        params.set("state", "deleted");
      } else if (status !== "all") {
        params.set("state", status);
      }
      const { data } = await api.get<ProductsResponse>(
        `/products?${params.toString()}`
      );
      const envelope = data.data ?? data;
      const list = envelope.products ?? [];
      const filtered = trashView
        ? list
        : list.filter((p) => p.state !== "deleted");
      return { products: filtered, pagination: envelope.pagination };
    },
  });

  const categoriesQ = useQuery({
    queryKey: ["categories"],
    queryFn: async () => {
      const { data } = await api.get<{
        ok: boolean;
        data?: Category[];
        categories?: Category[];
      }>("/products/categories");
      const list = data.data ?? data.categories ?? [];
      return Array.isArray(list) ? list : [];
    },
  });

  const products = productsQ.data?.products ?? [];
  const categories = categoriesQ.data ?? [];
  const total = productsQ.data?.pagination?.total ?? 0;
  const totalPages = productsQ.data?.pagination?.totalPages ?? 1;

  const invalidate = () => qc.invalidateQueries({ queryKey: ["products"] });

  const deleteMut = useMutation({
    mutationFn: async (id: number | string) => {
      await api.delete(`/products/${id}`);
    },
    onSuccess: () => {
      toast.success("Producto eliminado");
      invalidate();
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const [confirmState, setConfirmState] = useState<{
    open: boolean;
    title: string;
    description?: React.ReactNode;
    tone?: "default" | "danger";
    confirmLabel?: string;
    onConfirm: () => void;
  } | null>(null);

  const closeConfirm = () => setConfirmState((s) => (s ? { ...s, open: false } : s));

  const toggleOne = (id: string) =>
    setSelected((cur) => {
      const n = new Set(cur);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });

  const updateMut = useMutation({
    mutationFn: async (v: { p: Product; over: Record<string, unknown>; message: string }) => {
      await api.put(`/products/${v.p.id}`, putBody(v.p, v.over));
    },
    onSuccess: (_d, v) => {
      toast.success(v.message);
      invalidate();
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const switchMut = useMutation({
    mutationFn: async (v: { p: Product; on: boolean }) => {
      const state = !v.on
        ? "inactive"
        : Number(v.p.stock ?? 0) > 0
          ? "active"
          : "out_stock";
      await api.patch(`/products/status/${v.p.id}/${state}`);
    },
    onSuccess: (_d, v) => {
      toast.success(v.on ? "Producto visible en la tienda" : "Producto oculto");
      invalidate();
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const bulkMut = useMutation({
    mutationFn: async (ops: Array<() => Promise<unknown>>) => {
      await Promise.all(ops.map((op) => op()));
      return ops.length;
    },
    onSuccess: (n) => {
      toast.success(`${n} productos actualizados`);
      clearSelection();
      setCatMenuOpen(false);
      invalidate();
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const selectedProducts = products.filter((p) => selected.has(String(p.id)));

  const bulkCategory = (catId: string) =>
    bulkMut.mutate(
      selectedProducts.map(
        (p) => () => api.put(`/products/${p.id}`, putBody(p, { category_id: catId }))
      )
    );
  const bulkStatus = (visible: boolean) =>
    bulkMut.mutate(
      selectedProducts.map((p) => () => {
        const state = !visible
          ? "inactive"
          : Number(p.stock ?? 0) > 0
            ? "active"
            : "out_stock";
        return api.patch(`/products/status/${p.id}/${state}`);
      })
    );
  const bulkTrash = () => {
    const items = selectedProducts;
    setConfirmState({
      open: true,
      title: `Mandar ${items.length} productos a la papelera`,
      description: "Los productos seleccionados se van a mover a la papelera.",
      tone: "danger",
      confirmLabel: "Mandar a la papelera",
      onConfirm: () => {
        bulkMut.mutate(
          items.map((p) => () => api.patch(`/products/status/${p.id}/deleted`))
        );
        closeConfirm();
      },
    });
  };

  const wipeAllMut = useMutation({
    mutationFn: async () => {
      const { data } = await api.get<ProductsResponse>(
        `/products?page=1&limit=10000`
      );
      const envelope = data.data ?? data;
      const ids = (envelope.products ?? []).map((p) => String(p.id));
      if (ids.length === 0) return 0;
      await Promise.all(
        ids.map((id) => api.patch(`/products/status/${id}/deleted`))
      );
      return ids.length;
    },
    onSuccess: (n) => {
      toast.success(`${n} productos eliminados (soft)`);
      clearSelection();
      invalidate();
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  const openEdit = (p: Product) => router.push(`/admin/products/${p.id}/edit`);

  const askDelete = (p: Product) =>
    setConfirmState({
      open: true,
      title: "Eliminar producto",
      description: (
        <>
          ¿Seguro que querés eliminar <b>{p.title}</b>? Esta acción no se puede
          deshacer.
        </>
      ),
      tone: "danger",
      confirmLabel: "Eliminar",
      onConfirm: () => {
        deleteMut.mutate(p.id);
        closeConfirm();
      },
    });

  const askWipe = () => {
    setMoreOpen(false);
    setConfirmState({
      open: true,
      title: "Enviar todos los productos a la papelera",
      description: (
        <>
          Todos los productos se van a mover a la papelera. Si no los
          recuperás, se van a eliminar automáticamente después de <b>30 días</b>
          . Podés restaurarlos desde la papelera en cualquier momento.
        </>
      ),
      tone: "danger",
      confirmLabel: "Enviar a la papelera",
      onConfirm: () => {
        wipeAllMut.mutate();
        closeConfirm();
      },
    });
  };

  const allSelected =
    products.length > 0 && products.every((p) => selected.has(String(p.id)));
  const gridCls = trashView ? GRID_TRASH : GRID_FULL;

  return (
    <AdminShell
      title={trashView ? "Productos · Papelera" : "Productos"}
      subtitle={`${total} productos · ${categories.length} categorías`}
      actions={
        <div className="flex items-center gap-2">
          <div className="relative" ref={moreRef}>
            <button
              type="button"
              onClick={() => setMoreOpen((o) => !o)}
              aria-haspopup="menu"
              aria-expanded={moreOpen}
              className="inline-flex h-9 items-center gap-2 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3 text-[12px] font-semibold text-[var(--color-text)] hover:bg-[var(--color-bg-input)] md:h-auto md:px-3.5 md:py-2.5 md:text-[13px]"
            >
              <Ellipsis size={14} />
              Más
            </button>
            {moreOpen && (
              <div
                role="menu"
                className="absolute right-0 top-[calc(100%+6px)] z-20 w-[200px] rounded-xl border border-[var(--color-border)] bg-[var(--color-bg-elev)] p-2 shadow-lg"
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setTrashView((v) => !v);
                    setPage(1);
                    clearSelection();
                    setMoreOpen(false);
                  }}
                  className="flex w-full rounded-md px-2.5 py-1.5 text-left text-[12px] text-[var(--color-text)] hover:bg-[var(--color-bg-input)]"
                >
                  {trashView ? "Ver todos" : "Papelera"}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={askWipe}
                  disabled={wipeAllMut.isPending}
                  className="flex w-full rounded-md px-2.5 py-1.5 text-left text-[12px] text-[var(--color-danger)] hover:bg-[var(--color-bg-input)] disabled:opacity-60"
                >
                  Limpieza total
                </button>
              </div>
            )}
          </div>
          <Link
            href="/admin/products/new"
            className="inline-flex h-9 items-center gap-2 rounded-[10px] bg-[var(--color-accent)] px-3 text-[12px] font-semibold text-[var(--color-button-text)] hover:bg-[var(--color-accent-strong)] md:h-auto md:px-3.5 md:py-2.5 md:text-[13px]"
          >
            <Icon name="plus" size={14} />
            Agregar productos
          </Link>
        </div>
      }
    >
      <div className="flex flex-col gap-3.5">
        {!trashView && (
          <div className="flex items-center gap-2 rounded-[12px] border border-dashed border-[var(--color-border-strong)] px-3.5 py-2.5 text-[12px] text-[var(--color-text-dim)]">
            <Icon name="image" size={14} />
            Soltá fotos en cualquier parte de esta pantalla y se arman los
            productos solos. Cada foto es un producto.
          </div>
        )}

        <div className="flex flex-wrap items-center gap-2.5">
          <div className="relative w-full min-w-[200px] sm:w-auto sm:flex-1">
            <input
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Buscar por nombre"
              className="h-10 w-full rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] pl-9 pr-3 text-[13px] text-[var(--color-text)] outline-none focus:border-[var(--color-accent)]"
            />
            <div className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--color-text-dim)]">
              <Icon name="search" size={14} />
            </div>
          </div>

          <div className="flex max-w-full items-center gap-1 overflow-x-auto rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] p-1 [-ms-overflow-style:none] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
            {STATUS_OPTIONS.map((s) => (
              <button
                key={s.v}
                type="button"
                onClick={() => {
                  setStatus(s.v);
                  setTrashView(false);
                  setPage(1);
                  clearSelection();
                }}
                className={cn(
                  "shrink-0 whitespace-nowrap rounded-md px-3 py-1.5 text-[12px] font-semibold transition",
                  !trashView && status === s.v
                    ? "bg-[var(--color-text)] text-[var(--color-bg)]"
                    : "text-[var(--color-text-dim)] hover:text-[var(--color-text)]"
                )}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {[{ id: null as string | null, title: "Todas" }].concat(
            categories.map((c) => ({ id: String(c.id), title: c.title }))
          ).map((c) => (
            <button
              key={c.id ?? "all"}
              type="button"
              onClick={() => {
                setCategoryId(c.id);
                setPage(1);
                clearSelection();
              }}
              className={cn(
                "rounded-full border px-3 py-1 text-[12px] font-medium transition",
                categoryId === c.id
                  ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)] text-[var(--color-accent)]"
                  : "border-[var(--color-border)] bg-[var(--color-bg-card)] text-[var(--color-text-dim)] hover:text-[var(--color-text)]"
              )}
            >
              {c.title}
            </button>
          ))}
        </div>

        {totalPages > 1 && (
          <div className="flex items-center justify-between text-[12px] text-[var(--color-text-dim)]">
            <div>
              Página {page} de {totalPages} · {total} productos
            </div>
            <div className="flex gap-2">
              <button
                disabled={page <= 1}
                onClick={() => {
                  setPage((p) => Math.max(1, p - 1));
                  clearSelection();
                }}
                className="rounded-[10px] border border-[var(--color-border)] px-3 py-1.5 disabled:opacity-40"
              >
                Anterior
              </button>
              <button
                disabled={page >= totalPages}
                onClick={() => {
                  setPage((p) => Math.min(totalPages, p + 1));
                  clearSelection();
                }}
                className="rounded-[10px] border border-[var(--color-border)] px-3 py-1.5 disabled:opacity-40"
              >
                Siguiente
              </button>
            </div>
          </div>
        )}

        {!trashView && selected.size > 0 && (
          <div className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--color-accent)] bg-[color-mix(in_srgb,var(--color-accent)_10%,transparent)] px-3 py-2">
            <div className="text-[13px] font-semibold text-[var(--color-accent)]">
              {selected.size} seleccionados
            </div>
            <div className="flex-1" />
            <div className="relative" ref={catMenuRef}>
              <button
                type="button"
                onClick={() => setCatMenuOpen((o) => !o)}
                disabled={bulkMut.isPending}
                aria-haspopup="menu"
                aria-expanded={catMenuOpen}
                className={barBtn}
              >
                Cambiar categoría
              </button>
              {catMenuOpen && (
                <div
                  role="menu"
                  className="absolute right-0 top-[calc(100%+6px)] z-20 max-h-[260px] w-[220px] overflow-y-auto rounded-xl border border-[var(--color-border)] bg-[var(--color-bg-elev)] p-2 shadow-lg"
                >
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => bulkCategory("")}
                    className="flex w-full rounded-md px-2.5 py-1.5 text-left text-[12px] text-[var(--color-text)] hover:bg-[var(--color-bg-input)]"
                  >
                    Sin categoría
                  </button>
                  {categories.map((c) => (
                    <button
                      key={c.id}
                      type="button"
                      role="menuitem"
                      onClick={() => bulkCategory(String(c.id))}
                      className="flex w-full rounded-md px-2.5 py-1.5 text-left text-[12px] text-[var(--color-text)] hover:bg-[var(--color-bg-input)]"
                    >
                      {c.title}
                    </button>
                  ))}
                </div>
              )}
            </div>
            <button
              type="button"
              onClick={() => bulkStatus(false)}
              disabled={bulkMut.isPending}
              className={barBtn}
            >
              Ocultar de la tienda
            </button>
            <button
              type="button"
              onClick={() => bulkStatus(true)}
              disabled={bulkMut.isPending}
              className={barBtn}
            >
              Mostrar en la tienda
            </button>
            <button
              type="button"
              onClick={bulkTrash}
              disabled={bulkMut.isPending}
              className={cn(barBtn, "text-[var(--color-danger)]")}
            >
              Mandar a papelera
            </button>
            <button
              type="button"
              onClick={clearSelection}
              className="rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3 py-1.5 text-[12px] text-[var(--color-text-dim)] hover:text-[var(--color-text)]"
            >
              Deseleccionar
            </button>
          </div>
        )}

        <div className="overflow-hidden rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] max-sm:border-0 max-sm:bg-transparent">
          <div
            className={cn(
              "grid shrink-0 gap-3 border-b border-[var(--color-border)] px-4 py-2.5 text-[10px] font-semibold uppercase tracking-[1px] text-[var(--color-text-dim)] max-sm:hidden",
              gridCls
            )}
          >
            {!trashView && (
              <div className="flex items-center">
                <input
                  type="checkbox"
                  aria-label="Seleccionar todos"
                  checked={allSelected}
                  onChange={(e) => {
                    setSelected((cur) => {
                      const n = new Set(cur);
                      products.forEach((p) =>
                        e.target.checked ? n.add(String(p.id)) : n.delete(String(p.id))
                      );
                      return n;
                    });
                  }}
                  className="h-3.5 w-3.5 accent-[var(--color-accent)]"
                />
              </div>
            )}
            <div>Producto</div>
            <div>Categoría</div>
            <div>Precio</div>
            <div>Stock</div>
            {!trashView && <div>En tienda</div>}
            <div />
          </div>

          {productsQ.isLoading && (
            <div className="p-8 text-center text-sm text-[var(--color-text-dim)]">
              Cargando productos…
            </div>
          )}

          {!productsQ.isLoading && products.length === 0 && (
            <div className="p-12 text-center">
              <div className="font-grotesk text-[16px] font-semibold text-[var(--color-text)]">
                Sin productos
              </div>
              <Link
                href="/admin/products/new"
                className="mt-1 inline-block text-[13px] text-[var(--color-accent)] hover:underline"
              >
                Agregar productos
              </Link>
            </div>
          )}

          <div className="max-sm:flex max-sm:flex-col max-sm:gap-2.5">
            {products.map((p) => {
              const stock = Number(p.stock ?? 0);
              const imgs = productImages(p);
              const thumb = imgs[0] ? storageUrl(imgs[0]) : null;
              const isSel = selected.has(String(p.id));
              const on = p.state === "active" || p.state === "out_stock";
              const stockColor =
                stock === 0
                  ? "var(--color-danger)"
                  : stock < 10
                    ? "var(--color-warn)"
                    : "var(--color-text)";
              return (
                <div
                  key={p.id}
                  className={cn(
                    "grid items-center gap-3 border-b border-[var(--color-border)] px-4 py-3 text-[13px] last:border-b-0",
                    "max-sm:rounded-2xl max-sm:border max-sm:bg-[var(--color-bg-card)] max-sm:p-3 max-sm:last:border-b",
                    gridCls,
                    isSel &&
                      "bg-[color-mix(in_srgb,var(--color-accent)_6%,transparent)] max-sm:border-[var(--color-accent)]"
                  )}
                >
                  {!trashView && (
                    <div className="flex items-center max-sm:col-start-3 max-sm:row-start-1 max-sm:justify-self-end">
                      <input
                        type="checkbox"
                        aria-label={`Seleccionar ${p.title}`}
                        checked={isSel}
                        onChange={() => toggleOne(String(p.id))}
                        className="h-3.5 w-3.5 accent-[var(--color-accent)]"
                      />
                    </div>
                  )}
                  <div className="flex min-w-0 items-center gap-2.5 max-sm:col-span-2 max-sm:row-start-1">
                    <div className="relative h-10 w-10 shrink-0 rounded-lg bg-[var(--color-bg-input)] max-sm:h-14 max-sm:w-14">
                      <div className="absolute inset-0 overflow-hidden rounded-lg">
                        {thumb ? (
                          <Image
                            src={thumb}
                            alt={p.title}
                            fill
                            sizes="56px"
                            quality={90}
                            className="object-cover"
                          />
                        ) : (
                          <div className="flex h-full w-full items-center justify-center text-[10px] text-[var(--color-text-muted)]">
                            —
                          </div>
                        )}
                      </div>
                      {imgs.length > 1 && (
                        <span className="absolute -bottom-1 -right-1 rounded-full bg-[var(--color-accent)] px-1 text-[9px] font-semibold leading-4 text-[var(--color-button-text)]">
                          +{imgs.length - 1}
                        </span>
                      )}
                    </div>
                    <div className="min-w-0 truncate font-medium text-[var(--color-text)]">
                      {p.title}
                    </div>
                  </div>
                  <div className="truncate text-[var(--color-text-dim)] max-sm:col-span-3 max-sm:row-start-2 max-sm:text-[11px]">
                    {p.category?.title ?? "Sin categoría"}
                  </div>
                  <div className="font-grotesk font-semibold max-sm:col-start-1 max-sm:row-start-3">
                    <InlineEdit
                      label={`Precio de ${p.title}`}
                      display={formatARS(Number(p.price))}
                      raw={String(p.price)}
                      current={Number(p.price)}
                      parse={parsePrice}
                      invalidMessage="Precio inválido"
                      readOnly={trashView}
                      onCommit={(v) =>
                        updateMut.mutate({
                          p,
                          over: { price: v },
                          message: "Precio actualizado",
                        })
                      }
                    />
                  </div>
                  <div
                    className="flex items-center gap-1.5 font-medium max-sm:col-start-2 max-sm:row-start-3"
                    style={{ color: stockColor }}
                  >
                    <InlineEdit
                      label={`Stock de ${p.title}`}
                      display={String(stock)}
                      raw={String(stock)}
                      current={stock}
                      parse={parseStock}
                      invalidMessage="Stock inválido"
                      readOnly={trashView}
                      onCommit={(v) =>
                        updateMut.mutate({
                          p,
                          over: { stock: v },
                          message: "Stock actualizado",
                        })
                      }
                    />
                    {stock === 0 && <span className="text-[10px]">Sin stock</span>}
                  </div>
                  {!trashView && (
                    <div className="max-sm:col-start-3 max-sm:row-start-3 max-sm:justify-self-end">
                      <button
                        type="button"
                        role="switch"
                        aria-checked={on}
                        aria-label={`En tienda: ${p.title}`}
                        onClick={() => switchMut.mutate({ p, on: !on })}
                        className={cn(
                          "relative h-5 w-9 rounded-full transition",
                          on
                            ? "bg-[var(--color-accent)]"
                            : "bg-[var(--color-border-strong)]"
                        )}
                      >
                        <span
                          className={cn(
                            "absolute top-0.5 h-4 w-4 rounded-full bg-white transition-all",
                            on ? "left-[18px]" : "left-0.5"
                          )}
                        />
                      </button>
                    </div>
                  )}
                  <div className="flex justify-end gap-1 max-sm:col-span-3 max-sm:row-start-4 max-sm:justify-start">
                    <IconBtn onClick={() => setViewTarget(p)} title="Ver">
                      <Icon name="eye" size={13} />
                    </IconBtn>
                    {!trashView && (
                      <IconBtn onClick={() => openEdit(p)} title="Editar">
                        <Icon name="edit" size={13} />
                      </IconBtn>
                    )}
                    <IconBtn tone="danger" onClick={() => askDelete(p)} title="Eliminar">
                      <Icon name="trash" size={13} />
                    </IconBtn>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>

      {dragging && !trashView && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-[color-mix(in_srgb,var(--color-bg)_80%,transparent)] p-6">
          <div className="rounded-2xl border-2 border-dashed border-[var(--color-accent)] bg-[var(--color-bg-elev)] px-8 py-10 text-center font-grotesk text-[18px] font-semibold text-[var(--color-text)]">
            Soltá las fotos para crear productos
          </div>
        </div>
      )}

      <Dialog
        open={!!viewTarget}
        onOpenChange={(o) => !o && setViewTarget(null)}
      >
        <DialogContent className="sm:max-w-[640px] bg-[var(--color-bg-elev)] text-[var(--color-text)]">
          <DialogHeader>
            <DialogTitle className="font-grotesk text-[17px]">
              {viewTarget?.title ?? "Producto"}
            </DialogTitle>
          </DialogHeader>
          {viewTarget && (() => {
            const imgs = productImages(viewTarget);
            const state = viewTarget.state ?? "active";
            return (
              <div className="flex flex-col gap-4 max-h-[70vh] overflow-y-auto">
                {imgs.length > 0 && (
                  <div className="flex gap-2 overflow-x-auto">
                    {imgs.map((u, i) => (
                      <div
                        key={i}
                        className="relative h-32 w-32 shrink-0 overflow-hidden rounded-lg bg-[var(--color-bg-input)]"
                      >
                        <Image
                          src={storageUrl(u) ?? ""}
                          alt={`${viewTarget.title} ${i + 1}`}
                          fill
                          sizes="256px"
                          quality={90}
                          className="object-cover"
                        />
                      </div>
                    ))}
                  </div>
                )}
                <div className="grid grid-cols-1 gap-3 text-[13px] sm:grid-cols-2">
                  <Field label="Precio" value={formatARS(Number(viewTarget.price))} />
                  <Field label="Stock" value={String(viewTarget.stock ?? 0)} />
                  <Field label="Categoría" value={viewTarget.category?.title ?? "—"} />
                  <Field label="Estado" value={state} />
                  <Field label="Slug" value={viewTarget.slug ?? "—"} mono />
                  {viewTarget.createdAt && (
                    <Field
                      label="Creado"
                      value={new Date(viewTarget.createdAt).toLocaleString("es-AR")}
                    />
                  )}
                  {viewTarget.updatedAt && (
                    <Field
                      label="Actualizado"
                      value={new Date(viewTarget.updatedAt).toLocaleString("es-AR")}
                    />
                  )}
                </div>
              </div>
            );
          })()}
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={!!confirmState?.open}
        title={confirmState?.title ?? ""}
        description={confirmState?.description}
        tone={confirmState?.tone}
        confirmLabel={confirmState?.confirmLabel}
        loading={wipeAllMut.isPending || deleteMut.isPending || bulkMut.isPending}
        onConfirm={() => confirmState?.onConfirm()}
        onCancel={closeConfirm}
      />
    </AdminShell>
  );
}

const barBtn =
  "inline-flex items-center gap-2 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3 py-1.5 text-[12px] font-semibold text-[var(--color-text)] hover:bg-[var(--color-bg-input)] disabled:opacity-60";

function InlineEdit({
  label,
  display,
  raw,
  current,
  parse,
  invalidMessage,
  readOnly,
  onCommit,
}: {
  label: string;
  display: string;
  raw: string;
  current: number;
  parse: (text: string) => number | null;
  invalidMessage: string;
  readOnly?: boolean;
  onCommit: (value: number) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(raw);
  const [invalid, setInvalid] = useState(false);
  const settled = useRef(false);

  if (readOnly) return <span>{display}</span>;

  const start = () => {
    if (editing) return;
    settled.current = false;
    setDraft(raw);
    setInvalid(false);
    setEditing(true);
  };

  const finish = () => {
    settled.current = true;
    setEditing(false);
    setInvalid(false);
  };

  const commit = (source: "enter" | "blur"): void => {
    if (settled.current) return;
    const value = parse(draft);
    if (value === null) {
      if (source === "blur") finish();
      else setInvalid(true);
      return;
    }
    finish();
    if (value !== current) onCommit(value);
  };

  if (!editing) {
    return (
      <button
        type="button"
        aria-label={label}
        onClick={start}
        onFocus={start}
        className="rounded-md px-1 text-left hover:bg-[var(--color-bg-input)]"
      >
        {display}
      </button>
    );
  }

  return (
    <span className="flex flex-col">
      <input
        aria-label={label}
        aria-invalid={invalid ? "true" : undefined}
        value={draft}
        autoFocus
        inputMode="decimal"
        onChange={(e) => {
          setDraft(e.target.value);
          setInvalid(false);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commit("enter");
          } else if (e.key === "Escape") {
            e.preventDefault();
            finish();
          } else if (e.key === "Tab" && parse(draft) === null) {
            e.preventDefault();
            setInvalid(true);
          }
        }}
        onBlur={() => commit("blur")}
        className={cn(
          "h-8 w-24 rounded-md border bg-[var(--color-bg-input)] px-2 text-[13px] text-[var(--color-text)] outline-none",
          invalid
            ? "border-[var(--color-danger)]"
            : "border-[var(--color-accent)]"
        )}
      />
      {invalid && (
        <span className="mt-0.5 text-[10px] font-medium text-[var(--color-danger)]">
          {invalidMessage}
        </span>
      )}
    </span>
  );
}

function Field({
  label,
  value,
  mono,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div>
      <div className="mb-0.5 text-[10px] font-semibold uppercase tracking-[1px] text-[var(--color-text-dim)]">
        {label}
      </div>
      <div
        className={cn(
          "text-[13px] text-[var(--color-text)]",
          mono && "font-mono text-[11px]"
        )}
      >
        {value}
      </div>
    </div>
  );
}

function IconBtn({
  onClick,
  children,
  title,
  tone,
}: {
  onClick: () => void;
  children: React.ReactNode;
  title: string;
  tone?: "danger";
}) {
  return (
    <button
      onClick={onClick}
      title={title}
      className={cn(
        "flex h-7 w-7 items-center justify-center rounded-md border border-[var(--color-border)] bg-transparent transition hover:bg-[var(--color-bg-input)]",
        tone === "danger"
          ? "text-[var(--color-danger)]"
          : "text-[var(--color-text-dim)]"
      )}
    >
      {children}
    </button>
  );
}
