"use client";

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { api, unwrapError } from "@/lib/api";
import { AdminShell } from "@/components/admin/admin-shell";
import { BannerEditor, DEFAULT_BANNER } from "@/components/admin/banner-editor";
import { LoadError } from "@/components/admin/load-error";
import { SaveBar } from "@/components/admin/save-bar";
import type { BannerConfig } from "@/lib/types";

const QUERY_KEY = ["banner"];

type BannerResponse = { banner: BannerConfig | null };

function sameBanner(a: BannerConfig, b: BannerConfig): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]) as Set<keyof BannerConfig>;
  return [...keys].every((key) => JSON.stringify(a[key]) === JSON.stringify(b[key]));
}

export default function AdminBannerPage() {
  const bannerQ = useQuery({
    queryKey: QUERY_KEY,
    queryFn: async () => {
      const { data } = await api.get<BannerResponse>("/banner");
      return data.banner;
    },
  });

  return (
    <AdminShell title="Banner" subtitle="Lo primero que se ve en la home de la tienda">
      {bannerQ.isPending ? (
        <div className="rounded-2xl border border-[var(--color-border)] bg-[var(--color-bg-card)] p-10 text-center text-sm text-[var(--color-text-dim)]">
          Cargando…
        </div>
      ) : bannerQ.isError ? (
        <LoadError message="No pudimos cargar el banner." onRetry={() => bannerQ.refetch()} />
      ) : (
        <BannerForm saved={bannerQ.data ?? DEFAULT_BANNER} />
      )}
    </AdminShell>
  );
}

function BannerForm({ saved }: { saved: BannerConfig }) {
  const qc = useQueryClient();
  const [form, setForm] = useState(saved);

  const saveMut = useMutation({
    mutationFn: async (banner: BannerConfig) => {
      const { data } = await api.put<{ banner: BannerConfig }>("/banner", { banner });
      return data.banner;
    },
    onSuccess: (banner) => {
      toast.success("Banner guardado");
      qc.setQueryData(QUERY_KEY, banner);
      setForm(banner);
    },
    onError: (err) => toast.error(unwrapError(err)),
  });

  return (
    <div className="flex flex-col gap-4">
      <BannerEditor value={form} onChange={setForm} />
      <SaveBar
        dirty={!sameBanner(form, saved)}
        saving={saveMut.isPending}
        onSave={() => saveMut.mutate(form)}
      />
    </div>
  );
}
