"use client";

import { useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ConfirmDialog } from "@/components/admin/confirm-dialog";
import { Icon } from "@/components/brand";
import { cn, formatARS } from "@/lib/utils";
import { parsePrice } from "@/lib/price";
import type { DeliveryOption, Store } from "@/lib/shop/store-config";
import {
  MAX_DELIVERIES,
  moveItem,
  newDelivery,
  validateDelivery,
  type StoreIssue,
} from "./draft";
import { Card, EmptyState, RadioOptions, Switch, TextInput, iconBtn, primaryBtn, secondaryBtn } from "./fields";

function priceLine(o: DeliveryOption): string {
  if (o.pricing === "free") return "Gratis";
  if (o.pricing === "arrange") return "A coordinar";
  const base = formatARS(o.price ?? 0);
  return o.free_from ? `${base} · gratis desde ${formatARS(o.free_from)}` : base;
}

function priceText(n: number | null): string {
  if (n == null) return "";
  return String(n).replace(".", ",");
}

type Editing = { index: number; option: DeliveryOption; isNew: boolean } | null;

export function DeliveryTab({
  draft,
  update,
  issues,
}: {
  draft: Store;
  update: (next: Store) => void;
  issues: StoreIssue[];
}) {
  const [editing, setEditing] = useState<Editing>(null);
  const [deleting, setDeleting] = useState<number | null>(null);
  const list = draft.delivery_options;
  const setList = (next: DeliveryOption[]) => update({ ...draft, delivery_options: next });
  const atMax = list.length >= MAX_DELIVERIES;
  const issuesOf = (i: number) => issues.filter((x) => x.path.startsWith(`delivery_options.${i}.`));

  const addButton = (
    <button
      type="button"
      className={primaryBtn}
      disabled={atMax}
      onClick={() => setEditing({ index: list.length, option: newDelivery(), isNew: true })}
    >
      <Icon name="plus" size={13} />
      Agregar opción
    </button>
  );

  return (
    <Card
      title="Opciones de entrega"
      hint={`Las opciones activas se ofrecen en el checkout y se muestran en cada producto (${list.length}/${MAX_DELIVERIES}).`}
      action={list.length > 0 ? addButton : undefined}
    >
      {list.length === 0 ? (
        <EmptyState
          title="Todavía no creaste opciones de entrega"
          text="Mientras tanto, la tienda muestra «Entrega a coordinar». Creá la primera para que tus clientas elijan cómo recibir su compra."
          actionLabel="Crear la primera opción"
          onAction={() => setEditing({ index: 0, option: newDelivery(), isNew: true })}
        />
      ) : (
        <ol className="flex flex-col gap-2">
          {list.map((o, i) => {
            const own = issuesOf(i);
            return (
              <li
                key={o.id}
                className={cn(
                  "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl border bg-[var(--color-bg-input)] px-3 py-2.5",
                  own.length ? "border-[var(--color-danger)]" : "border-[var(--color-border)]",
                  !o.active && "opacity-60",
                )}
              >
                <Switch
                  checked={o.active}
                  label={`${o.active ? "Desactivar" : "Activar"} ${o.name || "opción sin nombre"}`}
                  onChange={(v) => setList(list.map((x, k) => (k === i ? { ...x, active: v } : x)))}
                />
                <div className="min-w-0 flex-1 basis-40">
                  <div className="flex items-center gap-2 text-[13px] font-semibold text-[var(--color-text)]">
                    <span className="truncate">{o.name || "Sin nombre"}</span>
                    {!o.active && (
                      <span className="rounded bg-[var(--color-bg-card)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--color-text-dim)]">
                        Inactiva
                      </span>
                    )}
                  </div>
                  <div className="truncate text-[12px] text-[var(--color-text-dim)]">
                    {o.kind === "pickup" ? "Retiro" : "Envío"} · {priceLine(o)}
                    {o.detail ? ` · ${o.detail}` : ""}
                  </div>
                  {own.length > 0 && (
                    <div role="alert" className="mt-0.5 text-[11px] font-medium text-[var(--color-danger)]">
                      {own[0].message}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button type="button" className={iconBtn} disabled={i === 0} aria-label={`Subir ${o.name || "opción"}`} onClick={() => setList(moveItem(list, i, i - 1))}>
                    <Icon name="chevronUp" size={14} />
                  </button>
                  <button type="button" className={iconBtn} disabled={i === list.length - 1} aria-label={`Bajar ${o.name || "opción"}`} onClick={() => setList(moveItem(list, i, i + 1))}>
                    <Icon name="chevronDown" size={14} />
                  </button>
                  <button type="button" className={iconBtn} aria-label={`Editar ${o.name || "opción"}`} onClick={() => setEditing({ index: i, option: o, isNew: false })}>
                    <Icon name="edit" size={14} />
                  </button>
                  <button type="button" className={cn(iconBtn, "hover:text-[var(--color-danger)]")} aria-label={`Borrar ${o.name || "opción"}`} onClick={() => setDeleting(i)}>
                    <Icon name="trash" size={14} />
                  </button>
                </div>
              </li>
            );
          })}
        </ol>
      )}

      {editing && (
        <DeliveryDialog
          key={editing.option.id}
          option={editing.option}
          index={editing.index}
          isNew={editing.isNew}
          serverErrors={Object.fromEntries(issuesOf(editing.index).map((x) => [x.path, x.message]))}
          onClose={() => setEditing(null)}
          onApply={(o) => {
            if (editing.isNew) setList([...list, o]);
            else setList(list.map((x, k) => (k === editing.index ? o : x)));
            setEditing(null);
          }}
        />
      )}

      <ConfirmDialog
        open={deleting !== null}
        title="¿Borrar esta opción de entrega?"
        description={
          deleting !== null && list[deleting]
            ? `«${list[deleting].name || "Sin nombre"}» deja de ofrecerse cuando guardes los cambios. Los pedidos ya hechos no se alteran.`
            : undefined
        }
        confirmLabel="Borrar"
        tone="danger"
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          if (deleting !== null) setList(list.filter((_, i) => i !== deleting));
          setDeleting(null);
        }}
      />
    </Card>
  );
}

