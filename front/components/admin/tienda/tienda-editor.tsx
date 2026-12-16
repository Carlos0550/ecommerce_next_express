"use client";

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { useRouter } from "next/navigation";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { AxiosError } from "axios";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import { ConfirmDialog } from "@/components/admin/confirm-dialog";
import { Icon } from "@/components/brand";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { normalizeStore, type Store } from "@/lib/shop/store-config";
import { cn } from "@/lib/utils";
import { AppearanceTab, VISIBLE_SWITCH_ID } from "./appearance-tab";
import { DeliveryTab } from "./delivery-tab";
import {
  fieldId,
  sameStore,
  tabOfPath,
  validateStore,
  type StoreIssue,
  type StoreTab,
} from "./draft";
import { primaryBtn, secondaryBtn } from "./fields";
import { HomeTab } from "./home-tab";
import { PreviewPane } from "./preview-pane";

export const STORE_ADMIN_KEY = ["store", "admin"];

const TABS: { id: StoreTab; label: string }[] = [
  { id: "apariencia", label: "Apariencia" },
  { id: "inicio", label: "Inicio" },
  { id: "entregas", label: "Entregas" },
];

function useWide(): boolean {
  return useSyncExternalStore(
    (cb) => {
      const mq = window.matchMedia("(min-width: 1280px)");
      mq.addEventListener("change", cb);
      return () => mq.removeEventListener("change", cb);
    },
    () => window.matchMedia("(min-width: 1280px)").matches,
    () => false,
  );
}

function toMap(issues: StoreIssue[]): Record<string, string> {
  const map: Record<string, string> = {};
  for (const i of issues) if (!(i.path in map)) map[i.path] = i.message;
  return map;
}

