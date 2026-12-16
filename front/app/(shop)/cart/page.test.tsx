import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { formatARS } from "@/lib/utils";
import { renderConProviders } from "@/test/render-form";
import { useCartStore } from "@/stores/cart.store";
import { DEFAULT_STORE, type DeliveryOption, type Store } from "@/lib/shop/store-config";
import { CART_CHANGED_NOTICE } from "@/lib/shop/use-cart-sync";
import CartPage from "./page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const moto = (parcial: Partial<DeliveryOption> = {}): DeliveryOption => ({
  id: "m",
  name: "Moto",
  detail: null,
  kind: "shipping",
  pricing: "fixed",
  price: 1500,
  free_from: 20000,
  active: true,
  ...parcial,
});

type Item = { product_id: number; title: string; price: number; quantity: number; stock?: number; image?: string };
const item = (parcial: Partial<Item> = {}): Item => ({ product_id: 1, title: "Labial", price: 5000, quantity: 1, ...parcial });

const pedidos: string[] = [];

function pintar(
  items: Item[],
  { options = [moto()], catalogo, store }: { options?: DeliveryOption[]; catalogo?: unknown[] | Error; store?: Store | Error } = {},
) {
  useCartStore.setState({ items } as never);
  const base: Store = { ...DEFAULT_STORE, delivery_options: options };
  const get = vi.spyOn(api, "get").mockImplementation(async (url, config) => {
    if (url === "/store") {
      const s = store ?? base;
      if (s instanceof Error) throw s;
      return { data: { store: s } };
    }
    if (url === "/products/public/selection") {
      pedidos.push(String((config as { params?: { ids?: string } } | undefined)?.params?.ids));
      if (catalogo instanceof Error) throw catalogo;
      return { data: { products: catalogo ?? items.map((i) => ({ id: i.product_id, title: i.title, price: i.price, stock: i.stock ?? 99, images: [] })) } };
    }
    return { data: {} };
  });
  return { get, ...renderConProviders(<CartPage />) };
}

beforeEach(() => {
  pedidos.length = 0;
  useCartStore.setState({ items: [] } as never);
});

