"use client";

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ClipboardEvent,
  type DragEvent,
  type KeyboardEvent,
} from "react";
import { useRouter, useSearchParams } from "next/navigation";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ImagePlus, Plus, RotateCcw, SlidersHorizontal, Merge, X } from "lucide-react";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import {
  BATCH_SIZE,
  MAX_FILE_BYTES,
  MAX_ROWS,
  applyToRows,
  batches,
  buildBulkForm,
  isRowReady,
  mergeRows,
  pasteColumn,
  removePhoto,
  rowFromFile,
  setMainPhoto,
  similarGroups,
  splitPhoto,
  type UploadRow,
} from "@/lib/product-upload/rows";
import { clearRows, loadRows, saveRows } from "@/lib/product-upload/storage";
import { PhotoImg } from "@/components/admin/product-upload/photo-img";
import { PhotosDialog } from "@/components/admin/product-upload/photos-dialog";
import {
  ROW_GRID,
  UploadRowView,
  type TextField,
} from "@/components/admin/product-upload/upload-row";
import type { Category } from "@/lib/types";

const HINT_KEY = "cinnamon-pista-juntar";
const LIST_HREF = "/admin/products";

type BulkResponse = {
  created?: number;
  failed?: number;
  results?: Array<{
    index: number;
    status: "ok" | "error";
    productId?: string;
    message?: string;
  }>;
};

const btn =
  "inline-flex h-9 items-center gap-2 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3 text-[12px] font-semibold text-[var(--color-text)] hover:bg-[var(--color-bg-input)] disabled:opacity-50";
const btnPrimary =
  "inline-flex h-9 items-center gap-2 rounded-[10px] bg-[var(--color-accent)] px-4 text-[12px] font-semibold text-[var(--color-button-text)] hover:bg-[var(--color-accent-strong)] disabled:opacity-50";
const fieldCls =
  "h-9 rounded-lg border border-[var(--color-border)] bg-[var(--color-bg-input)] px-2.5 text-[12px] text-[var(--color-text)] outline-none focus:border-[var(--color-accent)]";