export function TiendaEditor({ saved }: { saved: Store }) {
  const qc = useQueryClient();
  const router = useRouter();
  const wide = useWide();
  const [draft, setDraft] = useState<Store>(saved);
  const [prevSaved, setPrevSaved] = useState<Store>(saved);
  if (saved !== prevSaved) {
    setPrevSaved(saved);
    if (sameStore(draft, prevSaved)) setDraft(saved);
  }
  const [tab, setTab] = useState<StoreTab>("apariencia");
  const [attempted, setAttempted] = useState(false);
  const [serverIssues, setServerIssues] = useState<StoreIssue[]>([]);
  const [confirmOff, setConfirmOff] = useState(false);
  const [leaveTo, setLeaveTo] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const bypass = useRef(false);

  const dirty = !sameStore(draft, saved);

  const update = useCallback((next: Store) => {
    setDraft(next);
    setServerIssues([]);
  }, []);

  const issues = useMemo(() => {
    const own = attempted ? validateStore(draft) : [];
    const known = new Set(own.map((i) => `${i.path}|${i.message}`));
    return [...own, ...serverIssues.filter((i) => !known.has(`${i.path}|${i.message}`))];
  }, [attempted, draft, serverIssues]);
  const errors = useMemo(() => toMap(issues), [issues]);

  const tabsWithIssues = new Set(issues.map((i) => tabOfPath(i.path)));

  const goTo = useCallback((path: string) => {
    setTab(tabOfPath(path));
    setTimeout(() => document.getElementById(fieldId(path))?.focus(), 60);
  }, []);

  const saveMut = useMutation({
    mutationFn: async (store: Store) => {
      const { data } = await api.put<{ store: unknown }>("/store", { store });
      const next = normalizeStore(data.store);
      if (!next) throw new Error("invalid_response");
      return next;
    },
    onSuccess: (next, sent) => {
      toast.success("Cambios guardados. Ya se ven en la tienda.");
      qc.setQueryData(STORE_ADMIN_KEY, next);
      setDraft((current) => (sameStore(current, sent) ? next : current));
      setAttempted(false);
      setServerIssues([]);
    },
    onError: (err) => {
      const data = err instanceof AxiosError ? (err.response?.data as { error?: string; details?: unknown }) : null;
      if (data?.error === "invalid_store" && Array.isArray(data.details)) {
        const found = (data.details as { path?: unknown; message?: unknown }[])
          .filter((d) => typeof d.path === "string")
          .map((d) => ({ path: d.path as string, message: String(d.message ?? "Revisá este campo.") }));
        if (found.length > 0) {
          setServerIssues(found);
          goTo(found[0].path);
          toast.error("Revisá los campos marcados.");
          return;
        }
      }
      toast.error(unwrapError(err));
    },
  });

  const trySave = () => {
    const found = validateStore(draft);
    if (found.length > 0) {
      setAttempted(true);
      goTo(found[0].path);
      toast.error("Revisá los campos marcados.");
      return;
    }
    if (saved.visible && !draft.visible) {
      setConfirmOff(true);
      return;
    }
    saveMut.mutate(draft);
  };

  const discard = () => {
    setDraft(saved);
    setAttempted(false);
    setServerIssues([]);
  };

  useEffect(() => {
    if (!dirty) return;
    const onBefore = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };
    window.addEventListener("beforeunload", onBefore);
    return () => window.removeEventListener("beforeunload", onBefore);
  }, [dirty]);

  useEffect(() => {
    if (!dirty) return;
    const onClick = (e: MouseEvent) => {
      if (bypass.current || e.defaultPrevented || e.button !== 0) return;
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
      const a = (e.target as HTMLElement | null)?.closest("a[href]") as HTMLAnchorElement | null;
      if (!a || (a.target && a.target !== "_self")) return;
      const url = new URL(a.href, window.location.href);
      if (url.origin !== window.location.origin) return;
      if (url.pathname === window.location.pathname && url.search === window.location.search) return;
      e.preventDefault();
      e.stopPropagation();
      setLeaveTo(url.pathname + url.search + url.hash);
    };
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, [dirty]);

  const goToSwitch = () => {
    setTab("apariencia");
    setTimeout(() => document.getElementById(VISIBLE_SWITCH_ID)?.focus(), 60);
  };

  const preview = <PreviewPane
      store={draft}
      defaultDevice={wide ? "escritorio" : "celular"}
      onClose={wide ? undefined : () => setPreviewOpen(false)}
    />;

  return (
    <div className="flex flex-col gap-4">
      {!saved.visible && (
        <div
          role="status"
          className="flex flex-wrap items-center gap-3 rounded-2xl border border-[var(--color-warn)] bg-[color-mix(in_srgb,var(--color-warn)_12%,transparent)] px-4 py-3 text-[13px]"
        >
          <div className="min-w-0 flex-1">
            <b className="text-[var(--color-text)]">La tienda está apagada</b>
            <span className="ml-2 text-[var(--color-text-dim)]">
              Las visitantes ven un cartel y no pueden comprar.
            </span>
          </div>
          <button type="button" onClick={goToSwitch} className={secondaryBtn}>
            Ir al interruptor
          </button>
        </div>
      )}

      <div className="grid items-start gap-5 xl:grid-cols-[minmax(0,1fr)_minmax(0,460px)]">
        <div className="flex min-w-0 flex-col gap-4">
          <Tabs value={tab} onValueChange={(v) => setTab(v as StoreTab)} className="gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <TabsList variant="line" aria-label="Secciones de Tienda" className="h-auto flex-wrap gap-1 p-0">
                {TABS.map((t) => (
                  <TabsTrigger
                    key={t.id}
                    value={t.id}
                    className={cn(
                      "h-10 flex-none rounded-[10px] px-4 text-[13px] font-semibold text-[var(--color-text-dim)] after:hidden",
                      "data-[state=active]:bg-[var(--color-accent-soft)] data-[state=active]:text-[var(--color-accent)]",
                    )}
                  >
                    {t.label}
                    {tabsWithIssues.has(t.id) && (
                      <span
                        role="img"
                        aria-label="con errores"
                        className="ml-1.5 h-2 w-2 rounded-full bg-[var(--color-danger)]"
                      />
                    )}
                  </TabsTrigger>
                ))}
              </TabsList>
              {!wide && (
                <button type="button" onClick={() => setPreviewOpen(true)} className={secondaryBtn}>
                  <Icon name="eye" size={14} />
                  Vista previa
                </button>
              )}
            </div>
            <TabsContent value="apariencia">
              <AppearanceTab draft={draft} update={update} errors={errors} />
            </TabsContent>
            <TabsContent value="inicio">
              <HomeTab draft={draft} update={update} errors={errors} issues={issues} />
            </TabsContent>
            <TabsContent value="entregas">
              <DeliveryTab draft={draft} update={update} issues={issues} />
            </TabsContent>
          </Tabs>

          <div className="sticky bottom-3 z-10 flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-elev)]/95 px-4 py-3 shadow-[0_8px_24px_-12px_rgba(0,0,0,0.25)] backdrop-blur">
            <div role="status" className="text-[12px] text-[var(--color-text-dim)]">
              {dirty ? (
                <span className="inline-flex items-center gap-1.5">
                  <span className="h-1.5 w-1.5 rounded-full bg-[var(--color-accent)]" />
                  Cambios sin guardar
                </span>
              ) : (
                "Todo guardado"
              )}
            </div>
            <div className="flex items-center gap-2">
              <button type="button" className={secondaryBtn} disabled={!dirty || saveMut.isPending} onClick={discard}>
                Descartar
              </button>
              <button type="button" className={primaryBtn} disabled={!dirty || saveMut.isPending} onClick={trySave}>
                <Icon name="check" size={14} />
                {saveMut.isPending ? "Guardando…" : "Guardar cambios"}
              </button>
            </div>
          </div>
        </div>

        {wide && (
          <aside
            aria-label="Vista previa de la tienda"
            className="sticky top-0 flex h-[calc(100vh-150px)] min-h-[520px] flex-col rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-3"
          >
            {preview}
          </aside>
        )}
      </div>

      {!wide && (
        <Dialog open={previewOpen} onOpenChange={setPreviewOpen}>
          <DialogContent
            showCloseButton={false}
            className="h-[92vh] max-w-[calc(100%-1rem)] gap-0 bg-[var(--color-bg-elev)] p-3 text-[var(--color-text)] sm:max-w-[900px]"
          >
            <DialogTitle className="sr-only">Vista previa de la tienda</DialogTitle>
            <DialogDescription className="sr-only">
              Así se ve la tienda con los cambios que todavía no guardaste.
            </DialogDescription>
            {previewOpen && preview}
          </DialogContent>
        </Dialog>
      )}

      <ConfirmDialog
        open={confirmOff}
        title="¿Apagar la tienda?"
        description="Las visitantes van a ver un cartel y no van a poder comprar. Podés volver a prenderla cuando quieras. El admin sigue funcionando."
        confirmLabel="Apagar la tienda"
        tone="danger"
        loading={saveMut.isPending}
        onCancel={() => setConfirmOff(false)}
        onConfirm={() => {
          setConfirmOff(false);
          saveMut.mutate(draft);
        }}
      />

      <ConfirmDialog
        open={leaveTo !== null}
        title="¿Salir sin guardar?"
        description="Tenés cambios sin guardar. Si salís ahora, se pierden."
        confirmLabel="Salir sin guardar"
        cancelLabel="Seguir editando"
        tone="danger"
        onCancel={() => setLeaveTo(null)}
        onConfirm={() => {
          const to = leaveTo;
          setLeaveTo(null);
          bypass.current = true;
          if (to) router.push(to);
        }}
      />
    </div>
  );
}