describe("Carrito", () => {
  it("ya no suma el envío fijo de $1.200 y dice que la entrega se elige después", async () => {
    pintar([item()]);
    const resumen = within(screen.getByRole("complementary", { name: "Resumen" }));
    expect(resumen.getByText("Entrega: la elegís en el siguiente paso")).toBeInTheDocument();
    expect(screen.queryByText(formatARS(1200))).not.toBeInTheDocument();
    expect(resumen.getByText("Subtotal").parentElement).toHaveTextContent(formatARS(5000));
  });

  it("cambia la cantidad, respeta el máximo y quita el producto", async () => {
    pintar([item({ quantity: 1, stock: 2 })]);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Más" }));
    expect(useCartStore.getState().items[0]!.quantity).toBe(2);
    expect(screen.getByText("Máximo disponible: 2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Más" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Menos" }));
    expect(useCartStore.getState().items[0]!.quantity).toBe(1);
    await user.click(screen.getByRole("button", { name: "Quitar Labial" }));
    expect(useCartStore.getState().items).toEqual([]);
    expect(screen.getByText("Tu carrito está vacío")).toBeInTheDocument();
  });

  it.each([
    [9999, false],
    [10000, true],
    [19999, true],
    [20000, false],
  ])("con subtotal %d el aviso de envío gratis es %s", async (subtotal, visible) => {
    pintar([item({ price: subtotal })]);
    if (visible) {
      expect(
        await screen.findByText(`Te faltan ${formatARS(20000 - subtotal)} para el envío gratis con «Moto»`),
      ).toBeInTheDocument();
    } else {
      await waitFor(() => expect(pedidos).toHaveLength(1));
      expect(screen.queryByText(/Te faltan/)).not.toBeInTheDocument();
    }
  });

  it("sin entregas fijas con envío gratis no hay aviso", async () => {
    pintar([item({ price: 15000 })], { options: [moto({ free_from: null })] });
    await waitFor(() => expect(pedidos).toHaveLength(1));
    expect(screen.queryByText(/Te faltan/)).not.toBeInTheDocument();
  });

  it("con el carrito vacío ofrece ver productos", () => {
    pintar([]);
    expect(screen.getByRole("link", { name: "Ver productos" })).toHaveAttribute("href", "/");
  });

  it("finalizar compra lleva al checkout", () => {
    pintar([item()]);
    expect(screen.getByRole("link", { name: "Finalizar compra" })).toHaveAttribute("href", "/checkout");
  });

  it("con la tienda apagada muestra solo el cartel y conserva el carrito", async () => {
    pintar([item()], { store: { ...DEFAULT_STORE, visible: false } });
    expect(await screen.findByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(screen.queryByText("Finalizar compra")).not.toBeInTheDocument();
    expect(useCartStore.getState().items).toHaveLength(1);
  });

  it("si /store falla igual se ve el carrito", async () => {
    pintar([item()], { store: new Error("caída") });
    expect(await screen.findByRole("link", { name: "Finalizar compra" })).toBeInTheDocument();
    expect(screen.queryByText(/Te faltan/)).not.toBeInTheDocument();
  });
});

describe("Carrito: sincronización", () => {
  it("actualiza precio y avisa", async () => {
    pintar([item({ price: 5000 })], { catalogo: [{ id: 1, title: "Labial", price: 6000, stock: 9, images: [] }] });
    expect(await screen.findByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
    expect(screen.getByText(formatARS(6000) + " c/u")).toBeInTheDocument();
  });

  it("baja la cantidad si no alcanza el stock y avisa", async () => {
    pintar([item({ quantity: 5 })], { catalogo: [{ id: 1, title: "Labial", price: 5000, stock: 2, images: [] }] });
    expect(await screen.findByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
    expect(useCartStore.getState().items[0]!.quantity).toBe(2);
  });

  it("si solo cambió título, foto o stock sobrante no avisa pero actualiza", async () => {
    pintar([item()], {
      catalogo: [{ id: 1, title: "Labial nuevo", price: 5000, stock: 40, images: [{ id: "i", url: "https://cdn.test/a.jpg" }] }],
    });
    expect(await screen.findByRole("heading", { name: "Labial nuevo" })).toBeInTheDocument();
    expect(screen.queryByText(CART_CHANGED_NOTICE)).not.toBeInTheDocument();
  });

  it("un producto que ya no viene queda como no disponible, no suma y se puede quitar", async () => {
    pintar([item({ product_id: 1, price: 5000 }), item({ product_id: 2, title: "Gloss", price: 3000, quantity: 2 })], {
      catalogo: [{ id: 1, title: "Labial", price: 5000, stock: 9, images: [] }],
    });
    expect(await screen.findByText("Ya no está disponible")).toBeInTheDocument();
    expect(screen.getByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
    const resumen = within(screen.getByRole("complementary", { name: "Resumen" }));
    expect(resumen.getByText("Subtotal").parentElement).toHaveTextContent(formatARS(5000));
    expect(screen.getByText("1 producto")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Cantidad de Gloss" })).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Quitar Gloss" }));
    expect(useCartStore.getState().items.map((i) => i.product_id)).toEqual([1]);
  });

  it("si todos quedan no disponibles no se puede finalizar", async () => {
    pintar([item()], { catalogo: [] });
    await screen.findByText("Ya no está disponible");
    expect(screen.queryByRole("link", { name: "Finalizar compra" })).not.toBeInTheDocument();
    expect(screen.getByText("Finalizar compra")).toHaveAttribute("aria-disabled", "true");
  });

  it("si la sincronización falla sigue con lo guardado", async () => {
    pintar([item()], { catalogo: new Error("sin red") });
    await waitFor(() => expect(pedidos).toHaveLength(1));
    expect(screen.queryByText("Ya no está disponible")).not.toBeInTheDocument();
    expect(screen.queryByText(CART_CHANGED_NOTICE)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Finalizar compra" })).toBeInTheDocument();
  });

  it("pide la selección de a 8 ids", async () => {
    const muchos = Array.from({ length: 10 }, (_, n) => item({ product_id: n + 1, title: `P${n + 1}` }));
    pintar(muchos);
    await waitFor(() => expect(pedidos).toHaveLength(2));
    expect(pedidos[0]!.split(",")).toHaveLength(8);
    expect(pedidos[1]).toBe("9,10");
  });
});

describe("Carrito: ids de texto (cuid)", () => {
  const cuid = (n: number) => `cmprod${String(n).padStart(4, "0")}`;

  it("pide la selección con esos ids tal cual, de a 8", async () => {
    const items = Array.from({ length: 10 }, (_, n) => item({ product_id: cuid(n + 1) as never, title: `P${n + 1}` }));
    pintar(items);
    await waitFor(() => expect(pedidos).toHaveLength(2));
    expect(pedidos[0]).toBe(items.slice(0, 8).map((i) => i.product_id).join(","));
    expect(pedidos[1]).toBe(`${cuid(9)},${cuid(10)}`);
  });

  it("actualiza el precio y marca no disponible al que no vuelve", async () => {
    pintar([item({ product_id: cuid(1) as never }), item({ product_id: cuid(2) as never, title: "Gloss", price: 3000 })], {
      catalogo: [{ id: cuid(1), title: "Labial", price: 7000, stock: 9, images: [] }],
    });
    expect(await screen.findByText("Ya no está disponible")).toBeInTheDocument();
    expect(screen.getByText(formatARS(7000) + " c/u")).toBeInTheDocument();
    expect(screen.getByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
  });
});

