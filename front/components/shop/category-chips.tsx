import Link from "next/link";
import type { Category } from "@/lib/types";

export function CategoryChips({
  categories,
  activeId,
}: {
  categories: Category[];
  activeId?: number | string | null;
}) {
  return (
    <div className="filtros" role="group" aria-label="Filtrar por categoría">
      <Link className="chip" href="/categoria" aria-current={!activeId}>
        Todo
      </Link>
      {categories.map((c) => (
        <Link
          key={c.id}
          className="chip"
          href={`/categoria/${c.slug ?? c.id}`}
          aria-current={String(activeId) === String(c.id)}
        >
          {c.title}
        </Link>
      ))}
    </div>
  );
}
