import { ShopScope } from "@/components/shop/shop-scope";
import { fetchStore } from "@/lib/shop/server";
import { isPalette, DEFAULT_STORE } from "@/lib/shop/store-config";

export async function StoreScope({ children }: { children: React.ReactNode }) {
  const store = await fetchStore();
  const palette = isPalette(store?.palette) ? store.palette : DEFAULT_STORE.palette;
  return <ShopScope palette={palette}>{children}</ShopScope>;
}
