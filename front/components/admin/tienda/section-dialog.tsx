"use client";

import { useMemo, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Icon, type IconName } from "@/components/brand";
import { cn } from "@/lib/utils";
import type { BenefitIcon, StoreSection } from "@/lib/shop/store-config";
import { BENEFIT_ICONS, fieldId, sameValue, validateSection } from "./draft";
import { RadioOptions, TextInput, primaryBtn, secondaryBtn } from "./fields";
import { ImageField } from "./image-field";
import { ProductPicker } from "./product-picker";
import { ICON_LABELS, PRODUCT_MODES, SECTION_META } from "./section-meta";

const ICON_MAP: Record<BenefitIcon, IconName> = {
  store: "home",
  truck: "truck",
  globe: "pin",
  heart: "heart",
  shield: "lock",
  gift: "package",
  card: "card",
  star: "star",
};

function Item({
  title,
  onRemove,
  children,
}: {
  title: string;
  onRemove?: () => void;
  children: React.ReactNode;
}) {
  return (
    <fieldset className="flex flex-col gap-3 rounded-xl border border-[var(--color-border)] p-3.5">
      <legend className="sr-only">{title}</legend>
      <div className="flex items-center justify-between">
        <b className="text-[12px] text-[var(--color-text)]">{title}</b>
        {onRemove && (
          <button type="button" onClick={onRemove} className={cn(secondaryBtn, "h-8 text-[12px]")}>
            <Icon name="trash" size={13} />
            Quitar
          </button>
        )}
      </div>
      {children}
    </fieldset>
  );
}

