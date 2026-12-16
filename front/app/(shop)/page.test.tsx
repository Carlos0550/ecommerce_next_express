import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import { renderConProviders } from "@/test/render-form";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import ShopHome from "./page";

const server = vi.hoisted(() => ({
  fetchStore: vi.fn(),
  fetchPublicCategories: vi.fn(),
  fetchPublicProducts: vi.fn(),
  fetchPublicProductsPage: vi.fn(),
  fetchBestSellers: vi.fn(),
  fetchSelection: vi.fn(),
  loadHomeProducts: vi.fn(),
}));
vi.mock("@/lib/shop/server", () => server);
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push: vi.fn(), replace: vi.fn(), refresh: vi.fn() }),
  usePathname: () => "/",
  useSearchParams: () => new URLSearchParams(),
}));

afterEach(cleanup);

beforeEach(() => {
  Object.values(server).forEach((f) => f.mockReset());
  server.fetchPublicCategories.mockResolvedValue([]);
  server.fetchPublicProducts.mockResolvedValue([]);
  server.fetchPublicProductsPage.mockResolvedValue({ products: [], hasNextPage: false, page: 1, totalPages: 1 });
  server.fetchBestSellers.mockResolvedValue([]);
  server.fetchSelection.mockResolvedValue([]);
  server.loadHomeProducts.mockResolvedValue({});
});

const pintar = async () => renderConProviders(await ShopHome());

describe("Inicio", () => {
  it("con la tienda apagada muestra solo el cartel y no pide productos", async () => {
    server.fetchStore.mockResolvedValue({ ...DEFAULT_STORE, visible: false } as Store);
    await pintar();
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver mis pedidos" })).toHaveAttribute("href", "/orders");
    expect(screen.queryByText("Agregar al carrito")).not.toBeInTheDocument();
    expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
    expect(server.fetchBestSellers).not.toHaveBeenCalled();
    expect(server.fetchPublicProductsPage).not.toHaveBeenCalled();
  });

  it("con la tienda prendida muestra el banner de la configuración", async () => {
    server.fetchStore.mockResolvedValue({
      ...DEFAULT_STORE,
      banner: { ...DEFAULT_STORE.banner, title_main: "Título de la clienta", cta_label: "", cta_href: "" },
      sections: [],
    } as Store);
    await pintar();
    expect(screen.getByText(/Título de la clienta/)).toBeInTheDocument();
    expect(screen.queryByText("Tienda por el momento no disponible")).not.toBeInTheDocument();
  });

  it("si /store falla muestra la tienda por defecto", async () => {
    server.fetchStore.mockResolvedValue(null);
    await pintar();
    expect(screen.getByText(new RegExp(DEFAULT_STORE.banner.title_main.trim()))).toBeInTheDocument();
    expect(screen.queryByText("Tienda por el momento no disponible")).not.toBeInTheDocument();
  });
});
