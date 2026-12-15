"use client";

import { Icon } from "@/components/brand";

export function SaveBar({
  dirty,
  saving,
  onSave,
}: {
  dirty: boolean;
  saving: boolean;
  onSave: () => void;
}) {
  return (
    <div className="sticky bottom-3 z-10 flex items-center justify-between gap-3 rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-elev)]/95 px-4 py-3 shadow-[0_8px_24px_-12px_rgba(0,0,0,0.25)] backdrop-blur">
      <div className="text-[12px] text-[var(--color-text-dim)]">
        {dirty ? (
          <span className="inline-flex items-center gap-1.5">
            <span className="h-1.5 w-1.5 rounded-full bg-[var(--color-accent)]" />
            Tenés cambios sin guardar
          </span>
        ) : (
          <span>Todo guardado</span>
        )}
      </div>
      <button
        type="button"
        onClick={onSave}
        disabled={!dirty || saving}
        className="inline-flex h-9 items-center gap-2 rounded-[10px] bg-[var(--color-accent)] px-3.5 text-[13px] font-semibold text-[var(--color-button-text)] transition hover:bg-[var(--color-accent-strong)] disabled:cursor-not-allowed disabled:opacity-50"
      >
        <Icon name="check" size={14} />
        {saving ? "Guardando…" : "Guardar"}
      </button>
    </div>
  );
}
