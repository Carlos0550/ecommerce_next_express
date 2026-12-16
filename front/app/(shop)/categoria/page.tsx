import { StoreClosed } from "@/components/shop/store-closed";
import { CatalogView, PAGE_SIZE } from "@/components/shop/catalog-view";
import {
  fetchPublicCategories,
  fetchPublicProductsPage,
  fetchStore,
} from "@/lib/shop/server";
import { isStoreOpen } from "@/lib/shop/store-config";

export const metadata = { title: "Catálogo" };
export const revalidate = 60;

export default async function CatalogPage({
  searchParams,
}: {
  searchParams: Promise<{ q?: string }>;
}) {
  const { q } = await searchParams;
  if (!isStoreOpen(await fetchStore())) return <StoreClosed />;
  const query = q?.trim() ?? "";
  const [categories, page] = await Promise.all([
    fetchPublicCategories(),
    fetchPublicProductsPage({ limit: PAGE_SIZE, page: 1, title: query || undefined }),
  ]);

  return (
    <CatalogView
      title={
        query ? (
          <>
            Resultados para <em>“{query}”</em>
          </>
        ) : (
          "Catálogo"
        )
      }
      categories={categories}
      products={page.products}
      hasMore={page.hasNextPage}
      query={query || undefined}
    />
  );
}
