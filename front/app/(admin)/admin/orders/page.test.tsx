import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import AdminOrdersPage from "./page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/orders",
  useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const base = {
  id: "ord-1",
  status: "PENDING",
  payment_method: "CASH",
  total: "11500.00",
  subtotal: "10000.00",
  buyer_email: "ana@example.com",
  buyer_name: "Ana Paz",
  buyer_phone: "123",
  buyer_street: "Calle 1",
  buyer_city: "Candelaria",
  buyer_postal_code: "3308",
  buyer_province: null,
  created_at: "2026-01-02T10:00:00Z",
  items: [{ id: "p1", title: "Labial", price: 10000, quantity: 1 }],
};

function montar(order: object) {
  vi.spyOn(api, "get").mockResolvedValue({
    data: { ok: true, orders: [order], pagination: { total: 1, page: 1, limit: 20, totalPages: 1 } },
  });
  renderConProviders(<AdminOrdersPage />);
}

async function tarjeta() {
  const nombre = await screen.findByText("Ana Paz");
  return within(nombre.closest("div.rounded-2xl") as HTMLElement);
}

describe("Órdenes del admin con entrega", () => {
  it.each([
    ["envío con costo", { name: "Envío en la zona", kind: "shipping", pricing: "fixed", cost: "1500.00" }, /1\.500/],
    ["envío gratis", { name: "Envío a todo el país", kind: "shipping", pricing: "free", cost: "0.00" }, /Gratis/],
    ["envío a coordinar", { name: "Envío en la zona", kind: "shipping", pricing: "arrange", cost: "0.00" }, /A coordinar/],
  ])("muestra nombre y costo de %s, con subtotal y total", async (_n, delivery, costo) => {
    montar({ ...base, delivery });
    const t = await tarjeta();
    expect(t.getByText(new RegExp(`${delivery.name} · .*${costo.source}`))).toBeInTheDocument();
    expect(t.getByText(/subtotal .*10\.000/)).toBeInTheDocument();
    expect(t.getByText(/11\.500/)).toBeInTheDocument();
  });

  it("con retiro no muestra dirección vacía", async () => {
    montar({
      ...base,
      buyer_street: null,
      buyer_city: null,
      buyer_postal_code: null,
      delivery: { name: "Retiro en Candelaria", kind: "pickup", pricing: "free", cost: "0.00" },
    });
    const t = await tarjeta();
    expect(t.getByText(/Retiro en Candelaria · Gratis/)).toBeInTheDocument();
    expect(t.queryByText("Dirección")).not.toBeInTheDocument();
  });

  it("un pedido viejo sin entrega se muestra como hoy", async () => {
    montar({ ...base, delivery: null });
    const t = await tarjeta();
    expect(t.getByText("Calle 1")).toBeInTheDocument();
    expect(t.getByText("Dirección")).toBeInTheDocument();
    expect(t.queryByText(/A coordinar/)).not.toBeInTheDocument();
  });

  it.each([
    ["con costo", { name: "Envío en la zona", kind: "shipping", pricing: "fixed", cost: "1500.00" }, /(?<![\d.])1\.500/],
    ["a coordinar", { name: "Envío en la zona", kind: "shipping", pricing: "arrange", cost: "0.00" }, /A coordinar/],
  ])("el detalle de ítems muestra subtotal, entrega %s y total", async (_n, delivery, costo) => {
    montar({ ...base, delivery });
    const t = await tarjeta();
    await userEvent.setup().click(t.getByRole("button", { name: /Ver items/ }));
    const d = within(await screen.findByRole("dialog"));
    expect(d.getByText("Subtotal")).toBeInTheDocument();
    expect(d.getByText("Entrega: Envío en la zona")).toBeInTheDocument();
    expect(d.getByText(costo)).toBeInTheDocument();
    expect(d.getByText("Total")).toBeInTheDocument();
  });

  it("sin subtotal guardado lo calcula como total menos entrega", async () => {
    montar({
      ...base,
      subtotal: null,
      delivery: { name: "Envío en la zona", kind: "shipping", pricing: "fixed", cost: "1500.00" },
    });
    const t = await tarjeta();
    expect(t.getByText(/subtotal .*10\.000/)).toBeInTheDocument();
  });

  it("un pedido viejo no muestra subtotal ni entrega en el detalle", async () => {
    montar({ ...base, delivery: null });
    const t = await tarjeta();
    await userEvent.setup().click(t.getByRole("button", { name: /Ver items/ }));
    const d = within(await screen.findByRole("dialog"));
    expect(d.queryByText("Subtotal")).not.toBeInTheDocument();
    expect(d.getByText("Total")).toBeInTheDocument();
  });
});
