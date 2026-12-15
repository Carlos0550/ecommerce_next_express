import { afterEach, describe, expect, it, vi } from "vitest";
import {
  fetchBanner,
  fetchFaqs,
  fetchPublicCategories,
  fetchPublicProduct,
  fetchPublicProducts,
  fetchPublicProductsPage,
} from "@/lib/shop/server";

afterEach(() => vi.unstubAllGlobals());

function responder(respuesta: Response | Error) {
  const fetchMock = vi.fn(async () => {
    if (respuesta instanceof Error) throw respuesta;
    return respuesta;
  });
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

describe("fetchBanner", () => {
  it("devuelve la configuración guardada", async () => {
    const banner = { variant: "centered", image_source: "auto-products" };
    const fetchMock = responder(Response.json({ banner }));
    expect(await fetchBanner()).toEqual(banner);
    expect(fetchMock).toHaveBeenCalledWith(
      expect.stringMatching(/\/banner$/),
      expect.anything(),
    );
  });

  it.each([
    ["no hay banner guardado", () => Response.json({ banner: null })],
    ["la API responde con error", () => new Response(null, { status: 500 })],
    ["la API no responde", () => new Error("sin red")],
  ])("devuelve null si %s", async (_caso, respuesta) => {
    responder(respuesta());
    expect(await fetchBanner()).toBeNull();
  });
});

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
