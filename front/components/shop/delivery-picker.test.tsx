import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { DeliveryPicker } from "@/components/shop/delivery-picker";
import type { DeliveryOption } from "@/lib/shop/store-config";

afterEach(cleanup);

const opcion = (parcial: Partial<DeliveryOption>): DeliveryOption => ({
  id: "d1",
  name: "Opción",
  detail: null,
  kind: "shipping",
  pricing: "arrange",
  price: null,
  free_from: null,
  active: true,
  ...parcial,
});

const retiro = opcion({ id: "r", name: "Retiro en Candelaria", kind: "pickup", pricing: "free", detail: "Coordinamos el horario" });
const moto = opcion({ id: "m", name: "Moto", pricing: "fixed", price: 1500, free_from: 10000 });
const pais = opcion({ id: "p", name: "Todo el país", pricing: "arrange" });

const pintar = (props: Partial<React.ComponentProps<typeof DeliveryPicker>> = {}) => {
  const onChange = vi.fn();
  render(
    <DeliveryPicker
      options={[retiro, moto, pais]}
      value=""
      onChange={onChange}
      subtotal={5000}
      error={undefined}
      {...props}
    />,
  );
  return onChange;
};

describe("DeliveryPicker", () => {
  it("lista cada entrega como opción de un grupo de radios, con su detalle", () => {
    pintar();
    expect(screen.getAllByRole("radio")).toHaveLength(3);
    expect(screen.getByRole("radio", { name: /Retiro en Candelaria/ })).toBeInTheDocument();
    expect(screen.getByText("Coordinamos el horario")).toBeInTheDocument();
  });

  it("muestra Gratis, el precio o A coordinar según la entrega", () => {
    pintar();
    expect(screen.getByRole("radio", { name: /Retiro en Candelaria[\s\S]*Gratis/ })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Moto[\s\S]*1\.?500/ })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Todo el país[\s\S]*A coordinar/ })).toBeInTheDocument();
  });

  it.each([
    [9999, /Moto[\s\S]*1\.?500/],
    [10000, /Moto[\s\S]*Gratis/],
    [10001, /Moto[\s\S]*Gratis/],
  ])("con subtotal %d la moto se muestra %s", (subtotal, nombre) => {
    pintar({ subtotal });
    expect(screen.getByRole("radio", { name: nombre })).toBeInTheDocument();
  });

  it("marca la entrega elegida", () => {
    pintar({ value: "m" });
    expect(screen.getByRole("radio", { name: /Moto/ })).toBeChecked();
    expect(screen.getByRole("radio", { name: /Retiro/ })).not.toBeChecked();
  });

  it("al elegir avisa con el id", async () => {
    const onChange = pintar();
    await userEvent.setup().click(screen.getByRole("radio", { name: /Todo el país/ }));
    expect(onChange).toHaveBeenCalledWith("p");
  });

  it("muestra el error", () => {
    pintar({ error: "Elegí una forma de entrega" });
    expect(screen.getByText("Elegí una forma de entrega")).toBeInTheDocument();
  });

  it("sin error no muestra aviso", () => {
    pintar();
    expect(screen.queryByText("Elegí una forma de entrega")).not.toBeInTheDocument();
  });
});
