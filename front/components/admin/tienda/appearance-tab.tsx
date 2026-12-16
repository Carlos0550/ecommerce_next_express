"use client";

import { Scene } from "@/components/shop/scene";
import { cn } from "@/lib/utils";
import { PALETTES, type Palette, type Store } from "@/lib/shop/store-config";
import { MAX_ANNOUNCEMENT } from "./draft";
import { Card, Switch, TextInput } from "./fields";
import { PALETTE_INFO, SceneScope } from "./scene-scope";

export const VISIBLE_SWITCH_ID = "tienda-visible-switch";

function PaletteMini({ palette }: { palette: Palette }) {
  return (
    <SceneScope palette={palette} className="pointer-events-none block aspect-[4/3] w-full">
      <div
        aria-hidden
        className="flex h-full w-full flex-col"
        style={{ background: "var(--fondo)" }}
      >
        <div style={{ background: "var(--barra)", height: "7%" }} />
        <div className="flex items-center justify-between px-[8%]" style={{ height: "13%" }}>
          <i style={{ width: "16%", height: 2, background: "var(--texto)", opacity: 0.5 }} />
          <b style={{ width: "22%", height: 4, background: "var(--texto)" }} />
          <i style={{ width: "16%", height: 2, background: "var(--texto)", opacity: 0.5 }} />
        </div>
        <div className="flex" style={{ height: "42%" }}>
          <div className="flex flex-1 flex-col justify-center gap-[6%] px-[6%]" style={{ background: "var(--bloque)" }}>
            <u style={{ height: 4, width: "80%", background: "var(--texto)", opacity: 0.7, textDecoration: "none" }} />
            <u style={{ height: 4, width: "55%", background: "var(--texto)", opacity: 0.7, textDecoration: "none" }} />
            <s style={{ height: 6, width: "40%", background: "var(--boton)", textDecoration: "none" }} />
          </div>
          <div className="relative flex-1">
            <Scene image="scene:banner" alt="" sizes="160px" />
          </div>
        </div>
        <div className="flex flex-1 items-center gap-[4%] px-[6%]" style={{ background: "var(--superficie)" }}>
          {[0, 1, 2, 3].map((n) => (
            <span key={n} style={{ flex: 1, height: "60%", background: "var(--e2)" }} />
          ))}
        </div>
      </div>
    </SceneScope>
  );
}

export function AppearanceTab({
  draft,
  update,
  errors,
}: {
  draft: Store;
  update: (next: Store) => void;
  errors: Record<string, string>;
}) {
  const an = draft.announcement;
  const setAn = (patch: Partial<Store["announcement"]>) =>
    update({ ...draft, announcement: { ...an, ...patch } });

  return (
    <div className="flex flex-col gap-4">
      <Card title="Tienda visible">
        <div className="flex items-center gap-3">
          <Switch
            id={VISIBLE_SWITCH_ID}
            checked={draft.visible}
            label="Tienda visible"
            describedBy="tienda-visible-help"
            onChange={(v) => update({ ...draft, visible: v })}
          />
          <div>
            <div className="text-[13px] font-semibold text-[var(--color-text)]">Tienda visible</div>
            <div id="tienda-visible-help" className="text-[12px] text-[var(--color-text-dim)]">
              {draft.visible
                ? "Las visitantes pueden ver la tienda y comprar."
                : "Las visitantes ven un cartel y no pueden comprar. El admin sigue funcionando."}
            </div>
          </div>
        </div>
      </Card>

      <Card
        title="Paleta"
        hint="Elegí los colores de toda la tienda. El diseño no cambia, solo los colores."
      >
        <div role="radiogroup" aria-label="Paleta de la tienda" className="grid gap-3 sm:grid-cols-3">
          {PALETTES.map((p) => {
            const on = draft.palette === p;
            const info = PALETTE_INFO[p];
            return (
              <button
                key={p}
                type="button"
                role="radio"
                aria-checked={on}
                onClick={() => update({ ...draft, palette: p })}
                className={cn(
                  "flex flex-col gap-2.5 rounded-xl border p-2.5 text-left transition",
                  on
                    ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)]"
                    : "border-[var(--color-border)] hover:bg-[var(--color-bg-input)]",
                )}
              >
                <div className="overflow-hidden rounded-md border border-[var(--color-border)]">
                  <PaletteMini palette={p} />
                </div>
                <div className="flex items-center justify-between gap-2 px-0.5">
                  <b className="text-[13px] text-[var(--color-text)]">{info.name}</b>
                  <span className="flex gap-1" aria-hidden>
                    {info.swatches.map((c) => (
                      <i
                        key={c}
                        className="h-3.5 w-3.5 rounded-full border border-[var(--color-border-strong)]"
                        style={{ background: c }}
                      />
                    ))}
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      </Card>

      <Card title="Barra de anuncio" hint="La franja de arriba de todo. Sirve para avisos y promociones.">
        <div className="flex items-center gap-3">
          <Switch
            checked={an.enabled}
            label="Mostrar la barra de anuncio"
            onChange={(v) => setAn({ enabled: v })}
          />
          <span className="text-[13px] text-[var(--color-text)]">Mostrar la barra de anuncio</span>
        </div>
        <div className="grid gap-3.5 md:grid-cols-2">
          <TextInput
            path="announcement.text"
            label="Texto"
            required={an.enabled}
            max={MAX_ANNOUNCEMENT}
            counter
            className="md:col-span-2"
            value={an.text}
            onChange={(v) => setAn({ text: v })}
            error={errors["announcement.text"]}
          />
          <TextInput
            path="announcement.link"
            label="Enlace (opcional)"
            mono
            placeholder="/categoria"
            className="md:col-span-2"
            value={an.link ?? ""}
            onChange={(v) => setAn({ link: v === "" ? null : v })}
            error={errors["announcement.link"]}
          />
        </div>
      </Card>
    </div>
  );
}
