"use client";

import { useRef, useState } from "react";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import { Scene } from "@/components/shop/scene";
import { Icon } from "@/components/brand";
import { SCENE_IDS, sceneFrom } from "@/lib/shop/store-config";
import { cn } from "@/lib/utils";
import { SCENE_LABELS, fieldId } from "./draft";
import { iconBtn, secondaryBtn } from "./fields";
import { SceneScope } from "./scene-scope";

type Upload = { status: "idle" | "uploading" | "error"; progress: number; file: File | null };

export function ImageField({
  path,
  label,
  value,
  onChange,
  error,
  photoOnly = false,
}: {
  path: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  error?: string;
  photoOnly?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [upload, setUpload] = useState<Upload>({ status: "idle", progress: 0, file: null });
  const fileRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);
  const id = fieldId(path);

  const isUrl = /^https?:\/\//i.test(value);
  const sceneId = value ? sceneFrom(value) : null;
  const current = !value
    ? photoOnly
      ? "Sin foto"
      : "Sin imagen"
    : isUrl
      ? "Imagen subida"
      : SCENE_LABELS[sceneId as keyof typeof SCENE_LABELS] ?? "Ilustración";

  const send = async (file: File) => {
    if (!file.type.startsWith("image/")) {
      setUpload({ status: "error", progress: 0, file });
      toast.error("El archivo tiene que ser una imagen.");
      return;
    }
    setUpload({ status: "uploading", progress: 0, file });
    try {
      const fd = new FormData();
      fd.append("file", file);
      const { data } = await api.post<{ success?: boolean; url?: string }>("/store/image", fd, {
        headers: { "Content-Type": "multipart/form-data" },
        onUploadProgress: (e) => {
          if (e.total) {
            setUpload((u) => ({ ...u, progress: Math.round((e.loaded / e.total!) * 100) }));
          }
        },
      });
      if (!data.url) throw new Error("upload_failed");
      onChange(data.url);
      setUpload({ status: "idle", progress: 0, file: null });
      setOpen(false);
    } catch (err) {
      setUpload({ status: "error", progress: 0, file });
      toast.error(unwrapError(err));
    }
  };

  const uploading = upload.status === "uploading";

  return (
    <div className="flex flex-col">
      <div className="mb-1.5 text-[11px] font-semibold text-[var(--color-text-dim)]">
        {label}
        <span className="ml-1 font-normal text-[var(--color-text-muted)]">
          {photoOnly ? "opcional" : "obligatorio"}
        </span>
      </div>
      <div
        className={cn(
          "rounded-xl border bg-[var(--color-bg-input)] p-2.5",
          error ? "border-[var(--color-danger)]" : "border-[var(--color-border)]",
        )}
      >
        <div className="flex items-center gap-3">
          <div className="h-14 w-14 shrink-0 overflow-hidden rounded-lg border border-[var(--color-border)]">
            {value ? (
              <SceneScope className="h-full w-full">
                <Scene image={value} alt="" sizes="56px" />
              </SceneScope>
            ) : (
              <div className="flex h-full w-full items-center justify-center text-[var(--color-text-dim)]">
                <Icon name="image" size={18} />
              </div>
            )}
          </div>
          <div className="min-w-0 flex-1 text-[12px]">
            <div className="truncate font-semibold text-[var(--color-text)]">{current}</div>
            <div className="text-[11px] text-[var(--color-text-dim)]">
              {isUrl
                ? "Foto subida"
                : photoOnly
                  ? "El banner muestra solo el texto"
                  : "Ilustración de la tienda"}
            </div>
          </div>
          {!photoOnly && (
            <button
              id={id}
              type="button"
              aria-expanded={open}
              aria-describedby={error ? `${id}-error` : undefined}
              onClick={() => setOpen((o) => !o)}
              className={secondaryBtn}
            >
              {open ? "Cerrar" : "Cambiar"}
            </button>
          )}
          {photoOnly && value && (
            <button type="button" disabled={uploading} onClick={() => onChange("")} className={secondaryBtn}>
              Quitar foto
            </button>
          )}
        </div>

        {(open || photoOnly) && (
          <div className="mt-3 border-t border-[var(--color-border)] pt-3">
            {!photoOnly && (
              <div
                role="group"
                aria-label={`${label}: ilustraciones`}
                className="grid grid-cols-3 gap-2 sm:grid-cols-4"
              >
                {SCENE_IDS.map((s) => {
                  const on = value === `scene:${s}`;
                  return (
                    <button
                      key={s}
                      type="button"
                      aria-pressed={on}
                      onClick={() => {
                        onChange(`scene:${s}`);
                        setOpen(false);
                      }}
                      className={cn(
                        "flex flex-col gap-1 rounded-lg border p-1 text-left transition",
                        on
                          ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)]"
                          : "border-[var(--color-border)] hover:bg-[var(--color-bg-card)]",
                      )}
                    >
                      <div className="aspect-[4/3] w-full overflow-hidden rounded-md">
                        <SceneScope className="h-full w-full">
                          <Scene image={`scene:${s}`} alt="" sizes="120px" />
                        </SceneScope>
                      </div>
                      <span className="truncate px-0.5 text-[10px] font-medium text-[var(--color-text)]">
                        {SCENE_LABELS[s]}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}

            <div
              onDragOver={(e) => {
                e.preventDefault();
                setDragging(true);
              }}
              onDragLeave={() => setDragging(false)}
              onDrop={(e) => {
                e.preventDefault();
                setDragging(false);
                const f = e.dataTransfer.files?.[0];
                if (f) void send(f);
              }}
              className={cn(
                "flex flex-wrap items-center gap-3 rounded-lg border border-dashed p-3 text-[12px]",
                dragging
                  ? "border-[var(--color-accent)] bg-[var(--color-accent-soft)]"
                  : "border-[var(--color-border-strong)]",
                !photoOnly && "mt-3",
              )}
            >
              <input
                ref={fileRef}
                type="file"
                accept="image/*"
                className="sr-only"
                tabIndex={-1}
                aria-label={`${label}: elegir archivo`}
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = "";
                  if (f) void send(f);
                }}
              />
              <button
                id={photoOnly ? id : undefined}
                type="button"
                disabled={uploading}
                aria-describedby={photoOnly && error ? `${id}-error` : undefined}
                onClick={() => fileRef.current?.click()}
                className={secondaryBtn}
              >
                <Icon name="upload" size={14} />
                Subir una foto
              </button>
              <div className="min-w-0 flex-1 text-[11px] text-[var(--color-text-dim)]">
                {uploading ? (
                  <div role="status">
                    <div>Subiendo {upload.file?.name}… {upload.progress}%</div>
                    <div
                      role="progressbar"
                      aria-label="Progreso de la subida"
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-valuenow={upload.progress}
                      className="mt-1 h-1.5 overflow-hidden rounded-full bg-[var(--color-border)]"
                    >
                      <div
                        className="h-full bg-[var(--color-accent)] transition-all"
                        style={{ width: `${upload.progress}%` }}
                      />
                    </div>
                  </div>
                ) : upload.status === "error" ? (
                  <span className="flex flex-wrap items-center gap-2 text-[var(--color-danger)]">
                    No se pudo subir {upload.file?.name}.
                    <button
                      type="button"
                      onClick={() => upload.file && void send(upload.file)}
                      className={cn(iconBtn, "w-auto px-2.5 text-[11px] font-semibold")}
                    >
                      Reintentar
                    </button>
                  </span>
                ) : (
                  "O arrastrá una imagen acá. JPG, PNG o WEBP."
                )}
              </div>
            </div>
          </div>
        )}
      </div>
      {error && (
        <span id={`${id}-error`} role="alert" className="mt-1 text-[11px] font-medium text-[var(--color-danger)]">
          {error}
        </span>
      )}
    </div>
  );
}
