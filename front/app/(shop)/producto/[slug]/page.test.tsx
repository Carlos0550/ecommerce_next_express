import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { useCartStore } from "@/stores/cart.store";
import { DEFAULT_STORE, type DeliveryOption, type Store } from "@/lib/shop/store-config";
import ProductPage, { generateMetadata } from "./page";

const server = vi.hoisted(() => ({
  fetchStore: vi.fn(),
  fetchPublicProduct: vi.fn(),
  fetchPublicProducts: vi.fn(),
}));
vi.mock("@/lib/shop/server", () => server);
const push = vi.hoisted(() => vi.fn());
vi.mock("@/lib/sound", () => ({ playAddToCartSound: vi.fn() }));
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push, replace: vi.fn(), refresh: vi.fn() }),
  usePathname: () => "/producto/1",
  useSearchParams: () => new URLSearchParams(),
  notFound: () => {
    throw new Error("NEXT_NOT_FOUND");
  },
}));

afterEach(cleanup);

const producto = (id: number, title: string, parcial: Record<string, unknown> = {}) => ({
  id,
  title,
  price: 2500,
  stock: 4,
  category_id: 1,
  category: { id: 1, title: "Labiales", slug: "labiales" },
  images: [
    { id: "a", url: "https://cdn.test/1.jpg" },
    { id: "b", url: "https://cdn.test/2.jpg" },
  ],
  state: "active",
  ...parcial,
});

const entrega = (parcial: Partial<DeliveryOption>): DeliveryOption => ({
  id: "d",
  name: "Entrega",
  detail: null,
  kind: "pickup",
  pricing: "free",
  price: null,
  free_from: null,
  active: true,
  ...parcial,
});

beforeEach(() => {
  Object.values(server).forEach((f) => f.mockReset());
  push.mockReset();
  useCartStore.setState({ items: [] } as never);
  server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE, delivery_options: [] } as Store);
  server.fetchPublicProducts.mockResolvedValue([]);
});

const pintar = async (slug = "1") =>
  renderConProviders(await ProductPage({ params: Promise.resolve({ slug }) }));

