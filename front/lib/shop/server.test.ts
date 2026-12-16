import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  fetchBestSellers,
  fetchFaqs,
  fetchPublicCategories,
  fetchPublicProduct,
  fetchPublicProducts,
  fetchPublicProductsPage,
  fetchSelection,
  fetchStore,
  loadHomeProducts,
} from "@/lib/shop/server";

const next = vi.hoisted(() => ({ connection: vi.fn(async () => undefined) }));
vi.mock("next/server", () => next);

afterEach(() => {
  vi.unstubAllGlobals();
  next.connection.mockClear();
});

function responder(respuesta: Response | Error) {
  const fetchMock = vi.fn(async () => {
    if (respuesta instanceof Error) throw respuesta;
    return respuesta;
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

const urlPedida = (fetchMock: ReturnType<typeof responder>) =>
  new URL(String((fetchMock.mock.calls as unknown[][])[0]![0]));

describe("listas públicas", () => {
  it.each([
    ["categorías en data", fetchPublicCategories, { data: [{ id: "c1" }] }],
    ["categorías en categories", fetchPublicCategories, { categories: [{ id: "c1" }] }],
    ["preguntas en items", fetchFaqs, { items: [{ id: "c1" }] }],
    ["preguntas en faqs", fetchFaqs, { faqs: [{ id: "c1" }] }],
    ["preguntas en data", fetchFaqs, { data: [{ id: "c1" }] }],
  ])("lee %s", async (_caso, pedir, cuerpo) => {
    responder(Response.json(cuerpo));
    expect(await pedir()).toEqual([{ id: "c1" }]);
  });

  it.each([
    ["categorías", fetchPublicCategories],
    ["preguntas", fetchFaqs],
    ["productos", fetchPublicProducts],
  ])("%s: lista vacía si la API falla o responde otra cosa", async (_caso, pedir) => {
    responder(new Error("sin red"));
    expect(await pedir()).toEqual([]);
    responder(Response.json({ data: "x" }));
    expect(await pedir()).toEqual([]);
  });
});

describe("productos públicos", () => {
  it("pide con los filtros y normaliza las imágenes", async () => {
    const fetchMock = responder(
      Response.json({ data: { products: [{ id: "p1", images: ["a.png", { id: "9", url: "b.png" }] }] } }),
    );
    expect(await fetchPublicProducts({ categoryId: "c1", title: "lab", page: 2, limit: 5 })).toEqual([
      { id: "p1", images: [{ id: "0", url: "a.png" }, { id: "9", url: "b.png" }] },
    ]);
    expect(Object.fromEntries(urlPedida(fetchMock).searchParams)).toEqual({
      categoryId: "c1",
      title: "lab",
      page: "2",
      limit: "5",
    });
  });

  it.each([{ products: [{ id: "p1" }] }, { data: [{ id: "p1" }] }])(
    "acepta la forma %j",
    async (cuerpo) => {
      responder(Response.json(cuerpo));
      expect(await fetchPublicProducts()).toEqual([{ id: "p1" }]);
    },
  );

  it("devuelve la página con su paginación", async () => {
    const fetchMock = responder(
      Response.json({
        data: { products: [{ id: "p1" }], pagination: { hasNextPage: true, page: 3, totalPages: 7 } },
      }),
    );
    expect(await fetchPublicProductsPage({ categoryId: 4, title: "x", page: 3, limit: 10 })).toEqual({
      products: [{ id: "p1" }],
      hasNextPage: true,
      page: 3,
      totalPages: 7,
    });
    expect(urlPedida(fetchMock).searchParams.get("limit")).toBe("10");
  });

  it("sin respuesta devuelve una página vacía", async () => {
    responder(new Error("sin red"));
    const vacia = { products: [], hasNextPage: false, totalPages: 1 };
    expect(await fetchPublicProductsPage({ page: 4 })).toEqual({ ...vacia, page: 4 });
    expect(await fetchPublicProductsPage()).toEqual({ ...vacia, page: 1 });
    responder(Response.json({ products: "x", pagination: {} }));
    expect(await fetchPublicProductsPage()).toEqual({ ...vacia, page: 1 });
  });

  it.each([
    { data: { product: { id: "p1" } } },
    { product: { id: "p1" } },
    { data: { id: "p1" } },
    { id: "p1" },
  ])("lee el producto en %j", async (cuerpo) => {
    responder(Response.json(cuerpo));
    expect(await fetchPublicProduct("p1")).toEqual({ id: "p1" });
  });

  it("devuelve null si el producto no existe", async () => {
    responder(Response.json({ ok: false }));
    expect(await fetchPublicProduct("p1")).toBeNull();
    responder(new Response(null, { status: 404 }));
    expect(await fetchPublicProduct("p1")).toBeNull();
  });
});

describe("fetchStore", () => {
  it("devuelve la configuración pública", async () => {
    const store = { ...DEFAULT_STORE, palette: "bordo" } as Store;
    const fetchMock = responder(Response.json({ store }));
    expect(await fetchStore()).toEqual(store);
    expect(urlPedida(fetchMock).pathname).toMatch(/\/store$/);
  });

  it("se lee en cada visita, sin guardar una copia vieja y con un tope de espera", async () => {
    const fetchMock = responder(Response.json({ store: DEFAULT_STORE }));
    await fetchStore();
    const opciones = (fetchMock.mock.calls as unknown as [string, RequestInit][])[0]![1];
    expect(opciones).toMatchObject({ cache: "no-store" });
    expect(opciones).not.toHaveProperty("next");
    expect(opciones.signal).toBeInstanceOf(AbortSignal);
    expect(next.connection).toHaveBeenCalled();
  });

  it.each([
    ["no hay store", () => Response.json({})],
    ["la API responde con error", () => new Response(null, { status: 500 })],
    ["la API no responde", () => new Error("sin red")],
  ])("devuelve null si %s", async (_caso, respuesta) => {
    responder(respuesta());
    expect(await fetchStore()).toBeNull();
  });
});

describe("más vendidos y selección", () => {
  it("fetchBestSellers pide el límite y devuelve los productos", async () => {
    const fetchMock = responder(Response.json({ ok: true, products: [{ id: "p1" }, { id: "p2" }] }));
    expect(await fetchBestSellers(4)).toEqual([{ id: "p1" }, { id: "p2" }]);
    const url = urlPedida(fetchMock);
    expect(url.pathname).toMatch(/\/products\/public\/best-sellers$/);
    expect(url.searchParams.get("limit")).toBe("4");
  });

  it("fetchSelection pide los ids en orden y conserva el orden recibido", async () => {
    const fetchMock = responder(Response.json({ ok: true, products: [{ id: "c" }, { id: "a" }] }));
    expect(await fetchSelection(["c", "b", "a"])).toEqual([{ id: "c" }, { id: "a" }]);
    const url = urlPedida(fetchMock);
    expect(url.pathname).toMatch(/\/products\/public\/selection$/);
    expect(url.searchParams.get("ids")).toBe("c,b,a");
  });

  it("fetchSelection sin ids devuelve vacío", async () => {
    responder(Response.json({ ok: true, products: [{ id: "x" }] }));
    expect(await fetchSelection([])).toEqual([]);
  });

  it.each([
    ["fetchBestSellers", () => fetchBestSellers(4)],
    ["fetchSelection", () => fetchSelection(["a"])],
  ])("%s devuelve vacío si la API falla", async (_nombre, pedir) => {
    responder(new Error("sin red"));
    expect(await pedir()).toEqual([]);
    responder(new Response(null, { status: 500 }));
    expect(await pedir()).toEqual([]);
  });
});

describe("loadHomeProducts", () => {
  const seccion = (id: string, data: Record<string, unknown>, type = "products") =>
    ({ id, type, hidden: false, data }) as unknown as Store["sections"][number];

  function tiendaConRutas() {
    const fetchMock = vi.fn(async (input: unknown) => {
      const url = new URL(String(input));
      if (url.pathname.endsWith("/best-sellers")) {
        return Response.json({ ok: true, products: [{ id: `mv${url.searchParams.get("limit")}` }] });
      }
      if (url.pathname.endsWith("/selection")) {
        return Response.json({ ok: true, products: [{ id: `sel:${url.searchParams.get("ids")}` }] });
      }
      return Response.json({ data: { products: [{ id: `nov${url.searchParams.get("limit")}` }] } });
    });
    vi.stubGlobal("fetch", fetchMock);
    return fetchMock;
  }

  it("carga cada sección de productos por su id y según su modo", async () => {
    tiendaConRutas();
    const store = {
      ...DEFAULT_STORE,
      sections: [
        seccion("s1", { title: "A", mode: "best_sellers", count: 4, product_ids: [] }),
        seccion("s2", { title: "B", mode: "newest", count: 8, product_ids: [] }),
        seccion("s3", { title: "C", mode: "manual", count: 4, product_ids: ["x", "y"] }),
        seccion("s4", { title: "D" }, "categories"),
        seccion("s5", { title: "E", body: "", cta_label: "", cta_href: "" }, "text"),
      ],
    } as Store;
    expect(await loadHomeProducts(store)).toEqual({
      s1: [{ id: "mv4" }],
      s2: [{ id: "nov8" }],
      s3: [{ id: "sel:x,y" }],
    });
  });

  it("sin secciones de productos no pide nada", async () => {
    const fetchMock = tiendaConRutas();
    expect(await loadHomeProducts({ ...DEFAULT_STORE, sections: [] } as Store)).toEqual({});
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("si la API falla deja la sección vacía", async () => {
    responder(new Error("sin red"));
    const store = {
      ...DEFAULT_STORE,
      sections: [seccion("s1", { title: "A", mode: "best_sellers", count: 4, product_ids: [] })],
    } as Store;
    expect(await loadHomeProducts(store)).toEqual({ s1: [] });
  });
});
