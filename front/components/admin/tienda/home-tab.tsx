"use client";

import { useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ConfirmDialog } from "@/components/admin/confirm-dialog";
import { Icon } from "@/components/brand";
import { cn } from "@/lib/utils";
import type { Store, StoreSection } from "@/lib/shop/store-config";
import {
  MAX_SECTIONS,
  duplicateSection,
  moveItem,
  newSection,
  type SectionType,
  type StoreIssue,
} from "./draft";
import { Card, EmptyState, Switch, TextInput, iconBtn, primaryBtn } from "./fields";
import { ImageField } from "./image-field";
import { SectionDialog } from "./section-dialog";
import { SECTION_META, SECTION_TYPES, summarize } from "./section-meta";

type Editing = { index: number; section: StoreSection; isNew: boolean } | null;

export function HomeTab({
  draft,
  update,
  errors,
  issues,
}: {
  draft: Store;
  update: (next: Store) => void;
  errors: Record<string, string>;
  issues: StoreIssue[];
}) {
  const [picking, setPicking] = useState(false);
  const [editing, setEditing] = useState<Editing>(null);
  const [deleting, setDeleting] = useState<number | null>(null);
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);

  const banner = draft.banner;
  const setBanner = (patch: Partial<Store["banner"]>) =>
    update({ ...draft, banner: { ...banner, ...patch } });
  const sections = draft.sections;
  const setSections = (next: StoreSection[]) => update({ ...draft, sections: next });
  const atMax = sections.length >= MAX_SECTIONS;

  const issuesOf = (index: number) =>
    issues.filter((i) => i.path.startsWith(`sections.${index}.`) || i.path === `sections.${index}`);
  const errorMap = (index: number) =>
    Object.fromEntries(issuesOf(index).map((i) => [i.path, i.message]));

  const add = (type: SectionType) => {
    setPicking(false);
    setEditing({ index: sections.length, section: newSection(type), isNew: true });
  };

  const apply = (section: StoreSection) => {
    if (!editing) return;
    if (editing.isNew) setSections([...sections, section]);
    else setSections(sections.map((s, i) => (i === editing.index ? section : s)));
    setEditing(null);
  };

  const addButton = (
    <button type="button" className={primaryBtn} disabled={atMax} onClick={() => setPicking(true)}>
      <Icon name="plus" size={13} />
      Agregar sección
    </button>
  );

  return (
    <div className="flex flex-col gap-4">
      <Card title="Banner principal" hint="Lo primero que se ve en el inicio. Sin foto, se muestra solo el texto.">
        <div className="flex items-center gap-3">
          <Switch
            checked={banner.enabled}
            label="Mostrar el banner"
            onChange={(v) => setBanner({ enabled: v })}
          />
          <span className="text-[13px] text-[var(--color-text)]">Mostrar el banner</span>
        </div>
        <div className="grid gap-3.5 md:grid-cols-2">
          <TextInput path="banner.eyebrow" label="Texto chico" max={80} counter value={banner.eyebrow} onChange={(v) => setBanner({ eyebrow: v })} error={errors["banner.eyebrow"]} />
          <TextInput path="banner.cta_label" label="Texto del botón" max={40} value={banner.cta_label} onChange={(v) => setBanner({ cta_label: v })} error={errors["banner.cta_label"]} />
          <TextInput path="banner.title_main" label="Título, primera parte" required={banner.enabled} max={80} counter value={banner.title_main} onChange={(v) => setBanner({ title_main: v })} error={errors["banner.title_main"]} />
          <TextInput path="banner.title_accent" label="Título, segunda parte (itálica)" max={80} counter value={banner.title_accent} onChange={(v) => setBanner({ title_accent: v })} error={errors["banner.title_accent"]} />
          <TextInput path="banner.subtitle" label="Bajada" multiline max={600} counter className="md:col-span-2" value={banner.subtitle} onChange={(v) => setBanner({ subtitle: v })} error={errors["banner.subtitle"]} />
          <TextInput path="banner.cta_href" label="Enlace del botón" mono placeholder="/categoria" className="md:col-span-2" value={banner.cta_href} onChange={(v) => setBanner({ cta_href: v })} error={errors["banner.cta_href"]} />
          <div className="md:col-span-2">
            <ImageField path="banner.image" label="Foto del banner" photoOnly value={banner.image} onChange={(v) => setBanner({ image: v })} error={errors["banner.image"]} />
          </div>
        </div>
      </Card>

      <Card
        title="Secciones del inicio"
        hint={`Se muestran en este orden debajo del banner (${sections.length}/${MAX_SECTIONS}). Arrastralas o usá las flechas.`}
        action={sections.length > 0 ? addButton : undefined}
      >
        {errors.sections && (
          <span role="alert" className="text-[12px] font-medium text-[var(--color-danger)]">
            {errors.sections}
          </span>
        )}
        {sections.length === 0 ? (
          <EmptyState
            title="Tu inicio no tiene secciones"
            text="Agregá la primera para que debajo del banner se vea algo: textos, imágenes, beneficios o productos."
            actionLabel="Agregar la primera sección"
            onAction={() => setPicking(true)}
          />
        ) : (
          <ol className="flex flex-col gap-2">
            {sections.map((s, i) => {
              const meta = SECTION_META[s.type];
              const own = issuesOf(i);
              return (
                <li
                  key={s.id}
                  draggable
                  onDragStart={() => setDragFrom(i)}
                  onDragEnd={() => {
                    setDragFrom(null);
                    setDragOver(null);
                  }}
                  onDragOver={(e) => {
                    if (dragFrom === null) return;
                    e.preventDefault();
                    setDragOver(i);
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    if (dragFrom !== null && dragFrom !== i) setSections(moveItem(sections, dragFrom, i));
                    setDragFrom(null);
                    setDragOver(null);
                  }}
                  className={cn(
                    "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl border bg-[var(--color-bg-input)] px-3 py-2.5",
                    own.length ? "border-[var(--color-danger)]" : "border-[var(--color-border)]",
                    s.hidden && "opacity-60",
                    dragOver === i && dragFrom !== i && "outline outline-2 outline-[var(--color-accent)]",
                    dragFrom === i && "opacity-40",
                  )}
                >
                  <span aria-hidden className="cursor-grab text-[var(--color-text-dim)]">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
                      <circle cx="9" cy="6" r="1.4" /><circle cx="15" cy="6" r="1.4" />
                      <circle cx="9" cy="12" r="1.4" /><circle cx="15" cy="12" r="1.4" />
                      <circle cx="9" cy="18" r="1.4" /><circle cx="15" cy="18" r="1.4" />
                    </svg>
                  </span>
                  <div className="min-w-0 flex-1 basis-40">
                    <div className="flex items-center gap-2 text-[13px] font-semibold text-[var(--color-text)]">
                      {meta.name}
                      {s.hidden && (
                        <span className="rounded bg-[var(--color-bg-card)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--color-text-dim)]">
                          Oculta
                        </span>
                      )}
                    </div>
                    <div className="truncate text-[12px] text-[var(--color-text-dim)]">
                      {summarize(s) || "Sin título"}
                    </div>
                    {own.length > 0 && (
                      <div role="alert" className="mt-0.5 text-[11px] font-medium text-[var(--color-danger)]">
                        {own[0].message}
                        {own.length > 1 && ` (y ${own.length - 1} más)`}
                      </div>
                    )}
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <button type="button" className={iconBtn} disabled={i === 0} aria-label={`Subir ${meta.name} ${i + 1}`} onClick={() => setSections(moveItem(sections, i, i - 1))}>
                      <Icon name="chevronUp" size={14} />
                    </button>
                    <button type="button" className={iconBtn} disabled={i === sections.length - 1} aria-label={`Bajar ${meta.name} ${i + 1}`} onClick={() => setSections(moveItem(sections, i, i + 1))}>
                      <Icon name="chevronDown" size={14} />
                    </button>
                    <button
                      type="button"
                      className={iconBtn}
                      aria-pressed={s.hidden}
                      aria-label={`${s.hidden ? "Mostrar" : "Ocultar"} ${meta.name} ${i + 1}`}
                      onClick={() => setSections(sections.map((x, k) => (k === i ? { ...x, hidden: !x.hidden } : x)))}
                    >
                      <Icon name="eye" size={14} className={s.hidden ? "opacity-40" : undefined} />
                    </button>
                    <button
                      type="button"
                      className={iconBtn}
                      disabled={atMax}
                      aria-label={`Duplicar ${meta.name} ${i + 1}`}
                      onClick={() => {
                        const copy = [...sections];
                        copy.splice(i + 1, 0, duplicateSection(s));
                        setSections(copy);
                      }}
                    >
                      <Icon name="copy" size={14} />
                    </button>
                    <button type="button" className={iconBtn} aria-label={`Editar ${meta.name} ${i + 1}`} onClick={() => setEditing({ index: i, section: s, isNew: false })}>
                      <Icon name="edit" size={14} />
                    </button>
                    <button type="button" className={cn(iconBtn, "hover:text-[var(--color-danger)]")} aria-label={`Borrar ${meta.name} ${i + 1}`} onClick={() => setDeleting(i)}>
                      <Icon name="trash" size={14} />
                    </button>
                  </div>
                </li>
              );
            })}
          </ol>
        )}
        {atMax && (
          <p className="text-[12px] text-[var(--color-text-dim)]">
            Llegaste al máximo de {MAX_SECTIONS} secciones.
          </p>
        )}
      </Card>

      <Dialog open={picking} onOpenChange={setPicking}>
        <DialogContent className="max-h-[92vh] overflow-y-auto bg-[var(--color-bg-elev)] text-[var(--color-text)] sm:max-w-[640px]">
          <DialogHeader>
            <DialogTitle className="font-grotesk text-[17px]">Agregar una sección</DialogTitle>
            <DialogDescription className="text-[12px] text-[var(--color-text-dim)]">
              Elegí qué tipo de sección querés sumar al inicio.
            </DialogDescription>
          </DialogHeader>
          <div className="grid gap-2.5 sm:grid-cols-2">
            {SECTION_TYPES.map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => add(t)}
                className="flex flex-col gap-1.5 rounded-xl border border-[var(--color-border)] p-3 text-left transition hover:border-[var(--color-accent)] hover:bg-[var(--color-bg-input)]"
              >
                <svg viewBox="0 0 120 72" aria-hidden focusable="false" className="h-14 w-full text-[var(--color-accent)]" dangerouslySetInnerHTML={{ __html: SECTION_META[t].mini }} />
                <b className="text-[13px] text-[var(--color-text)]">{SECTION_META[t].name}</b>
                <span className="text-[11px] text-[var(--color-text-dim)]">{SECTION_META[t].description}</span>
              </button>
            ))}
          </div>
        </DialogContent>
      </Dialog>

      {editing && (
        <SectionDialog
          key={editing.section.id}
          open
          section={editing.section}
          index={editing.index}
          isNew={editing.isNew}
          externalErrors={editing.isNew ? {} : errorMap(editing.index)}
          onApply={apply}
          onClose={() => setEditing(null)}
        />
      )}

      <ConfirmDialog
        open={deleting !== null}
        title="¿Borrar esta sección?"
        description={
          deleting !== null && sections[deleting]
            ? `Se saca «${SECTION_META[sections[deleting].type].name}» del inicio cuando guardes los cambios.`
            : undefined
        }
        confirmLabel="Borrar"
        tone="danger"
        onCancel={() => setDeleting(null)}
        onConfirm={() => {
          if (deleting !== null) setSections(sections.filter((_, i) => i !== deleting));
          setDeleting(null);
        }}
      />
    </div>
  );
}
