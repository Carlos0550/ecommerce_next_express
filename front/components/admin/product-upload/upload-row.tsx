"use client";

import type { ClipboardEvent, DragEvent, KeyboardEvent } from "react";
import { AlertTriangle, Check, GripVertical, Loader2, X } from "lucide-react";
import { PhotoImg } from "@/components/admin/product-upload/photo-img";
import { rowProblems, type RowProblem, type UploadRow } from "@/lib/product-upload/rows";
import type { Category } from "@/lib/types";

export type TextField = "title" | "price" | "stock";

export const ROW_GRID =
  "grid items-center gap-x-3 gap-y-2 grid-cols-[28px_64px_minmax(180px,2fr)_minmax(130px,1fr)_110px_80px_150px_32px] max-[640px]:grid-cols-[28px_76px_1fr]";

const input =
  "h-9 w-full rounded-lg border border-[var(--color-border)] bg-[var(--color-bg-input)] px-2.5 text-[13px] text-[var(--color-text)] outline-none placeholder:text-[var(--color-text-muted)] focus:border-[var(--color-accent)] disabled:opacity-60 aria-[invalid=true]:border-[var(--color-danger)]";

const STATUS_TEXT: Record<RowProblem, string> = {
  photo: "Falta foto",
  title: "Falta nombre",
  price: "Falta precio",
  stock: "Stock inválido",
};