export function ProductUpload() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const queryClient = useQueryClient();

  const [rows, setRows] = useState<UploadRow[]>([]);
  const rowsRef = useRef<UploadRow[]>([]);
  const [pending, setPendingState] = useState<UploadRow[] | null>(null);
  const pendingRef = useRef<UploadRow[] | null>(null);
  const [hydrated, setHydrated] = useState(false);

  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [touched, setTouched] = useState<Record<string, Partial<Record<TextField, boolean>>>>({});
  const [attempted, setAttempted] = useState(false);
  const [photosRowId, setPhotosRowId] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());
  const [hintVisible, setHintVisible] = useState(false);
  const [dragId, setDragId] = useState<string | null>(null);
  const [overId, setOverId] = useState<string | null>(null);
  const [applyOpen, setApplyOpen] = useState(false);
  const [apCat, setApCat] = useState("");
  const [apPrice, setApPrice] = useState("");
  const [apStock, setApStock] = useState("");
  const [publishing, setPublishing] = useState<{ done: number; total: number } | null>(null);
  const publishingRef = useRef(false);
  const [summary, setSummary] = useState<{ created: number } | null>(null);
  const [fileDragOver, setFileDragOver] = useState(false);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const inputRefs = useRef<Map<string, HTMLInputElement>>(new Map());

  const updateRows = useCallback((fn: (cur: UploadRow[]) => UploadRow[]) => {
    const next = fn(rowsRef.current);
    rowsRef.current = next;
    setRows(next);
  }, []);

  const setPending = useCallback((p: UploadRow[] | null) => {
    pendingRef.current = p;
    setPendingState(p);
  }, []);

  const categoriesQ = useQuery({
    queryKey: ["categories"],
    queryFn: async () => {
      const { data } = await api.get<{
        ok: boolean;
        data?: Category[];
        categories?: Category[];
      }>("/products/categories");
      return data.data ?? data.categories ?? [];
    },
  });
  const categories = categoriesQ.data ?? [];

  const continuar = searchParams.get("continuar") === "1";

  useEffect(() => {
    let cancelled = false;
    void loadRows().then((saved) => {
      if (cancelled) return;
      if (saved.length > 0) {
        if (continuar) {
          rowsRef.current = saved;
          setRows(saved);
        } else {
          setPending(saved);
        }
      }
      setHydrated(true);
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const unsavedRef = useRef<UploadRow[] | null>(null);

  useEffect(() => {
    if (!hydrated || pending) return;
    unsavedRef.current = rows;
    const timer = setTimeout(() => {
      unsavedRef.current = null;
      void saveRows(rows);
    }, 400);
    return () => clearTimeout(timer);
  }, [rows, hydrated, pending]);

  useEffect(
    () => () => {
      if (unsavedRef.current) {
        const last = unsavedRef.current;
        unsavedRef.current = null;
        void saveRows(last);
      }
    },
    [],
  );

  useEffect(() => {
    try {
      // eslint-disable-next-line react-hooks/set-state-in-effect
      setHintVisible(localStorage.getItem(HINT_KEY) !== "1");
    } catch {
      setHintVisible(true);
    }
  }, []);

  const addFiles = useCallback(
    (incoming: File[]) => {
      if (incoming.length === 0) return;
      const valid = incoming.filter(
        (f) => f.type.startsWith("image/") && f.size <= MAX_FILE_BYTES,
      );
      const invalid = incoming.length - valid.length;
      const base = pendingRef.current ?? rowsRef.current;
      const room = Math.max(0, MAX_ROWS - base.length);
      const take = valid.slice(0, room);
      const cut = valid.length > room;
      const created = take.map((f) =>
        rowFromFile(f, crypto.randomUUID(), crypto.randomUUID()),
      );
      if (pendingRef.current) setPending(null);
      updateRows(() => [...base, ...created]);
      setSummary(null);
      if (invalid > 0) {
        toast.error(invalid === 1
          ? "1 archivo no es una foto o pesa más de 30 MB"
          : `${invalid} archivos no son fotos o pesan más de 30 MB`);
      }
      if (cut) toast.error("Máximo 100 productos por carga");
    },
    [setPending, updateRows],
  );

  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");

  const selectedRows = rows.filter((r) => selected.has(r.id));
  const selectedCount = selectedRows.length;
  const applyTarget = selectedCount > 0 ? selectedCount : rows.length;
  const canApply = apCat !== "" || apPrice.trim() !== "" || apStock.trim() !== "";

  const groups = useMemo(
    () =>
      similarGroups(rows)
        .map((ids) => ({ key: ids.join("|"), ids }))
        .filter((g) => !dismissed.has(g.key)),
    [rows, dismissed],
  );

  const readyRows = rows.filter((r) => r.status !== "uploading" && isRowReady(r));
  const readyCount = readyRows.length;
  const missingCount = rows.length - readyCount;

  const mergeWithToast = (targetId: string, sourceIds: string[]): boolean => {
    const res = mergeRows(rowsRef.current, targetId, sourceIds);
    if (!res.ok) {
      toast.error("Un producto puede tener hasta 10 fotos");
      return false;
    }
    updateRows(() => res.rows);
    return true;
  };

  const onJoinSelected = () => {
    const sel = rowsRef.current.filter((r) => selected.has(r.id));
    if (sel.length < 2) return;
    const ok = mergeWithToast(
      sel[0].id,
      sel.slice(1).map((r) => r.id),
    );
    if (ok) setSelected(new Set());
  };

  const onApply = () => {
    const patch: { categoryId?: string; price?: string; stock?: string } = {};
    if (apCat !== "") patch.categoryId = apCat === "__none" ? "" : apCat;
    patch.price = apPrice;
    patch.stock = apStock;
    const ids = selectedCount > 0 ? selectedRows.map((r) => r.id) : null;
    updateRows((cur) => applyToRows(cur, ids, patch));
    setApCat("");
    setApPrice("");
    setApStock("");
  };

  const focusNext = (rowId: string, field: TextField) => {
    const list = rowsRef.current;
    const i = list.findIndex((r) => r.id === rowId);
    const next = list[i + 1];
    if (next) inputRefs.current.get(`${next.id}:${field}`)?.focus();
  };

  const onKeyDown = (rowId: string) => (e: KeyboardEvent<HTMLInputElement>, field: TextField) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    focusNext(rowId, field);
  };

  const onPaste = (rowId: string) => (e: ClipboardEvent<HTMLInputElement>, field: TextField) => {
    const text = e.clipboardData.getData("text");
    if (!/[\r\n]/.test(text.replace(/[\r\n]+$/, ""))) return;
    e.preventDefault();
    updateRows((cur) => pasteColumn(cur, rowId, field, text));
  };

  const runPublish = async (targets: UploadRow[]) => {
    if (publishingRef.current || targets.length === 0) return;
    publishingRef.current = true;
    setSummary(null);
    let total = targets.length;
    let done = 0;
    let created = 0;
    setPublishing({ done: 0, total });
    for (const snapshot of batches(targets, BATCH_SIZE)) {
      const tanda = snapshot
        .map((r) => rowsRef.current.find((c) => c.id === r.id))
        .filter((r): r is UploadRow => !!r && isRowReady(r));
      total -= snapshot.length - tanda.length;
      setPublishing({ done, total });
      if (tanda.length === 0) continue;
      const ids = new Set(tanda.map((r) => r.id));
      updateRows((cur) =>
        cur.map((r) => (ids.has(r.id) ? { ...r, status: "uploading", error: undefined } : r)),
      );
      const errors = new Map<string, string>();
      const okIds = new Set<string>();
      try {
        const { data } = await api.post<BulkResponse>("/products/bulk", buildBulkForm(tanda), {
          headers: { "Content-Type": "multipart/form-data" },
        });
        const results = data?.results ?? [];
        tanda.forEach((r, i) => {
          const res = results.find((x) => x.index === i);
          if (res?.status === "ok") okIds.add(r.id);
          else errors.set(r.id, res?.message || "No se pudo crear el producto");
        });
      } catch (err) {
        const msg = unwrapError(err);
        tanda.forEach((r) => errors.set(r.id, msg));
      }
      created += okIds.size;
      updateRows((cur) =>
        cur
          .filter((r) => !okIds.has(r.id))
          .map((r) =>
            errors.has(r.id) ? { ...r, status: "error", error: errors.get(r.id) } : r,
          ),
      );
      done += tanda.length;
      setPublishing({ done, total });
    }
    if (created > 0) void queryClient.invalidateQueries({ queryKey: ["products"] });
    setPublishing(null);
    publishingRef.current = false;
    setSummary({ created });
  };

  const onPublish = () => {
    setAttempted(true);
    void runPublish(rowsRef.current.filter((r) => r.status !== "uploading" && isRowReady(r)));
  };

  const onRetry = (rowId: string) => {
    setAttempted(true);
    const row = rowsRef.current.find((r) => r.id === rowId);
    if (row && isRowReady(row)) void runPublish([row]);
  };

  const showErrors = (rowId: string, field: TextField) =>
    attempted || !!touched[rowId]?.[field];

  const closeHint = () => {
    try {
      localStorage.setItem(HINT_KEY, "1");
    } catch {}
    setHintVisible(false);
  };

  const step = publishing ? 3 : rows.length > 0 ? 2 : 1;
  const photosRow = rows.find((r) => r.id === photosRowId) ?? null;
  const photosIndex = photosRow ? rows.indexOf(photosRow) : 0;
  const allSelectable = rows.filter((r) => r.status !== "uploading");
  const allSelected = allSelectable.length > 0 && allSelectable.every((r) => selected.has(r.id));

  const stepsEl = (
    <div className="flex items-center gap-2 text-[12px] text-[var(--color-text-dim)]">
      {["1. Fotos", "2. Completar", "3. Publicar"].map((label, i) => (
        <span key={label} className="flex items-center gap-2">
          {i > 0 && <span>›</span>}
          {step === i + 1 ? (
            <b className="text-[var(--color-text)]">{label}</b>
          ) : (
            <span>{label}</span>
          )}
        </span>
      ))}
    </div>
  );

  const fileInput = (
    <input
      ref={fileInputRef}
      type="file"
      multiple
      accept="image/*"
      aria-label="Elegir fotos"
      className="hidden"
      onChange={(e) => {
        const files = Array.from(e.target.files ?? []);
        e.target.value = "";
        addFiles(files);
      }}
    />
  );

  return (
    <div className="mx-auto flex max-w-[1180px] flex-col gap-4">
      {fileInput}

      {summary && (
        <div
          role="status"
          className="flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] px-4 py-3"
        >
          <b className="flex-1 text-[13px] text-[var(--color-text)]">
            {summary.created > 0
              ? `${summary.created} ${summary.created === 1 ? "producto publicado" : "productos publicados"} · ${rows.length} ${rows.length === 1 ? "queda" : "quedan"} por completar`
              : "No se publicó ningún producto"}
          </b>
          <button type="button" className={btnPrimary} onClick={() => router.push(LIST_HREF)}>
            Ver en el listado
          </button>
          <button type="button" className={btn} onClick={() => setSummary(null)}>
            Seguir cargando
          </button>
        </div>
      )}

      {pending && rows.length === 0 && (
        <div
          role="status"
          className="flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--color-accent)]/40 bg-[var(--color-accent-soft)] px-4 py-3"
        >
          <RotateCcw size={16} className="text-[var(--color-accent)]" />
          <b className="flex-1 text-[13px] text-[var(--color-text)]">
            Tenés {pending.length} {pending.length === 1 ? "producto sin publicar" : "productos sin publicar"} de la última vez
          </b>
          <button
            type="button"
            className={btnPrimary}
            onClick={() => {
              const saved = pendingRef.current ?? [];
              setPending(null);
              updateRows(() => saved);
            }}
          >
            Continuar
          </button>
          <button
            type="button"
            className={btn}
            onClick={() => {
              setPending(null);
              void clearRows();
            }}
          >
            Descartar
          </button>
        </div>
      )}

      {stepsEl}

      {rows.length === 0 ? (
        <div
          onDragOver={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            setFileDragOver(true);
          }}
          onDragLeave={() => setFileDragOver(false)}
          onDrop={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            setFileDragOver(false);
            addFiles(Array.from(e.dataTransfer.files));
          }}
          className={`flex flex-col items-center gap-3 rounded-2xl border-2 border-dashed px-6 py-14 text-center ${
            fileDragOver
              ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)]"
              : "border-[var(--color-border-strong)] bg-[var(--color-bg-card)]"
          }`}
        >
          <ImagePlus size={34} className="text-[var(--color-accent)]" />
          <h2 className="font-grotesk text-[18px] font-semibold text-[var(--color-text)]">
            Soltá las fotos acá
          </h2>
          <p className="max-w-[460px] text-[13px] text-[var(--color-text-dim)]">
            Cada foto es un producto. Después podés juntar varias fotos en uno solo. El nombre del
            archivo se usa como nombre del producto.
          </p>
          <button type="button" className={btnPrimary} onClick={() => fileInputRef.current?.click()}>
            <ImagePlus size={14} />
            Elegir fotos
          </button>
        </div>
      ) : (
        <div
          className="flex flex-col gap-3"
          onDragOver={(e) => {
            if (hasFiles(e)) e.preventDefault();
          }}
          onDrop={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            addFiles(Array.from(e.dataTransfer.files));
          }}
        >
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" className={btn} onClick={() => fileInputRef.current?.click()}>
              <Plus size={14} />
              Agregar más fotos
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2 rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-3">
            <button
              type="button"
              className={`${btn} min-[641px]:hidden`}
              onClick={() => setApplyOpen((v) => !v)}
            >
              <SlidersHorizontal size={14} />
              Aplicar a varias
            </button>
            <div
              role="group"
              aria-label="Aplicar a seleccionadas"
              className={`flex-wrap items-center gap-2 ${applyOpen ? "flex" : "flex max-[640px]:hidden"}`}
            >
              <span className="text-[12px] font-semibold text-[var(--color-text-dim)]">
                {selectedCount > 0 ? "Aplicar a seleccionadas" : "Aplicar a todas"}
              </span>
              <select
                aria-label="Categoría para aplicar"
                value={apCat}
                onChange={(e) => setApCat(e.target.value)}
                className={fieldCls}
              >
                <option value="">Categoría…</option>
                <option value="__none">Sin categoría</option>
                {categories.map((c) => (
                  <option key={c.id} value={String(c.id)}>
                    {c.title}
                  </option>
                ))}
              </select>
              <input
                aria-label="Precio para aplicar"
                inputMode="decimal"
                placeholder="Precio"
                value={apPrice}
                onChange={(e) => setApPrice(e.target.value)}
                className={`${fieldCls} w-[96px]`}
              />
              <input
                aria-label="Stock para aplicar"
                inputMode="numeric"
                placeholder="Stock"
                value={apStock}
                onChange={(e) => setApStock(e.target.value)}
                className={`${fieldCls} w-[72px]`}
              />
              <button type="button" className={btnPrimary} disabled={!canApply} onClick={onApply}>
                Aplicar a {applyTarget}
              </button>
            </div>
            <div className="flex-1" />
            <span
              hidden={selectedCount >= 2}
              className="text-[12px] text-[var(--color-text-dim)]"
            >
              Tildá 2 o más filas
            </span>
            <button
              type="button"
              className={btn}
              disabled={selectedCount < 2 || !!publishing}
              onClick={onJoinSelected}
            >
              <Merge size={14} />
              Juntar en un producto
            </button>
          </div>

          {hintVisible && (
            <div
              role="note"
              className="flex items-center gap-3 rounded-2xl border border-[var(--color-accent)]/30 bg-[var(--color-accent-soft)] p-3"
            >
              <svg
                viewBox="0 0 96 56"
                aria-hidden="true"
                className="h-14 w-24 shrink-0 max-[640px]:hidden"
              >
                <rect x="4" y="6" width="30" height="30" rx="7" fill="var(--color-bg-input)" stroke="var(--color-border-strong)" />
                <rect x="12" y="14" width="30" height="30" rx="7" fill="var(--color-accent-soft)" stroke="var(--color-accent)" />
                <path d="M50 29h22" stroke="var(--color-accent)" strokeWidth="2.4" strokeLinecap="round" />
                <path d="M66 22l7 7-7 7" fill="none" stroke="var(--color-accent)" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
                <rect x="76" y="14" width="18" height="30" rx="5" fill="var(--color-bg-input)" stroke="var(--color-border-strong)" />
              </svg>
              <div className="min-w-0 flex-1">
                <b className="text-[13px] text-[var(--color-text)]">
                  ¿Varias fotos del mismo producto? Juntalas
                </b>
                <p className="text-[12px] text-[var(--color-text-dim)] max-[640px]:hidden">
                  Arrastrá una foto sobre otra fila, o tildá las filas y tocá Juntar en un producto.
                  La primera foto queda como principal.
                </p>
                <p className="hidden text-[12px] text-[var(--color-text-dim)] max-[640px]:block">
                  Tildá las filas y tocá Juntar en un producto
                </p>
              </div>
              <button
                type="button"
                aria-label="Cerrar ayuda"
                onClick={closeHint}
                className="flex h-8 w-8 items-center justify-center rounded-lg text-[var(--color-text-dim)] hover:bg-[var(--color-bg-input)]"
              >
                <X size={14} />
              </button>
            </div>
          )}

          {groups.map((g) => {
            const rs = g.ids
              .map((id) => rows.find((r) => r.id === id))
              .filter((r): r is UploadRow => !!r);
            return (
              <div
                key={g.key}
                role="note"
                className="flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-3"
              >
                <div className="flex -space-x-2">
                  {rs.slice(0, 6).map((r) => (
                    <span
                      key={r.id}
                      className="h-9 w-9 overflow-hidden rounded-lg border-2 border-[var(--color-bg-card)] bg-[var(--color-bg-input)]"
                    >
                      {r.photos[0] && (
                        <PhotoImg file={r.photos[0].file} className="h-full w-full object-cover" />
                      )}
                    </span>
                  ))}
                </div>
                <div className="min-w-0 flex-1 text-[13px] text-[var(--color-text)]">
                  Estas {rs.length} fotos parecen del mismo producto: <b>{rs[0]?.title}</b>
                </div>
                <button
                  type="button"
                  className={btnPrimary}
                  onClick={() => mergeWithToast(g.ids[0], g.ids.slice(1))}
                >
                  Juntar
                </button>
                <button
                  type="button"
                  className={btn}
                  onClick={() => setDismissed((d) => new Set(d).add(g.key))}
                >
                  No
                </button>
              </div>
            );
          })}

          <div className="overflow-x-auto rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)]">
            <div className="min-w-0 max-[640px]:min-w-0 min-[641px]:min-w-[900px]">
              <div
                aria-hidden="true"
                className={`${ROW_GRID} border-b border-[var(--color-border)] px-3 py-2 text-[11px] font-semibold uppercase tracking-wide text-[var(--color-text-dim)] max-[640px]:hidden`}
              >
                <input
                  type="checkbox"
                  tabIndex={-1}
                  className="invisible h-4 w-4"
                  readOnly
                />
                <span>Fotos</span>
                <span>Nombre</span>
                <span>Categoría</span>
                <span>Precio</span>
                <span>Stock</span>
                <span>Estado</span>
                <span />
              </div>
              <label className="flex items-center gap-2 border-b border-[var(--color-border)] px-3 py-2 text-[12px] text-[var(--color-text-dim)]">
                <input
                  type="checkbox"
                  checked={allSelected}
                  onChange={(e) =>
                    setSelected(
                      e.target.checked ? new Set(allSelectable.map((r) => r.id)) : new Set(),
                    )
                  }
                  className="h-4 w-4 accent-[var(--color-accent)]"
                />
                Seleccionar todas
              </label>
              {rows.map((row, i) => (
                <UploadRowView
                  key={row.id}
                  row={row}
                  index={i}
                  categories={categories}
                  selected={selected.has(row.id)}
                  showErrors={{
                    title: showErrors(row.id, "title"),
                    price: showErrors(row.id, "price"),
                    stock: showErrors(row.id, "stock"),
                  }}
                  dragging={dragId === row.id}
                  dropTarget={!!dragId && dragId !== row.id}
                  dropOver={!!dragId && dragId !== row.id && overId === row.id}
                  onSelect={(checked) =>
                    setSelected((s) => {
                      const n = new Set(s);
                      if (checked) n.add(row.id);
                      else n.delete(row.id);
                      return n;
                    })
                  }
                  onChange={(patch) =>
                    updateRows((cur) => cur.map((r) => (r.id === row.id ? { ...r, ...patch } : r)))
                  }
                  onBlurField={(field) =>
                    setTouched((t) => ({ ...t, [row.id]: { ...t[row.id], [field]: true } }))
                  }
                  onKeyDown={onKeyDown(row.id)}
                  onPaste={onPaste(row.id)}
                  registerInput={(field, el) => {
                    const key = `${row.id}:${field}`;
                    if (el) inputRefs.current.set(key, el);
                    else inputRefs.current.delete(key);
                  }}
                  onOpenPhotos={() => setPhotosRowId(row.id)}
                  onRemove={() => updateRows((cur) => cur.filter((r) => r.id !== row.id))}
                  onRetry={() => onRetry(row.id)}
                  onDragStartPhoto={(e) => {
                    e.dataTransfer.setData("text/plain", row.id);
                    e.dataTransfer.effectAllowed = "move";
                    setDragId(row.id);
                  }}
                  onDragEndPhoto={() => {
                    setDragId(null);
                    setOverId(null);
                  }}
                  onDragOverRow={(e) => {
                    if (!dragId || dragId === row.id) return;
                    e.preventDefault();
                    e.stopPropagation();
                    if (overId !== row.id) setOverId(row.id);
                  }}
                  onDragLeaveRow={() => {
                    if (overId === row.id) setOverId(null);
                  }}
                  onDropRow={(e) => {
                    if (!dragId) return;
                    e.preventDefault();
                    e.stopPropagation();
                    const source = dragId;
                    setDragId(null);
                    setOverId(null);
                    if (source === row.id) return;
                    mergeWithToast(row.id, [source]);
                  }}
                />
              ))}
            </div>
          </div>
        </div>
      )}

      <PhotosDialog
        row={photosRow}
        index={photosIndex}
        onClose={() => setPhotosRowId(null)}
        onMain={(photoId) => updateRows((cur) => setMainPhoto(cur, photosRowId ?? "", photoId))}
        onSplit={(photoId) =>
          updateRows((cur) =>
            splitPhoto(cur, photosRowId ?? "", photoId, crypto.randomUUID()),
          )
        }
        onRemove={(photoId) =>
          updateRows((cur) => removePhoto(cur, photosRowId ?? "", photoId))
        }
      />

      {rows.length > 0 && (
        <div className="sticky bottom-0 z-30 -mx-4 border-t border-[var(--color-border)] bg-[var(--color-bg)] px-4 py-3 md:-mx-6 md:px-6 lg:-mx-7 lg:px-7">
          {publishing ? (
            <div role="status" className="mx-auto flex max-w-[1180px] flex-col gap-1.5">
              <b className="text-[13px] text-[var(--color-text)]">
                Publicando {publishing.done} de {publishing.total}…
              </b>
              <div className="h-2 overflow-hidden rounded-full bg-[var(--color-bg-input)]">
                <div
                  className="h-full bg-[var(--color-accent)] transition-all"
                  style={{ width: `${Math.round((publishing.done / publishing.total) * 100)}%` }}
                />
              </div>
              <small className="text-[11px] text-[var(--color-text-dim)]">
                No cierres esta pantalla mientras se publica.
              </small>
            </div>
          ) : null}
          <div
            className={`mx-auto flex max-w-[1180px] flex-wrap items-center gap-3 max-[640px]:flex-col max-[640px]:items-stretch ${publishing ? "mt-2" : ""}`}
          >
            <div className="min-w-0 flex-1">
              <div className="text-[13px] text-[var(--color-text)]">
                <b>{readyCount} {readyCount === 1 ? "listo" : "listos"}</b> · <span>{missingCount} con datos faltantes</span>
              </div>
              <small className="text-[11px] text-[var(--color-text-dim)]">
                Lo que no publiques queda guardado en este navegador.
              </small>
            </div>
            <div className="flex items-center gap-2 max-[640px]:w-full">
            <button type="button" className={btn} onClick={() => router.push(LIST_HREF)}>
              Cancelar
            </button>
            <button
              type="button"
              className={`${btnPrimary} max-[640px]:flex-1 max-[640px]:justify-center`}
              disabled={readyCount === 0 || !!publishing}
              onClick={onPublish}
            >
              Publicar {readyCount} {readyCount === 1 ? "producto" : "productos"}
            </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
