import { StoreClosed } from "@/components/shop/store-closed";
import { HomeView } from "@/components/shop/home/home-view";
import { fetchPublicCategories, fetchStore, loadHomeProducts } from "@/lib/shop/server";
import { DEFAULT_STORE } from "@/lib/shop/store-config";

export const revalidate = 10;

export default async function ShopHome() {
  const store = (await fetchStore()) ?? DEFAULT_STORE;
  if (store.visible === false) return <StoreClosed />;
  const [categories, products] = await Promise.all([
    fetchPublicCategories(),
    loadHomeProducts(store),
  ]);

  return <HomeView store={store} categories={categories} products={products} />;
}
