import type { Metadata } from "next";
import { StoreClosed } from "@/components/shop/store-closed";
import { CatalogView, PAGE_SIZE } from "@/components/shop/catalog-view";
import {
  fetchPublicCategories,
  fetchPublicProductsPage,
  fetchStore,
} from "@/lib/shop/server";
import { isStoreOpen } from "@/lib/shop/store-config";

export const revalidate = 60;

type Params = { slug: string };

export async function generateMetadata({
  params,
}: {
  params: Promise<Params>;
}): Promise<Metadata> {
  const { slug } = await params;
  if (!isStoreOpen(await fetchStore())) return { title: "Cinnamon" };
  const categories = await fetchPublicCategories();
  const cat = categories.find((c) => (c.slug && c.slug === slug) || String(c.id) === slug);
  return { title: cat?.title ?? "Catálogo" };
}

export default async function CategoryPage({ params }: { params: Promise<Params> }) {
  const { slug } = await params;
  if (!isStoreOpen(await fetchStore())) return <StoreClosed />;
  const categories = await fetchPublicCategories();
  const cat = categories.find((c) => (c.slug && c.slug === slug) || String(c.id) === slug);
  const page = await fetchPublicProductsPage({
    categoryId: cat?.id,
    limit: PAGE_SIZE,
    page: 1,
  });

  return (
    <CatalogView
      title={cat?.title ?? "Catálogo"}
      crumb={cat?.title}
      categories={categories}
      activeId={cat?.id ?? null}
      products={page.products}
      hasMore={page.hasNextPage}
      categoryId={cat?.id}
    />
  );
}
