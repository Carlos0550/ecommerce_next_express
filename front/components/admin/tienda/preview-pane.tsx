"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "@/components/brand";
import { cn } from "@/lib/utils";
import type { Store } from "@/lib/shop/store-config";

type Device = "escritorio" | "celular";

const WIDTHS: Record<Device, number> = { escritorio: 1280, celular: 390 };

export function PreviewPane({
  store,
  onClose,
  defaultDevice = "escritorio",
}: {
  store: Store;
  onClose?: () => void;
  defaultDevice?: Device;
}) {
  const [device, setDevice] = useState<Device>(defaultDevice);
  const [ready, setReady] = useState(false);
  const [mode, setMode] = useState<"cartel" | "tienda">("cartel");
  const shown = useMemo(
    () => (!store.visible && mode === "tienda" ? { ...store, visible: true } : store),
    [store, mode],
  );
  const [box, setBox] = useState({ w: 0, h: 0 });
  const frameRef = useRef<HTMLIFrameElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onMessage = (e: MessageEvent) => {
      if (e.origin !== window.location.origin) return;
      if (e.source !== frameRef.current?.contentWindow) return;
      const data = e.data as { type?: unknown } | null;
      if (data && typeof data === "object" && data.type === "cinnamon:vista-previa-lista") {
        setReady(true);
      }
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  useEffect(() => {
    if (!ready) return;
    frameRef.current?.contentWindow?.postMessage(
      { type: "cinnamon:vista-previa", store: shown },
      window.location.origin,
    );
  }, [ready, shown]);

  useEffect(() => {
    const el = bodyRef.current;
    if (!el) return;
    const measure = () => setBox({ w: el.clientWidth, h: el.clientHeight });
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const logical = WIDTHS[device];
  const scale = box.w > 0 ? Math.min(1, box.w / logical) : 1;
  const left = Math.max(0, (box.w - logical * scale) / 2);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between gap-2 pb-2.5">
        <b className="font-grotesk text-[13px] text-[var(--color-text)]">Vista previa</b>
        <div className="flex flex-wrap items-center justify-end gap-2">
          {!store.visible && (
            <div role="group" aria-label="Qué mostrar" className="inline-flex rounded-[10px] border border-[var(--color-border)] p-0.5">
              {(["cartel", "tienda"] as const).map((m) => (
                <button
                  key={m}
                  type="button"
                  aria-pressed={mode === m}
                  onClick={() => setMode(m)}
                  className={cn(
                    "h-8 rounded-[8px] px-3 text-[12px] font-semibold transition",
                    mode === m
                      ? "bg-[var(--color-bg-elev)] text-[var(--color-text)] shadow-sm"
                      : "text-[var(--color-text-dim)] hover:text-[var(--color-text)]",
                  )}
                >
                  {m === "cartel" ? "Cartel" : "Tienda"}
                </button>
              ))}
            </div>
          )}
          <div role="group" aria-label="Dispositivo" className="inline-flex rounded-[10px] border border-[var(--color-border)] p-0.5">
            {(["escritorio", "celular"] as const).map((d) => (
              <button
                key={d}
                type="button"
                aria-pressed={device === d}
                onClick={() => setDevice(d)}
                className={cn(
                  "h-8 rounded-[8px] px-3 text-[12px] font-semibold capitalize transition",
                  device === d
                    ? "bg-[var(--color-bg-elev)] text-[var(--color-text)] shadow-sm"
                    : "text-[var(--color-text-dim)] hover:text-[var(--color-text)]",
                )}
              >
                {d === "escritorio" ? "Escritorio" : "Celular"}
              </button>
            ))}
          </div>
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              aria-label="Cerrar vista previa"
              className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--color-border)] hover:bg-[var(--color-bg-input)]"
            >
              <Icon name="close" size={14} />
            </button>
          )}
        </div>
      </div>
      <div
        ref={bodyRef}
        className="relative min-h-[420px] flex-1 overflow-hidden rounded-xl border border-[var(--color-border)] bg-white"
      >
        <iframe
          ref={frameRef}
          title="Vista previa de la tienda"
          src="/vista-previa"
          className="absolute top-0 border-0 bg-white"
          style={{
            width: logical,
            height: box.h > 0 ? box.h / scale : "100%",
            left,
            transform: `scale(${scale})`,
            transformOrigin: "top left",
          }}
        />
      </div>
    </div>
  );
}
