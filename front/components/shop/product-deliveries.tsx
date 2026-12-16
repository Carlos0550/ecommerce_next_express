import { ShopIcon } from "@/components/shop/shop-icon";
import { deliveryPriceLabel, type DeliveryOption } from "@/lib/shop/store-config";
import { formatARS } from "@/lib/utils";

export function ProductDeliveries({ options }: { options: DeliveryOption[] }) {
  const active = options.filter((o) => o.active !== false);

  return (
    <div className="entrega" aria-label="Datos de entrega">
      {active.length === 0 ? (
        <div className="entrega-i">
          <ShopIcon name="truck" />
          <div>
            <b>Entrega a coordinar</b>
            <small>Nos ponemos de acuerdo cuando confirmes la compra</small>
          </div>
          <span className="pr" />
        </div>
      ) : (
        active.map((o) => {
          const nota =
            o.pricing === "fixed" && o.free_from ? `Gratis desde ${formatARS(o.free_from)}` : o.detail;
          return (
            <div className="entrega-i" key={o.id}>
              <ShopIcon name={o.kind === "pickup" ? "store" : "truck"} />
              <div>
                <b>{o.name}</b>
                {nota && <small>{nota}</small>}
              </div>
              <span className="pr">{o.pricing === "fixed" ? formatARS(o.price ?? 0) : deliveryPriceLabel(o, 0, formatARS)}</span>
            </div>
          );
        })
      )}
    </div>
  );
}