export function UploadRowView({
  row,
  index,
  categories,
  selected,
  showErrors,
  dragging,
  dropTarget,
  dropOver,
  onSelect,
  onChange,
  onBlurField,
  onKeyDown,
  onPaste,
  registerInput,
  onOpenPhotos,
  onRemove,
  onRetry,
  onDragStartPhoto,
  onDragEndPhoto,
  onDragOverRow,
  onDragLeaveRow,
  onDropRow,
}: {
  row: UploadRow;
  index: number;
  categories: Category[];
  selected: boolean;
  showErrors: { title: boolean; price: boolean; stock: boolean };
  dragging: boolean;
  dropTarget: boolean;
  dropOver: boolean;
  onSelect: (checked: boolean) => void;
  onChange: (patch: Partial<Pick<UploadRow, "title" | "price" | "stock" | "categoryId">>) => void;
  onBlurField: (field: TextField) => void;
  onKeyDown: (e: KeyboardEvent<HTMLInputElement>, field: TextField) => void;
  onPaste: (e: ClipboardEvent<HTMLInputElement>, field: TextField) => void;
  registerInput: (field: TextField, el: HTMLInputElement | null) => void;
  onOpenPhotos: () => void;
  onRemove: () => void;
  onRetry: () => void;
  onDragStartPhoto: (e: DragEvent<HTMLButtonElement>) => void;
  onDragEndPhoto: () => void;
  onDragOverRow: (e: DragEvent<HTMLDivElement>) => void;
  onDragLeaveRow: () => void;
  onDropRow: (e: DragEvent<HTMLDivElement>) => void;
}) {
  const n = index + 1;
  const locked = row.status === "uploading";
  const problems = rowProblems(row);
  const extra = row.photos.length - 1;
  const first = row.photos[0];

  let statusLabel: string;
  let statusTone: string;
  if (row.status === "uploading") {
    statusLabel = "Subiendo…";
    statusTone = "text-[var(--color-text-dim)]";
  } else if (row.status === "error") {
    statusLabel = `Error: ${row.error ?? "No se pudo crear el producto"}`;
    statusTone = "text-[var(--color-danger)]";
  } else if (problems.length > 0) {
    statusLabel = STATUS_TEXT[problems[0]];
    statusTone = "text-[var(--color-warn)]";
  } else {
    statusLabel = "Lista";
    statusTone = "text-[var(--color-success)]";
  }

  const textInput = (
    field: TextField,
    label: string,
    value: string,
    props: { placeholder?: string; inputMode?: "decimal" | "numeric"; className?: string },
  ) => (
    <input
      ref={(el) => registerInput(field, el)}
      type="text"
      aria-label={label}
      value={value}
      disabled={locked}
      placeholder={props.placeholder}
      inputMode={props.inputMode}
      aria-invalid={showErrors[field] && (problems as string[]).includes(field) ? "true" : undefined}
      onChange={(e) => onChange({ [field]: e.target.value })}
      onBlur={() => onBlurField(field)}
      onKeyDown={(e) => onKeyDown(e, field)}
      onPaste={(e) => onPaste(e, field)}
      className={`${input} ${props.className ?? ""}`}
    />
  );

  return (
    <div
      role="group"
      aria-label={`Fila ${n}`}
      onDragOver={onDragOverRow}
      onDragLeave={onDragLeaveRow}
      onDrop={onDropRow}
      className={[
        "relative border-b border-[var(--color-border)] px-3 py-2.5 transition",
        ROW_GRID,
        selected ? "bg-[var(--color-accent-soft)]" : "",
        dragging ? "opacity-50" : "",
        dropTarget ? "outline-dashed outline-1 -outline-offset-2 outline-[var(--color-accent)]" : "",
        dropOver ? "bg-[var(--color-accent-soft)]" : "",
      ].join(" ")}
    >
      <input
        type="checkbox"
        aria-label={`Seleccionar fila ${n}`}
        checked={selected}
        disabled={locked}
        onChange={(e) => onSelect(e.target.checked)}
        className="h-4 w-4 accent-[var(--color-accent)]"
      />

      <button
        type="button"
        aria-label={`Fotos de la fila ${n}`}
        title="Arrastrá sobre otra fila para juntar"
        draggable={!locked}
        onClick={onOpenPhotos}
        onDragStart={onDragStartPhoto}
        onDragEnd={onDragEndPhoto}
        className="group relative h-16 w-16 overflow-hidden rounded-xl border border-[var(--color-border-strong)] bg-[var(--color-bg-input)] max-[640px]:row-span-2 max-[640px]:h-[76px] max-[640px]:w-[76px]"
      >
        {first && <PhotoImg file={first.file} className="h-full w-full object-cover" />}
        <span
          aria-hidden="true"
          className="absolute left-0.5 top-0.5 hidden rounded bg-[var(--color-bg-card)]/90 p-0.5 text-[var(--color-text-dim)] group-hover:block max-[640px]:!hidden"
        >
          <GripVertical size={12} />
        </span>
        {extra > 0 && (
          <span className="absolute bottom-1 right-1 rounded-full bg-[var(--color-bg-card)] px-1.5 text-[10px] font-semibold text-[var(--color-text)]">
            +{extra}
          </span>
        )}
      </button>

      <div className="min-w-0 max-[640px]:row-span-2">
        {textInput("title", "Nombre", row.title, { placeholder: "Nombre del producto" })}
        <span
          className="mt-0.5 block truncate text-[11px] text-[var(--color-text-muted)]"
          title={first?.file.name}
        >
          {first?.file.name}
        </span>
      </div>

      <div className="contents max-[640px]:col-span-3 max-[640px]:flex max-[640px]:gap-2">
        <select
          aria-label="Categoría"
          value={row.categoryId}
          disabled={locked}
          onChange={(e) => onChange({ categoryId: e.target.value })}
          className={`${input} max-[640px]:min-w-0 max-[640px]:flex-1`}
        >
          <option value="">Sin categoría</option>
          {categories.map((c) => (
            <option key={c.id} value={String(c.id)}>
              {c.title}
            </option>
          ))}
        </select>
        <div className="relative max-[640px]:w-[96px]">
          <span className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[12px] text-[var(--color-text-dim)]">
            $
          </span>
          {textInput("price", "Precio", row.price, {
            placeholder: "Precio",
            inputMode: "decimal",
            className: "pl-6",
          })}
        </div>
        <div className="max-[640px]:w-[64px]">
          {textInput("stock", "Stock", row.stock, { inputMode: "numeric" })}
        </div>
      </div>

      <div className="contents max-[640px]:col-span-3 max-[640px]:flex max-[640px]:items-center max-[640px]:justify-between">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className={`inline-flex items-center gap-1 text-[12px] font-medium ${statusTone}`}>
            {row.status === "uploading" ? (
              <Loader2 size={12} className="animate-spin" />
            ) : problems.length === 0 && row.status !== "error" ? (
              <Check size={12} />
            ) : (
              <AlertTriangle size={12} />
            )}
            {statusLabel}
          </span>
          {row.status === "error" && (
            <button
              type="button"
              onClick={onRetry}
              className="h-7 rounded-lg border border-[var(--color-border)] bg-[var(--color-bg-input)] px-2 text-[11px] font-semibold text-[var(--color-text)]"
            >
              Reintentar
            </button>
          )}
        </div>
        <button
          type="button"
          aria-label={`Quitar fila ${n}`}
          disabled={locked}
          onClick={onRemove}
          className="flex h-8 w-8 items-center justify-center rounded-lg text-[var(--color-text-dim)] hover:bg-[var(--color-danger)]/10 hover:text-[var(--color-danger)] disabled:opacity-40"
        >
          <X size={14} />
        </button>
      </div>

      {dropOver && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center rounded bg-[var(--color-accent-soft)] text-[13px] font-semibold text-[var(--color-text)]">
          {row.title.trim()
            ? `Soltá para juntar con «${row.title.trim()}»`
            : "Soltá para juntar con esta fila"}
        </div>
      )}
    </div>
  );
}
