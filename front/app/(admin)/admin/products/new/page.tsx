import { Suspense } from "react";
import Link from "next/link";
import { ArrowLeft } from "lucide-react";
import { AdminShell } from "@/components/admin/admin-shell";
import { ProductUpload } from "@/components/admin/product-upload";

export default function NewProductPage() {
  return (
    <AdminShell
      title="Agregar productos"
      subtitle="Sirve igual para 1 que para 80."
      actions={
        <Link
          href="/admin/products"
          className="inline-flex h-9 items-center gap-2 rounded-[10px] border border-[var(--color-border)] bg-[var(--color-bg-card)] px-3 text-[12px] font-medium text-[var(--color-text)] hover:bg-[var(--color-bg-input)]"
        >
          <ArrowLeft size={14} />
          Volver al listado
        </Link>
      }
    >
      <Suspense fallback={null}>
        <ProductUpload />
      </Suspense>
    </AdminShell>
  );
}
