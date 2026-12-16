import "./tienda.css";
import { SHOP_FONT_CLASS } from "@/lib/shop/fonts";
import type { Palette } from "@/lib/shop/store-config";

export function ShopScope({
  palette,
  children,
}: {
  palette?: Palette;
  children: React.ReactNode;
}) {
  return (
    <div className={`tienda ${SHOP_FONT_CLASS}`} data-paleta={palette}>
      {children}
    </div>
  );
}
