import { deliveryPriceLabel, type DeliveryOption } from "@/lib/shop/store-config";
import { formatARS } from "@/lib/utils";

export function DeliveryPicker({
  options,
  value,
  onChange,
  subtotal,
  error,
}: {
  options: DeliveryOption[];
  value: string;
  onChange: (id: string) => void;
  subtotal: number;
  error?: string;
}) {
  return (
    <>
      <div role="radiogroup" aria-label="Opciones de entrega" aria-describedby={error ? "e-entrega" : undefined}>
        {options.map((o) => {
          const nota = o.pricing === "fixed" && o.free_from ? `Gratis desde ${formatARS(o.free_from)}` : "";
          const detail = [o.detail, nota].filter(Boolean).join(" · ");
          return (
            <label className="opcion" key={o.id}>
              <input
                type="radio"
                name="entrega"
                value={o.id}
                checked={value === o.id}
                onChange={() => onChange(o.id)}
              />
              <span>
                <b>{o.name}</b>
                {detail && <small>{detail}</small>}
              </span>
              <span className="pr">{deliveryPriceLabel(o, subtotal, formatARS)}</span>
            </label>
          );
        })}
      </div>
      {error && (
        <p className="err" id="e-entrega" role="alert">
          {error}
        </p>
      )}
    </>
  );
}