export function SectionDialog({
  open,
  section,
  index,
  isNew,
  externalErrors,
  onApply,
  onClose,
}: {
  open: boolean;
  section: StoreSection;
  index: number;
  isNew: boolean;
  externalErrors: Record<string, string>;
  onApply: (section: StoreSection) => void;
  onClose: () => void;
}) {
  const [initial] = useState(section);
  const [local, setLocal] = useState<StoreSection>(section);
  const [attempted, setAttempted] = useState(Object.keys(externalErrors).length > 0);
  const untouched = useMemo(() => sameValue(local, initial), [local, initial]);

  const errors = useMemo(() => {
    const map: Record<string, string> = {};
    if (attempted) {
      for (const e of validateSection(local, index)) if (!(e.path in map)) map[e.path] = e.message;
    }
    if (untouched) for (const [k, v] of Object.entries(externalErrors)) if (!(k in map)) map[k] = v;
    return map;
  }, [attempted, local, index, untouched, externalErrors]);

  const base = `sections.${index}.data`;
  const meta = SECTION_META[local.type];

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const found = validateSection(local, index);
    if (found.length > 0) {
      setAttempted(true);
      const first = found[0].path;
      requestAnimationFrame(() => document.getElementById(fieldId(first))?.focus());
      return;
    }
    onApply(local);
  };

  const err = (p: string) => errors[`${base}.${p}`];

  const body = () => {
    if (local.type === "text") {
      const d = local.data;
      const set = (patch: Partial<typeof d>) => setLocal({ ...local, data: { ...d, ...patch } });
      return (
        <>
          <TextInput path={`${base}.title`} label="Título" required max={80} counter value={d.title} onChange={(v) => set({ title: v })} error={err("title")} />
          <TextInput path={`${base}.body`} label="Texto" multiline max={600} counter value={d.body} onChange={(v) => set({ body: v })} error={err("body")} />
          <div className="grid gap-3 sm:grid-cols-2">
            <TextInput path={`${base}.cta_label`} label="Texto del botón (opcional)" max={40} value={d.cta_label} onChange={(v) => set({ cta_label: v })} error={err("cta_label")} />
            <TextInput path={`${base}.cta_href`} label="Enlace del botón" mono placeholder="/categoria" value={d.cta_href} onChange={(v) => set({ cta_href: v })} error={err("cta_href")} />
          </div>
        </>
      );
    }
    if (local.type === "image_text") {
      const panels = local.data.panels;
      const setPanel = (i: number, patch: Partial<(typeof panels)[number]>) =>
        setLocal({
          ...local,
          data: { panels: panels.map((p, k) => (k === i ? { ...p, ...patch } : p)) },
        });
      return (
        <>
          {panels.map((p, i) => {
            const b = `panels.${i}`;
            return (
              <Item
                key={i}
                title={`Panel ${i + 1}`}
                onRemove={
                  panels.length > 1
                    ? () => setLocal({ ...local, data: { panels: panels.filter((_, k) => k !== i) } })
                    : undefined
                }
              >
                <TextInput path={`${base}.${b}.title`} label="Título" required max={80} counter value={p.title} onChange={(v) => setPanel(i, { title: v })} error={err(`${b}.title`)} />
                <TextInput path={`${base}.${b}.body`} label="Texto" multiline max={600} counter value={p.body} onChange={(v) => setPanel(i, { body: v })} error={err(`${b}.body`)} />
                <div className="grid gap-3 sm:grid-cols-2">
                  <TextInput path={`${base}.${b}.cta_label`} label="Texto del botón" max={40} value={p.cta_label} onChange={(v) => setPanel(i, { cta_label: v })} error={err(`${b}.cta_label`)} />
                  <TextInput path={`${base}.${b}.cta_href`} label="Enlace del botón" mono placeholder="/categoria" value={p.cta_href} onChange={(v) => setPanel(i, { cta_href: v })} error={err(`${b}.cta_href`)} />
                </div>
                <ImageField path={`${base}.${b}.image`} label="Imagen" value={p.image} onChange={(v) => setPanel(i, { image: v })} error={err(`${b}.image`)} />
              </Item>
            );
          })}
          {err("panels") && <span role="alert" className="text-[11px] font-medium text-[var(--color-danger)]">{err("panels")}</span>}
          {panels.length < 2 && (
            <button
              type="button"
              className={secondaryBtn}
              onClick={() =>
                setLocal({
                  ...local,
                  data: {
                    panels: [...panels, { title: "", body: "", cta_label: "", cta_href: "", image: "scene:trazo" }],
                  },
                })
              }
            >
              <Icon name="plus" size={13} />
              Agregar segundo panel
            </button>
          )}
        </>
      );
    }
    if (local.type === "benefits") {
      const items = local.data.items;
      const setItem = (i: number, patch: Partial<(typeof items)[number]>) =>
        setLocal({ ...local, data: { items: items.map((x, k) => (k === i ? { ...x, ...patch } : x)) } });
      return (
        <>
          {items.map((it, i) => {
            const b = `items.${i}`;
            return (
              <Item
                key={i}
                title={`Beneficio ${i + 1}`}
                onRemove={
                  items.length > 1
                    ? () => setLocal({ ...local, data: { items: items.filter((_, k) => k !== i) } })
                    : undefined
                }
              >
                <TextInput path={`${base}.${b}.title`} label="Título" required max={80} counter value={it.title} onChange={(v) => setItem(i, { title: v })} error={err(`${b}.title`)} />
                <TextInput path={`${base}.${b}.detail`} label="Línea de detalle" max={120} counter value={it.detail} onChange={(v) => setItem(i, { detail: v })} error={err(`${b}.detail`)} />
                <div>
                  <div className="mb-1.5 text-[11px] font-semibold text-[var(--color-text-dim)]">Ícono</div>
                  <div role="group" aria-label={`Ícono del beneficio ${i + 1}`} className="flex flex-wrap gap-2">
                    {BENEFIT_ICONS.map((n) => (
                      <button
                        key={n}
                        type="button"
                        aria-pressed={it.icon === n}
                        aria-label={ICON_LABELS[n]}
                        title={ICON_LABELS[n]}
                        onClick={() => setItem(i, { icon: n })}
                        className={cn(
                          "flex h-10 w-10 items-center justify-center rounded-[10px] border transition",
                          it.icon === n
                            ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)] text-[var(--color-accent)]"
                            : "border-[var(--color-border)] text-[var(--color-text)] hover:bg-[var(--color-bg-input)]",
                        )}
                      >
                        <Icon name={ICON_MAP[n]} size={16} />
                      </button>
                    ))}
                  </div>
                </div>
              </Item>
            );
          })}
          {err("items") && <span role="alert" className="text-[11px] font-medium text-[var(--color-danger)]">{err("items")}</span>}
          {items.length < 4 && (
            <button
              type="button"
              className={secondaryBtn}
              onClick={() => setLocal({ ...local, data: { items: [...items, { icon: "star", title: "", detail: "" }] } })}
            >
              <Icon name="plus" size={13} />
              Agregar beneficio ({items.length}/4)
            </button>
          )}
        </>
      );
    }
    if (local.type === "image_grid") {
      const d = local.data;
      const set = (patch: Partial<typeof d>) => setLocal({ ...local, data: { ...d, ...patch } });
      const setItem = (i: number, patch: Partial<(typeof d.items)[number]>) =>
        set({ items: d.items.map((x, k) => (k === i ? { ...x, ...patch } : x)) });
      return (
        <>
          <TextInput path={`${base}.title`} label="Título" required max={80} counter value={d.title} onChange={(v) => set({ title: v })} error={err("title")} />
          <div className="grid gap-3 sm:grid-cols-2">
            <TextInput path={`${base}.link_label`} label="Texto del enlace" max={40} value={d.link_label} onChange={(v) => set({ link_label: v })} error={err("link_label")} />
            <TextInput path={`${base}.link_href`} label="Enlace" mono placeholder="/categoria" value={d.link_href} onChange={(v) => set({ link_href: v })} error={err("link_href")} />
          </div>
          {d.items.map((it, i) => {
            const b = `items.${i}`;
            return (
              <Item
                key={i}
                title={`Imagen ${i + 1}`}
                onRemove={d.items.length > 2 ? () => set({ items: d.items.filter((_, k) => k !== i) }) : undefined}
              >
                <TextInput path={`${base}.${b}.title`} label="Título" required max={80} value={it.title} onChange={(v) => setItem(i, { title: v })} error={err(`${b}.title`)} />
                <TextInput path={`${base}.${b}.href`} label="Enlace" mono placeholder="/categoria/labios" value={it.href} onChange={(v) => setItem(i, { href: v })} error={err(`${b}.href`)} />
                <ImageField path={`${base}.${b}.image`} label="Imagen" value={it.image} onChange={(v) => setItem(i, { image: v })} error={err(`${b}.image`)} />
              </Item>
            );
          })}
          {err("items") && <span role="alert" className="text-[11px] font-medium text-[var(--color-danger)]">{err("items")}</span>}
          {d.items.length < 4 && (
            <button
              type="button"
              className={secondaryBtn}
              onClick={() => set({ items: [...d.items, { image: "scene:crema", title: "", href: "" }] })}
            >
              <Icon name="plus" size={13} />
              Agregar imagen ({d.items.length}/4)
            </button>
          )}
        </>
      );
    }
    if (local.type === "products") {
      const d = local.data;
      const set = (patch: Partial<typeof d>) => setLocal({ ...local, data: { ...d, ...patch } });
      return (
        <>
          <TextInput path={`${base}.title`} label="Título" required max={80} counter value={d.title} onChange={(v) => set({ title: v })} error={err("title")} />
          <RadioOptions
            label="Qué mostrar"
            value={d.mode}
            options={(Object.keys(PRODUCT_MODES) as (keyof typeof PRODUCT_MODES)[]).map((m) => ({
              value: m,
              label: PRODUCT_MODES[m],
            }))}
            onChange={(m) => set({ mode: m, product_ids: m === "manual" ? d.product_ids : [] })}
          />
          <RadioOptions
            label="Cantidad de productos"
            value={d.count}
            options={[
              { value: 4, label: "4 productos" },
              { value: 8, label: "8 productos" },
            ]}
            onChange={(n) => set({ count: n })}
          />
          {d.mode === "manual" && (
            <ProductPicker
              path={`${base}.product_ids`}
              ids={d.product_ids}
              onChange={(ids) => set({ product_ids: ids })}
              error={err("product_ids")}
            />
          )}
        </>
      );
    }
    const d = local.data;
    return (
      <>
        <TextInput path={`${base}.title`} label="Título" required max={80} counter value={d.title} onChange={(v) => setLocal({ ...local, data: { title: v } })} error={err("title")} />
        <p className="text-[12px] text-[var(--color-text-dim)]">
          Muestra todas las categorías de la tienda con su imagen.
        </p>
      </>
    );
  };

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="max-h-[92vh] overflow-y-auto bg-[var(--color-bg-elev)] text-[var(--color-text)] sm:max-w-[640px]">
        <DialogHeader>
          <DialogTitle className="font-grotesk text-[17px]">
            {isNew ? "Nueva sección" : "Editar sección"}: {meta.name}
          </DialogTitle>
          <DialogDescription className="text-[12px] text-[var(--color-text-dim)]">
            {meta.description}
          </DialogDescription>
        </DialogHeader>
        <form id="tienda-section-form" onSubmit={submit} noValidate className="flex flex-col gap-3.5">
          {body()}
        </form>
        <DialogFooter className="mt-2 flex-row gap-2 [&>*]:flex-1">
          <button type="button" onClick={onClose} className={secondaryBtn}>
            Cancelar
          </button>
          <button type="submit" form="tienda-section-form" className={primaryBtn}>
            {isNew ? "Agregar sección" : "Aplicar cambios"}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
