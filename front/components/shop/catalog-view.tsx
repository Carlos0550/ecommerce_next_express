import Link from "next/link";
import { CategoryChips } from "@/components/shop/category-chips";
import { ProductGridPaginated } from "@/components/shop/product-grid-paginated";
import type { Category, Product } from "@/lib/types";

const PAGE_SIZE = 24;

export function CatalogView({
  title,
  crumb,
  categories,
  activeId,
  products,
  hasMore,
  categoryId,
  query,
}: {
  title: React.ReactNode;
  crumb?: string;
  categories: Category[];
  activeId?: number | string | null;
  products: Product[];
  hasMore: boolean;
  categoryId?: number | string;
  query?: string;
}) {
  return (
    <div className="cont">
      <nav className="mig" aria-label="Ruta">
        <Link href="/">Inicio</Link>
        <span>/</span>
        {crumb ? (
          <>
            <Link href="/categoria">Catálogo</Link>
            <span>/</span>
            <span aria-current="page">{crumb}</span>
          </>
        ) : (
          <span aria-current="page">Catálogo</span>
        )}
      </nav>
      <div className="pg-t">
        <h1>{title}</h1>
      </div>
      <CategoryChips categories={categories} activeId={activeId} />
      {products.length === 0 ? (
        <div className="vacio">
          <h2>No encontramos productos</h2>
          <p>Probá con otra palabra o mirá todo el catálogo.</p>
          <Link className="btn" href="/categoria">
            Ver catálogo
          </Link>
        </div>
      ) : (
        <ProductGridPaginated
          initialProducts={products}
          initialHasMore={hasMore}
          limit={PAGE_SIZE}
          categoryId={categoryId}
          title={query}
        />
      )}
    </div>
  );
}

export { PAGE_SIZE };
