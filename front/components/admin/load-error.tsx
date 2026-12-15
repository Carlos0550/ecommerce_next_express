export function LoadError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div
      role="alert"
      className="rounded-2xl border border-dashed border-[var(--color-border)] bg-[var(--color-bg-card)] p-10 text-center text-[13px] text-[var(--color-text-dim)]"
    >
      <div>{message}</div>
      <button
        type="button"
        onClick={onRetry}
        className="mt-3 rounded-[10px] border border-[var(--color-border)] px-3.5 py-2 text-[12px] font-semibold text-[var(--color-text)] hover:bg-[var(--color-bg-input)]"
      >
        Reintentar
      </button>
    </div>
  );
}