describe("Ficha de producto", () => {
  it("con la tienda apagada muestra solo el cartel y no pide el producto", async () => {
    server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE, visible: false } as Store);
    await pintar();
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(server.fetchPublicProduct).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Agregar al carrito" })).not.toBeInTheDocument();
  });

  it("muestra la ruta, categoría, nombre, precio y stock", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    const ruta = within(screen.getByRole("navigation", { name: "Ruta" }));
    expect(ruta.getByRole("link", { name: "Inicio" })).toHaveAttribute("href", "/");
    expect(ruta.getByRole("link", { name: "Labiales" })).toHaveAttribute("href", "/categoria/labiales");
    expect(ruta.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Labial Rubí" })).toBeInTheDocument();
    expect(screen.getByText(/2\.?500/)).toBeInTheDocument();
    expect(screen.getByText("Stock disponible: 4 unidades")).toBeInTheDocument();
  });

  it("sin categoría la ruta pasa por el catálogo", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí", { category: undefined }));
    await pintar();
    expect(within(screen.getByRole("navigation", { name: "Ruta" })).getByRole("link", { name: "Catálogo" })).toHaveAttribute(
      "href",
      "/categoria",
    );
  });

  it("con stock 1 dice unidad; sin stock lo marca y no deja comprar", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí", { stock: 1 }));
    await pintar();
    expect(screen.getByText("Stock disponible: 1 unidad")).toBeInTheDocument();
    cleanup();
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí", { stock: 0 }));
    await pintar();
    expect(screen.getByText("Sin stock", { selector: ".stock" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Comprar ahora" })).toBeDisabled();
  });

  it("agregar y comprar ahora actualizan el carrito; comprar ahora va al carrito", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    const user = userEvent.setup();
    await user.click(screen.getAllByRole("button", { name: "Agregar al carrito" })[0]!);
    expect(useCartStore.getState().items).toMatchObject([{ product_id: 1, quantity: 1 }]);
    await user.click(screen.getByRole("button", { name: "Comprar ahora" }));
    expect(useCartStore.getState().items[0]!.quantity).toBe(2);
    expect(push).toHaveBeenCalledWith("/cart");
  });

  it("las miniaturas cambian la foto principal", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    const user = userEvent.setup();
    const principal = () => screen.getByRole("img", { name: "Labial Rubí" }).getAttribute("src") ?? "";
    expect(decodeURIComponent(principal())).toContain("1.jpg");
    const miniaturas = screen.getAllByRole("button", { name: /Ver imagen/ });
    expect(miniaturas).toHaveLength(2);
    await user.click(miniaturas[1]!);
    expect(decodeURIComponent(principal())).toContain("2.jpg");
    expect(miniaturas[1]).toHaveAttribute("aria-current", "true");
  });

  it("sin foto muestra un recuadro con el nombre y sin miniaturas", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí", { images: [] }));
    await pintar();
    expect(screen.queryByRole("img", { name: "Labial Rubí" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Ver imagen/ })).not.toBeInTheDocument();
  });

  it("muestra las entregas activas con su precio", async () => {
    server.fetchStore.mockResolvedValue({
      ...DEFAULT_STORE,
      delivery_options: [
        entrega({ id: "1", name: "Retiro en Candelaria", detail: "Coordinamos horario" }),
        entrega({ id: "2", name: "Moto", kind: "shipping", pricing: "fixed", price: 1500, free_from: 20000 }),
        entrega({ id: "3", name: "Todo el país", kind: "shipping", pricing: "arrange" }),
        entrega({ id: "4", name: "Inactiva", active: false }),
      ],
    } as Store);
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    const bloque = within(screen.getByLabelText("Datos de entrega"));
    expect(bloque.getByText("Retiro en Candelaria")).toBeInTheDocument();
    expect(bloque.getByText("Gratis")).toBeInTheDocument();
    expect(bloque.getByText("Coordinamos horario")).toBeInTheDocument();
    expect(bloque.getByText(/1\.?500/)).toBeInTheDocument();
    expect(bloque.getByText(/Gratis desde .*20\.?000/)).toBeInTheDocument();
    expect(bloque.getByText("A coordinar")).toBeInTheDocument();
    expect(bloque.queryByText("Inactiva")).not.toBeInTheDocument();
  });

  it("sin entregas activas dice Entrega a coordinar", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    expect(within(screen.getByLabelText("Datos de entrega")).getByText("Entrega a coordinar")).toBeInTheDocument();
  });

  it("si /store falla igual muestra la ficha", async () => {
    server.fetchStore.mockResolvedValue(null);
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    await pintar();
    expect(screen.getByRole("heading", { level: 1, name: "Labial Rubí" })).toBeInTheDocument();
  });

  it("producto inexistente va a 404", async () => {
    server.fetchPublicProduct.mockResolvedValue(null);
    await expect(pintar()).rejects.toThrow("NEXT_NOT_FOUND");
  });

  it("'También te puede gustar': 4 de la misma categoría, nunca el mismo producto", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    server.fetchPublicProducts.mockImplementation(async (params?: { categoryId?: number }) =>
      params?.categoryId
        ? [1, 2, 3, 4, 5].map((n) => producto(n, n === 1 ? "Labial Rubí" : `Misma ${n}`))
        : [producto(9, "Novedad 9")],
    );
    await pintar();
    const rel = within(screen.getByRole("heading", { name: "También te puede gustar" }).closest("section")!);
    expect(rel.getAllByRole("button", { name: "Agregar al carrito" })).toHaveLength(4);
    expect(rel.queryByText("Labial Rubí")).not.toBeInTheDocument();
    expect(rel.queryByText("Novedad 9")).not.toBeInTheDocument();
  });

  it("si faltan de la categoría completa con novedades sin repetir", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    server.fetchPublicProducts.mockImplementation(async (params?: { categoryId?: number }) =>
      params?.categoryId
        ? [producto(1, "Labial Rubí"), producto(2, "Misma 2")]
        : [producto(1, "Labial Rubí"), producto(2, "Misma 2"), producto(7, "Nov 7"), producto(8, "Nov 8"), producto(9, "Nov 9")],
    );
    await pintar();
    const rel = within(screen.getByRole("heading", { name: "También te puede gustar" }).closest("section")!);
    expect(rel.getAllByText(/^(Misma|Nov) \d$/).map((e) => e.textContent)).toEqual(["Misma 2", "Nov 7", "Nov 8", "Nov 9"]);
  });

  it("sin relacionados no muestra la sección", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí", { category_id: 0 }));
    await pintar();
    expect(screen.queryByText("También te puede gustar")).not.toBeInTheDocument();
  });
});

describe("generateMetadata de la ficha", () => {
  it("con la tienda apagada no expone el producto", async () => {
    server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE, visible: false } as Store);
    expect(await generateMetadata({ params: Promise.resolve({ slug: "1" }) })).toEqual({ title: "Cinnamon" });
    expect(server.fetchPublicProduct).not.toHaveBeenCalled();
  });

  it("con producto usa su título y su foto", async () => {
    server.fetchPublicProduct.mockResolvedValue(producto(1, "Labial Rubí"));
    const meta = await generateMetadata({ params: Promise.resolve({ slug: "1" }) });
    expect(meta.title).toBe("Labial Rubí");
    expect(meta.openGraph?.images).toEqual(["https://cdn.test/1.jpg"]);
  });

  it("sin producto el título es Producto", async () => {
    server.fetchPublicProduct.mockResolvedValue(null);
    expect(await generateMetadata({ params: Promise.resolve({ slug: "1" }) })).toEqual({ title: "Producto" });
  });
});
