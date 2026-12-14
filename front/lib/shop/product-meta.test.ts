import { describe, expect, it } from "vitest";
import { productMetaDescription } from "@/lib/shop/product-meta";

describe("productMetaDescription", () => {
  it.each([
    ["Remera lisa", "15000", "Cinnamon", "Remera lisa — $ 15.000 en Cinnamon"],
    ["Labial", 1234.5, "Tienda", "Labial — $ 1.234,5 en Tienda"],
    ["Gratis", "0", "Tienda", "Gratis — $ 0 en Tienda"],
  ])("%j a %j en %j", (title, price, negocio, esperado) => {
    expect(productMetaDescription(title, price, negocio)).toBe(esperado);
  });

  it.each([[null], [undefined], [""], ["   "]])(
    "sin nombre de negocio %j no agrega ' en '",
    (negocio) => {
      expect(productMetaDescription("Labial", "10", negocio)).toBe("Labial — $ 10");
    }
  );

  it("recorta el nombre del negocio", () => {
    expect(productMetaDescription("Labial", "10", "  Cinnamon ")).toBe(
      "Labial — $ 10 en Cinnamon"
    );
  });
});
