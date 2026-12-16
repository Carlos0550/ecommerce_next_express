import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "@/lib/api";
import {
  fetchCategoriesClient,
  fetchSectionProductsClient,
  fetchSelectionClient,
} from "@/lib/shop/client-products";
import { fetchStoreClient } from "@/lib/shop/use-store";
import { DEFAULT_STORE } from "@/lib/shop/store-config";

afterEach(() => vi.restoreAllMocks());

let get: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  get = vi.spyOn(api, "get");
});

const datos = (producto: string) => ({ id: 1, title: producto });

describe("fetchSectionProductsClient", () => {
  it("más vendidos pide el límite", async () => {
    get.mockResolvedValue({ data: { products: [datos("A")] } });
    expect(await fetchSectionProductsClient({ title: "x", mode: "best_sellers", count: 8, product_ids: [] })).toEqual([datos("A")]);
    expect(get).toHaveBeenCalledWith("/products/public/best-sellers", { params: { limit: 8 } });
  });

  it("manual pide los ids; sin ids no pide nada", async () => {
    get.mockResolvedValue({ data: { products: [datos("B")] } });
    expect(await fetchSectionProductsClient({ title: "x", mode: "manual", count: 4, product_ids: ["1", "2"] })).toEqual([datos("B")]);
    expect(get).toHaveBeenCalledWith("/products/public/selection", { params: { ids: "1,2" } });
    get.mockClear();
    expect(await fetchSectionProductsClient({ title: "x", mode: "manual", count: 4, product_ids: [] })).toEqual([]);
    expect(get).not.toHaveBeenCalled();
  });

  it.each([
    ["en data.products", { data: { products: [datos("C")] } }],
    ["en products", { products: [datos("C")] }],
  ])("novedades lee la lista %s", async (_caso, cuerpo) => {
    get.mockResolvedValue({ data: cuerpo });
    expect(await fetchSectionProductsClient({ title: "x", mode: "newest", count: 4, product_ids: [] })).toEqual([datos("C")]);
    expect(get).toHaveBeenCalledWith("/products/public", { params: { limit: 4 } });
  });

  it("normaliza imágenes en texto y tolera una respuesta sin lista", async () => {
    get.mockResolvedValue({ data: { products: [{ id: 1, images: ["a.jpg", { id: 9, url: "b.jpg" }] }] } });
    const [p] = await fetchSectionProductsClient({ title: "x", mode: "best_sellers", count: 4, product_ids: [] });
    expect(p!.images).toEqual([{ id: 0, url: "a.jpg" }, { id: 9, url: "b.jpg" }]);
    get.mockResolvedValue({ data: { products: "x" } });
    expect(await fetchSectionProductsClient({ title: "x", mode: "best_sellers", count: 4, product_ids: [] })).toEqual([]);
  });

  it("un producto sin imágenes queda igual", async () => {
    get.mockResolvedValue({ data: { products: [{ id: 1 }] } });
    expect(await fetchSectionProductsClient({ title: "x", mode: "best_sellers", count: 4, product_ids: [] })).toEqual([{ id: 1 }]);
  });
});

describe("fetchCategoriesClient", () => {
  it.each([
    [{ data: [{ id: 1 }] }, [{ id: 1 }]],
    [{ categories: [{ id: 2 }] }, [{ id: 2 }]],
    [{}, []],
    [{ data: "x" }, []],
  ])("lee %j", async (cuerpo, esperado) => {
    get.mockResolvedValue({ data: cuerpo });
    expect(await fetchCategoriesClient()).toEqual(esperado);
  });
});

describe("fetchSelectionClient", () => {
  it("pide de a 8 ids y junta los resultados", async () => {
    get.mockImplementation(async (_url: string, config?: { params?: { ids: string } }) => ({
      data: { products: config!.params!.ids.split(",").map((id) => ({ id: Number(id) })) },
    }));
    const ids = Array.from({ length: 19 }, (_, i) => i + 1);
    const productos = await fetchSelectionClient(ids);
    expect(productos.map((p) => p.id)).toEqual(ids);
    expect(get).toHaveBeenCalledTimes(3);
  });

  it("si una respuesta no trae lista falla en vez de marcar todo como no disponible", async () => {
    get.mockResolvedValue({ data: {} });
    await expect(fetchSelectionClient([1])).rejects.toThrow();
  });
});

describe("fetchStoreClient", () => {
  it("devuelve la tienda normalizada", async () => {
    get.mockResolvedValue({ data: { store: { ...DEFAULT_STORE, palette: "bordo" } } });
    expect((await fetchStoreClient()).palette).toBe("bordo");
    expect(get).toHaveBeenCalledWith("/store");
  });

  it("sin tienda falla", async () => {
    get.mockResolvedValue({ data: {} });
    await expect(fetchStoreClient()).rejects.toThrow();
  });
});

describe("fetchSelectionClient con ids de texto", () => {
  it("más de 8: los pedidos salen con esos ids tal cual, de a 8 y en orden", async () => {
    const ids = Array.from({ length: 11 }, (_, i) => `cmprod${String(i + 1).padStart(4, "0")}`);
    get.mockImplementation(async (_url: string, config?: { params?: { ids: string } }) => ({
      data: { products: config!.params!.ids.split(",").map((id) => ({ id })) },
    }));
    const productos = await fetchSelectionClient(ids as never);
    expect(get.mock.calls.map((c: unknown[]) => (c[1] as { params: { ids: string } }).params.ids)).toEqual([
      ids.slice(0, 8).join(","),
      ids.slice(8).join(","),
    ]);
    expect(productos.map((p) => p.id)).toEqual(ids);
  });
});
