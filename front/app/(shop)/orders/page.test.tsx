import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { formatARS } from "@/lib/utils";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import { useAuthStore } from "@/stores/auth.store";
import OrdersPage from "./page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn(), replace: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

beforeEach(() => {
  useAuthStore.setState({ token: "t", user: { name: "Ana", role: "customer" }, hasHydrated: true } as never);
});

const orden = (parcial: Record<string, unknown>) => ({
  id: "o1",
  status: "PENDING",
  payment_method: "EFECTIVO",
  total: "11500",
  subtotal: "10000",
  items: [{ id: "p1", title: "Labial Rubí", price: 5000, quantity: 2 }],
  createdAt: "2026-12-01T12:00:00Z",
  delivery: null,
  ...parcial,
});

function pintar(orders: unknown[]) {
  vi.spyOn(api, "get").mockResolvedValue({ data: { orders } });
  return renderConProviders(<OrdersPage />);
}

const fila = (etiqueta: string | RegExp) => within(screen.getByText(etiqueta).parentElement!);

describe("Mis órdenes", () => {
  it("con entrega suma su nombre y su costo y los importes cierran", async () => {
    pintar([orden({ delivery: { name: "Moto", kind: "shipping", pricing: "fixed", cost: "1500.00" } })]);
    await screen.findByText("Labial Rubí");
    expect(screen.getByText("2 × " + formatARS(5000))).toBeInTheDocument();
    expect(within(screen.getByText("Labial Rubí").parentElement!.parentElement!).getByText(formatARS(10000))).toBeInTheDocument();
    expect(fila("Subtotal").getByText(formatARS(10000))).toBeInTheDocument();
    expect(fila("Entrega · Moto").getByText(formatARS(1500))).toBeInTheDocument();
    expect(fila("Total").getByText(formatARS(11500))).toBeInTheDocument();
  });

  it.each([
    ["free", "0.00", "Gratis"],
    ["arrange", "0.00", "A coordinar"],
    ["fixed", "0.00", "Gratis"],
  ])("entrega %s con costo %s se muestra como %s", async (pricing, cost, texto) => {
    pintar([orden({ total: "10000", delivery: { name: "Retiro", kind: "pickup", pricing, cost } })]);
    await screen.findByText("Labial Rubí");
    expect(fila("Entrega · Retiro").getByText(texto)).toBeInTheDocument();
    expect(fila("Total").getByText(formatARS(10000))).toBeInTheDocument();
  });

  it("un pedido viejo sin entrega se ve como antes", async () => {
    pintar([orden({ total: "10000", subtotal: null, delivery: null })]);
    await screen.findByText("Labial Rubí");
    expect(screen.queryByText(/Entrega/)).not.toBeInTheDocument();
    expect(screen.queryByText("Subtotal")).not.toBeInTheDocument();
    expect(fila("Total").getByText(formatARS(10000))).toBeInTheDocument();
  });

  it("sin pedidos lo dice", async () => {
    pintar([]);
    expect(await screen.findByText("Todavía no tenés órdenes.")).toBeInTheDocument();
  });

  it("con más de dos renglones se pueden desplegar y plegar", async () => {
    const items = [1, 2, 3, 4].map((n) => ({ id: `p${n}`, title: `Prod ${n}`, price: 100, quantity: 1 }));
    pintar([orden({ items, total: "400", subtotal: "400" })]);
    const user = userEvent.setup();
    await screen.findByText("Prod 1");
    expect(screen.queryByText("Prod 3")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver 2 más" }));
    expect(screen.getByText("Prod 4")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Mostrar menos" }));
    expect(screen.queryByText("Prod 4")).not.toBeInTheDocument();
  });

  it.each([
    ["con comprobante", { transfer_receipt_path: "r.png" }, "Ver comprobante"],
    ["sin comprobante", {}, "Sin comprobante"],
  ])("transferencia %s", async (_caso, extra, texto) => {
    pintar([orden({ payment_method: "TRANSFERENCIA", ...extra })]);
    await screen.findByText("Labial Rubí");
    expect(screen.getByText(texto)).toBeInTheDocument();
  });

  it("abre el comprobante en otra pestaña", async () => {
    const abrir = vi.spyOn(window, "open").mockImplementation(() => null);
    pintar([orden({ payment_method: "TRANSFERENCIA", transfer_receipt_path: "r.png" })]);
    vi.mocked(api.get).mockImplementation(async (url) =>
      String(url).includes("/receipt") ? { data: { ok: true, url: "https://cdn.test/r.png" } } : { data: { orders: [orden({ payment_method: "TRANSFERENCIA", transfer_receipt_path: "r.png" })] } },
    );
    await userEvent.setup().click(await screen.findByRole("button", { name: "Ver comprobante" }));
    await waitFor(() => expect(abrir).toHaveBeenCalledWith("https://cdn.test/r.png", "_blank", "noopener"));
  });

  it("si el comprobante no se puede abrir avisa", async () => {
    pintar([orden({ payment_method: "TRANSFERENCIA", transfer_receipt_path: "r.png" })]);
    vi.mocked(api.get).mockImplementation(async (url) =>
      String(url).includes("/receipt") ? { data: { ok: false } } : { data: { orders: [] } },
    );
    await userEvent.setup().click(await screen.findByRole("button", { name: "Ver comprobante" }));
    expect(await screen.findByText("No se pudo abrir el comprobante")).toBeInTheDocument();
  });
});

describe("Mis órdenes: estados y sesión", () => {
  it.each([
    ["PAID", "Pagada"],
    ["SHIPPED", "Enviada"],
    ["EXTRAÑO", "EXTRAÑO"],
  ])("el estado %s se ve como %s", async (status, texto) => {
    pintar([orden({ status })]);
    expect(await screen.findByText(texto)).toBeInTheDocument();
  });

  it("muestra el medio de pago, uno desconocido tal cual", async () => {
    pintar([orden({ payment_method: "OTRO" })]);
    expect(await screen.findByText(/OTRO/)).toBeInTheDocument();
  });

  it("un solo producto va en singular y sin renglones tolera items nulos", async () => {
    pintar([orden({ items: [{ id: "p", title: "Uno", price: 10, quantity: 1 }] }), orden({ id: "o2", items: null })]);
    expect(await screen.findByText(/1 producto ·/)).toBeInTheDocument();
    expect(screen.getByText(/0 productos ·/)).toBeInTheDocument();
  });

  it("sin subtotal guardado lo calcula con los renglones", async () => {
    pintar([orden({ subtotal: null, total: "11500", delivery: { name: "Moto", kind: "shipping", pricing: "fixed", cost: "1500" } })]);
    await screen.findByText("Labial Rubí");
    expect(fila("Subtotal").getByText(formatARS(10000))).toBeInTheDocument();
  });

  it("si falla el pedido de comprobante avisa", async () => {
    pintar([orden({ payment_method: "TRANSFERENCIA", transfer_receipt_path: "r.png" })]);
    vi.mocked(api.get).mockImplementation(async (url) => {
      if (String(url).includes("/receipt")) throw new Error("sin conexión");
      return { data: { orders: [orden({ payment_method: "TRANSFERENCIA", transfer_receipt_path: "r.png" })] } };
    });
    await userEvent.setup().click(await screen.findByRole("button", { name: "Ver comprobante" }));
    expect(await screen.findByText("sin conexión")).toBeInTheDocument();
  });
});
