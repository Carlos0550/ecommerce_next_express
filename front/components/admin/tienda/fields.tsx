"use client";

import { cn } from "@/lib/utils";
import { fieldId } from "./draft";

export const inputCls =
  "h-10 w-full rounded-xl border border-[var(--color-border)] bg-[var(--color-bg-input)] px-3 text-[13px] text-[var(--color-text)] outline-none transition placeholder:text-[var(--color-text-muted)] focus:border-[var(--color-accent)] aria-[invalid=true]:border-[var(--color-danger)]";

export const primaryBtn =
  "inline-flex h-9 items-center justify-center gap-1.5 rounded-[10px] bg-[var(--color-accent)] px-3.5 text-[13px] font-semibold text-[var(--color-button-text)] transition hover:bg-[var(--color-accent-strong)] disabled:cursor-not-allowed disabled:opacity-50";

export const secondaryBtn =
  "inline-flex h-9 items-center justify-center gap-1.5 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3.5 text-[13px] font-medium text-[var(--color-text)] transition hover:bg-[var(--color-bg-input)] disabled:cursor-not-allowed disabled:opacity-50";

export const iconBtn =
  "flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-[var(--color-border)] bg-[var(--color-bg-card)] text-[var(--color-text)] hover:bg-[var(--color-bg-input)] disabled:cursor-not-allowed disabled:opacity-35";

export const cardCls =
  "rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-5";

export function Card({
  title,
  hint,
  children,
  action,
}: {
  title: string;
  hint?: string;
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <section className={cn(cardCls, "flex flex-col gap-4")}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="font-grotesk text-[15px] font-semibold text-[var(--color-text)]">
            {title}
          </h2>
          {hint && <p className="mt-0.5 text-[12px] text-[var(--color-text-dim)]">{hint}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

export function Field({
  path,
  label,
  error,
  hint,
  counter,
  required,
  className,
  children,
}: {
  path: string;
  label: string;
  error?: string;
  hint?: string;
  counter?: string;
  required?: boolean;
  className?: string;
  children: (props: {
    id: string;
    "aria-invalid": boolean | undefined;
    "aria-describedby": string | undefined;
  }) => React.ReactNode;
}) {
  const id = fieldId(path);
  const describedBy =
    [error ? `${id}-error` : null, hint ? `${id}-hint` : null].filter(Boolean).join(" ") ||
    undefined;
  return (
    <div className={cn("flex min-w-0 flex-col", className)}>
      <div className="mb-1.5 flex items-baseline justify-between gap-2">
        <label htmlFor={id} className="text-[11px] font-semibold text-[var(--color-text-dim)]">
          {label}
          {required && <span className="ml-1 font-normal text-[var(--color-text-muted)]">obligatorio</span>}
        </label>
        {counter && (
          <span className="text-[11px] tabular-nums text-[var(--color-text-dim)]">{counter}</span>
        )}
      </div>
      {children({
        id,
        "aria-invalid": error ? true : undefined,
        "aria-describedby": describedBy,
      })}
      {hint && (
        <span id={`${id}-hint`} className="mt-1 text-[11px] text-[var(--color-text-dim)]">
          {hint}
        </span>
      )}
      {error && (
        <span
          id={`${id}-error`}
          role="alert"
          className="mt-1 text-[11px] font-medium text-[var(--color-danger)]"
        >
          {error}
        </span>
      )}
    </div>
  );
}

export function TextInput({
  path,
  label,
  value,
  onChange,
  error,
  hint,
  max,
  counter,
  required,
  placeholder,
  multiline,
  className,
  mono,
}: {
  path: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  error?: string;
  hint?: string;
  max?: number;
  counter?: boolean;
  required?: boolean;
  placeholder?: string;
  multiline?: boolean;
  className?: string;
  mono?: boolean;
}) {
  return (
    <Field
      path={path}
      label={label}
      error={error}
      hint={hint}
      required={required}
      className={className}
      counter={counter && max ? `${value.length}/${max}` : undefined}
    >
      {(a) =>
        multiline ? (
          <textarea
            {...a}
            value={value}
            rows={3}
            placeholder={placeholder}
            onChange={(e) => onChange(e.target.value)}
            className={cn(inputCls, "h-auto resize-none py-2.5")}
          />
        ) : (
          <input
            {...a}
            type="text"
            value={value}
            placeholder={placeholder}
            onChange={(e) => onChange(e.target.value)}
            className={cn(inputCls, mono && "font-mono text-[12px]")}
          />
        )
      }
    </Field>
  );
}

export function Switch({
  id,
  checked,
  onChange,
  label,
  describedBy,
}: {
  id?: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  label: string;
  describedBy?: string;
}) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      aria-describedby={describedBy}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative h-6 w-11 shrink-0 rounded-full border transition focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-accent)]",
        checked
          ? "border-[var(--color-accent)] bg-[var(--color-accent)]"
          : "border-[var(--color-border-strong)] bg-[var(--color-bg-input)]",
      )}
    >
      <span
        className={cn(
          "absolute top-0.5 h-4 w-4 rounded-full transition-all",
          checked
            ? "left-[22px] bg-[var(--color-button-text)]"
            : "left-0.5 bg-[var(--color-text-dim)]",
        )}
      />
    </button>
  );
}

export function RadioOptions<T extends string | number>({
  label,
  value,
  options,
  onChange,
  className,
}: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
  className?: string;
}) {
  return (
    <div className={className}>
      <div className="mb-1.5 text-[11px] font-semibold text-[var(--color-text-dim)]">{label}</div>
      <div role="radiogroup" aria-label={label} className="flex flex-wrap gap-2">
        {options.map((o) => {
          const on = o.value === value;
          return (
            <button
              key={String(o.value)}
              type="button"
              role="radio"
              aria-checked={on}
              onClick={() => onChange(o.value)}
              className={cn(
                "h-9 rounded-[10px] border px-3.5 text-[12px] font-semibold transition",
                on
                  ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)] text-[var(--color-accent)]"
                  : "border-[var(--color-border)] text-[var(--color-text)] hover:bg-[var(--color-bg-input)]",
              )}
            >
              {o.label}
            </button>
          );
        })}
      </div>
    </div>
  );
}

export function EmptyState({
  title,
  text,
  actionLabel,
  onAction,
}: {
  title: string;
  text: string;
  actionLabel: string;
  onAction: () => void;
}) {
  return (
    <div className="rounded-xl border border-dashed border-[var(--color-border)] p-8 text-center">
      <div className="font-grotesk text-[14px] font-semibold text-[var(--color-text)]">{title}</div>
      <div className="mx-auto mt-1 max-w-md text-[12px] text-[var(--color-text-dim)]">{text}</div>
      <button type="button" onClick={onAction} className={cn(primaryBtn, "mt-3")}>
        {actionLabel}
      </button>
    </div>
  );
}
