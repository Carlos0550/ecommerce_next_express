"use client";

import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { PhotoImg } from "@/components/admin/product-upload/photo-img";
import type { UploadRow } from "@/lib/product-upload/rows";

const btn =
  "inline-flex h-8 items-center rounded-lg border border-[var(--color-border)] bg-[var(--color-bg-input)] px-2.5 text-[12px] font-medium text-[var(--color-text)] hover:bg-[var(--color-bg-card)]";

export function PhotosDialog({
  row,
  index,
  onClose,
  onMain,
  onSplit,
  onRemove,
}: {
  row: UploadRow | null;
  index: number;
  onClose: () => void;
  onMain: (photoId: string) => void;
  onSplit: (photoId: string) => void;
  onRemove: (photoId: string) => void;
}) {
  return (
    <Dialog open={!!row} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="max-h-[90vh] overflow-y-auto bg-[var(--color-bg-elev)] text-[var(--color-text)] sm:max-w-[560px]">
        <DialogHeader>
          <DialogTitle className="font-grotesk text-[17px]">
            Fotos del producto (fila {index + 1})
          </DialogTitle>
          <DialogDescription className="text-[12px] text-[var(--color-text-dim)]">
            La primera foto es la principal.
          </DialogDescription>
        </DialogHeader>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
          {row?.photos.map((p, i) => (
            <div
              key={p.id}
              className="flex flex-col gap-2 rounded-xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-2"
            >
              <div className="relative aspect-square overflow-hidden rounded-lg bg-[var(--color-bg-input)]">
                <PhotoImg file={p.file} className="h-full w-full object-cover" />
                {i === 0 && (
                  <span className="absolute left-1.5 top-1.5 rounded-full bg-[var(--color-accent)] px-2 py-0.5 text-[10px] font-semibold text-[var(--color-button-text)]">
                    Principal
                  </span>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {i !== 0 && (
                  <button type="button" className={btn} onClick={() => onMain(p.id)}>
                    Hacer principal
                  </button>
                )}
                {row.photos.length > 1 && (
                  <button type="button" className={btn} onClick={() => onSplit(p.id)}>
                    Separar
                  </button>
                )}
                <button
                  type="button"
                  className={`${btn} text-[var(--color-danger)]`}
                  onClick={() => onRemove(p.id)}
                >
                  Quitar foto
                </button>
              </div>
            </div>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  );
}
