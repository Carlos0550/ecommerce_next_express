import { ShopChrome } from "@/components/shop/shop-chrome";
import { ShopScope } from "@/components/shop/shop-scope";
import { fetchPublicCategories, fetchStore } from "@/lib/shop/server";
import { DEFAULT_STORE, isPalette, isStoreOpen } from "@/lib/shop/store-config";

export default async function ShopLayout({ children }: { children: React.ReactNode }) {
  const [fetched, categories] = await Promise.all([fetchStore(), fetchPublicCategories()]);
  const store = fetched ?? DEFAULT_STORE;
  const closed = !isStoreOpen(fetched);

  return (
    <ShopScope palette={isPalette(store.palette) ? store.palette : DEFAULT_STORE.palette}>
      <ShopChrome
        closed={closed}
        announcement={store.announcement ?? DEFAULT_STORE.announcement}
        categories={closed ? [] : categories}
        deliveryOptions={store.delivery_options ?? []}
      >
        {children}
      </ShopChrome>
    </ShopScope>
  );
}
