import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import CatalogPage from "./page";
import CategoryPage, { generateMetadata } from "./[slug]/page";

const server = vi.hoisted(() => ({
  fetchStore: vi.fn(),
  fetchPublicCategories: vi.fn(),
  fetchPublicProductsPage: vi.fn(),
}));
vi.mock("@/lib/shop/server", () => server);
vi.mock("@/lib/sound", () => ({ playAddToCartSound: vi.fn() }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const producto = (id: number, title: string) => ({
  id,
  title,
  price: 1000,
  stock: 3,
  category_id: 1,
  images: [],
  state: "active",
});
const pagina = (products: unknown[], hasNextPage = false) => ({ products, hasNextPage, page: 1, totalPages: 1 });
const categorias = [
  { id: 1, title: "Labiales", slug: "labiales" },
  { id: 2, title: "Bases", slug: "bases" },
];

beforeEach(() => {
  Object.values(server).forEach((f) => f.mockReset());
  server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE } as Store);
  server.fetchPublicCategories.mockResolvedValue(categorias);
  server.fetchPublicProductsPage.mockResolvedValue(pagina([producto(1, "Labial Rubí")]));
});

const catalogo = async (q?: string) =>
  renderConProviders(await CatalogPage({ searchParams: Promise.resolve({ q }) }));
const categoria = async (slug: string) =>
  renderConProviders(await CategoryPage({ params: Promise.resolve({ slug }) }));

describe("Catálogo", () => {
  it("lista los productos con los chips de categorías", async () => {
    await catalogo();
    expect(screen.getByRole("heading", { level: 1, name: "Catálogo" })).toBeInTheDocument();
    expect(screen.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Bases" })).toHaveAttribute("href", "/categoria/bases");
    expect(screen.getByRole("link", { name: "Todo" })).toHaveAttribute("href", "/categoria");
  });

  it("con búsqueda pide por título y lo muestra en el encabezado", async () => {
    await catalogo("  rubí ");
    expect(server.fetchPublicProductsPage).toHaveBeenCalledWith(expect.objectContaining({ title: "rubí", page: 1 }));
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Resultados para “rubí”");
  });

  it("una búsqueda en blanco no filtra", async () => {
    await catalogo("   ");
    expect(server.fetchPublicProductsPage).toHaveBeenCalledWith(expect.objectContaining({ title: undefined }));
  });

  it("sin productos dice No encontramos productos", async () => {
    server.fetchPublicProductsPage.mockResolvedValue(pagina([]));
    await catalogo("zzz");
    expect(screen.getByText("No encontramos productos")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver catálogo" })).toHaveAttribute("href", "/categoria");
  });

  it.each([
    ["con la tienda apagada", { ...DEFAULT_STORE, visible: false } as Store],
    ["si no se puede leer la configuración", null],
  ])("%s muestra solo el cartel y no pide productos", async (_caso, store) => {
    server.fetchStore.mockResolvedValue(store);
    await catalogo();
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(server.fetchPublicProductsPage).not.toHaveBeenCalled();
    expect(screen.queryByText("Labial Rubí")).not.toBeInTheDocument();
  });

  it("Ver más trae la página siguiente y la agrega", async () => {
    server.fetchPublicProductsPage.mockResolvedValue(pagina([producto(1, "Labial Rubí")], true));
    const fetchMock = vi.fn(async () =>
      Response.json({ data: { products: [producto(2, "Gloss Nude")], pagination: { hasNextPage: false } } }),
    );
    vi.stubGlobal("fetch", fetchMock);
    await catalogo("lab");
    await userEvent.setup().click(screen.getByRole("button", { name: "Ver más" }));
    expect(await screen.findByText("Gloss Nude")).toBeInTheDocument();
    expect(screen.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ver más" })).not.toBeInTheDocument();
    const url = new URL(String((fetchMock.mock.calls as unknown[][])[0]![0]));
    expect(url.searchParams.get("page")).toBe("2");
    expect(url.searchParams.get("title")).toBe("lab");
  });

  it("si Ver más falla avisa y deja reintentar", async () => {
    server.fetchPublicProductsPage.mockResolvedValue(pagina([producto(1, "Labial Rubí")], true));
    vi.stubGlobal("fetch", vi.fn(async () => new Response(null, { status: 500 })));
    await catalogo();
    await userEvent.setup().click(screen.getByRole("button", { name: "Ver más" }));
    expect(await screen.findByText("No pudimos cargar más productos. Reintentá.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver más" })).toBeEnabled();
  });

  it("Ver más con categoría la envía en el pedido", async () => {
    server.fetchPublicProductsPage.mockResolvedValue(pagina([producto(1, "Labial Rubí")], true));
    const fetchMock = vi.fn(async () => Response.json({ products: [], pagination: { hasNextPage: false } }));
    vi.stubGlobal("fetch", fetchMock);
    await categoria("labiales");
    await userEvent.setup().click(screen.getByRole("button", { name: "Ver más" }));
    await screen.findByText("Labial Rubí");
    expect(new URL(String((fetchMock.mock.calls as unknown[][])[0]![0])).searchParams.get("categoryId")).toBe("1");
  });
});

describe("Categoría", () => {
  it.each(["labiales", "1"])("%s muestra su nombre, su ruta y filtra por su id", async (slug) => {
    await categoria(slug);
    expect(screen.getByRole("heading", { level: 1, name: "Labiales" })).toBeInTheDocument();
    expect(server.fetchPublicProductsPage).toHaveBeenCalledWith(expect.objectContaining({ categoryId: 1 }));
    expect(screen.getByRole("navigation", { name: "Ruta" })).toHaveTextContent("Inicio/Catálogo/Labiales");
  });

  it("una categoría que no existe muestra el catálogo", async () => {
    await categoria("nada");
    expect(screen.getByRole("heading", { level: 1, name: "Catálogo" })).toBeInTheDocument();
  });

  it.each([
    ["con la tienda apagada", { ...DEFAULT_STORE, visible: false } as Store],
    ["si no se puede leer la configuración", null],
  ])("%s muestra solo el cartel", async (_caso, store) => {
    server.fetchStore.mockResolvedValue(store);
    await categoria("labiales");
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(server.fetchPublicProductsPage).not.toHaveBeenCalled();
  });

  it.each([
    ["labiales", "Labiales"],
    ["nada", "Catálogo"],
  ])("el título de %s es %s", async (slug, titulo) => {
    expect(await generateMetadata({ params: Promise.resolve({ slug }) })).toEqual({ title: titulo });
  });

  it.each([
    ["con la tienda apagada", { ...DEFAULT_STORE, visible: false } as Store],
    ["si no se puede leer la configuración", null],
  ])("%s el título no revela nada", async (_caso, store) => {
    server.fetchStore.mockResolvedValue(store);
    expect(await generateMetadata({ params: Promise.resolve({ slug: "labiales" }) })).toEqual({ title: "Cinnamon" });
    expect(server.fetchPublicCategories).not.toHaveBeenCalled();
  });
});