function DeliveryDialog({
  option,
  index,
  isNew,
  serverErrors,
  onApply,
  onClose,
}: {
  option: DeliveryOption;
  index: number;
  isNew: boolean;
  serverErrors: Record<string, string>;
  onApply: (o: DeliveryOption) => void;
  onClose: () => void;
}) {
  const [o, setO] = useState(option);
  const [price, setPrice] = useState(priceText(option.price));
  const [from, setFrom] = useState(priceText(option.free_from));
  const [errors, setErrors] = useState<Record<string, string>>(serverErrors);
  const base = `delivery_options.${index}`;

  const build = (): { value: DeliveryOption; errors: Record<string, string> } => {
    const errs: Record<string, string> = {};
    let priceNum: number | null = null;
    let fromNum: number | null = null;
    if (o.pricing === "fixed") {
      if (price.trim() === "") errs[`${base}.price`] = "Ingresá el precio fijo.";
      else {
        priceNum = parsePrice(price);
        if (priceNum === null) errs[`${base}.price`] = "Ingresá un importe válido, por ejemplo 1.500.";
      }
      if (from.trim() !== "") {
        fromNum = parsePrice(from);
        if (fromNum === null) errs[`${base}.free_from`] = "Ingresá un importe válido, por ejemplo 20.000.";
      }
    }
    const value: DeliveryOption = {
      ...o,
      name: o.name.trim(),
      detail: o.detail && o.detail.trim() !== "" ? o.detail.trim() : null,
      price: o.pricing === "fixed" ? priceNum : null,
      free_from: o.pricing === "fixed" ? fromNum : null,
    };
    for (const e of validateDelivery(value, index)) {
      if (!(e.path in errs)) errs[e.path] = e.message;
    }
    return { value, errors: errs };
  };

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const r = build();
    setErrors(r.errors);
    const first = Object.keys(r.errors)[0];
    if (first) {
      const el = document.getElementById(`tienda-${first.replace(/[^a-zA-Z0-9]+/g, "-")}`);
      requestAnimationFrame(() => el?.focus());
      return;
    }
    onApply(r.value);
  };

  const touch = (patch: Partial<DeliveryOption>) => {
    setO({ ...o, ...patch });
    setErrors({});
  };

  return (
    <Dialog open onOpenChange={(v) => !v && onClose()}>
      <DialogContent className="max-h-[92vh] overflow-y-auto bg-[var(--color-bg-elev)] text-[var(--color-text)] sm:max-w-[520px]">
        <DialogHeader>
          <DialogTitle className="font-grotesk text-[17px]">
            {isNew ? "Nueva opción de entrega" : "Editar opción de entrega"}
          </DialogTitle>
          <DialogDescription className="text-[12px] text-[var(--color-text-dim)]">
            Así la ve la clienta al elegir cómo recibir su compra.
          </DialogDescription>
        </DialogHeader>
        <form id="tienda-delivery-form" onSubmit={submit} noValidate className="flex flex-col gap-3.5">
          <TextInput path={`${base}.name`} label="Nombre" required max={60} counter value={o.name} onChange={(v) => touch({ name: v })} error={errors[`${base}.name`]} />
          <TextInput path={`${base}.detail`} label="Detalle corto (opcional)" max={120} counter value={o.detail ?? ""} onChange={(v) => touch({ detail: v })} error={errors[`${base}.detail`]} />
          <RadioOptions
            label="Tipo"
            value={o.kind}
            options={[
              { value: "pickup", label: "Retiro" },
              { value: "shipping", label: "Envío" },
            ]}
            onChange={(kind) => touch({ kind })}
          />
          <RadioOptions
            label="Precio"
            value={o.pricing}
            options={[
              { value: "free", label: "Gratis" },
              { value: "fixed", label: "Precio fijo" },
              { value: "arrange", label: "A coordinar" },
            ]}
            onChange={(pricing) => touch({ pricing })}
          />
          {o.pricing === "fixed" && (
            <div className="grid gap-3 sm:grid-cols-2">
              <TextInput
                path={`${base}.price`}
                label="Precio fijo ($)"
                required
                placeholder="1.500"
                hint="Más de 0. Con coma para los centavos."
                value={price}
                onChange={(v) => {
                  setPrice(v);
                  setErrors({});
                }}
                error={errors[`${base}.price`]}
              />
              <TextInput
                path={`${base}.free_from`}
                label="Gratis desde ($, opcional)"
                placeholder="20.000"
                hint="Si la compra llega a este monto, el envío es gratis."
                value={from}
                onChange={(v) => {
                  setFrom(v);
                  setErrors({});
                }}
                error={errors[`${base}.free_from`]}
              />
            </div>
          )}
        </form>
        <DialogFooter className="mt-2 flex-row gap-2 [&>*]:flex-1">
          <button type="button" onClick={onClose} className={secondaryBtn}>
            Cancelar
          </button>
          <button type="submit" form="tienda-delivery-form" className={primaryBtn}>
            {isNew ? "Agregar opción" : "Aplicar cambios"}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
