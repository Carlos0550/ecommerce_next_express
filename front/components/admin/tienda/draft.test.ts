import { describe, expect, it } from "vitest";
import { DEFAULT_STORE, type DeliveryOption, type Store, type StoreSection } from "@/lib/shop/store-config";
import { moveItem, newSection, sameStore, validateStore } from "./draft";

const entrega = (extra: Partial<DeliveryOption> = {}): DeliveryOption => ({
  id: "e1",
  name: "Envío",
  detail: null,
  kind: "shipping",
  pricing: "fixed",
  price: 1500,
  free_from: null,
  active: true,
  ...extra,
});

const texto = (extra: Partial<Extract<StoreSection, { type: "text" }>["data"]> = {}): StoreSection => ({
  id: "s1",
  type: "text",
  hidden: false,
  data: { title: "Hola", body: "", cta_label: "", cta_href: "", ...extra },
});

const tienda = (extra: Partial<Store> = {}): Store => ({
  ...DEFAULT_STORE,
  banner: { ...DEFAULT_STORE.banner },
  announcement: { enabled: false, text: "", link: null },
  sections: [],
  delivery_options: [],
  ...extra,
});

const paths = (s: Store) => validateStore(s).map((e) => e.path);

describe("validateStore", () => {
  it("el banner no necesita foto", () => {
    expect(paths(tienda({ banner: { ...DEFAULT_STORE.banner, image: "" } }))).toEqual([]);
  });

  it("con el banner apagado el título no es obligatorio", () => {
    expect(paths(tienda({ banner: { ...DEFAULT_STORE.banner, enabled: false, title_main: "" } }))).toEqual([]);
  });

  it("acepta una tienda completa", () => {
    expect(validateStore(tienda({ sections: [texto()], delivery_options: [entrega()] }))).toEqual([]);
  });

  it.each([
    ["banner sin título principal", () => tienda({ banner: { ...DEFAULT_STORE.banner, title_main: "  " } }), "banner.title_main"],
    [
      "anuncio prendido sin texto",
      () => tienda({ announcement: { enabled: true, text: " ", link: null } }),
      "announcement.text",
    ],
    ["sección de texto sin título", () => tienda({ sections: [texto({ title: "" })] }), "sections.0.data.title"],
    [
      "botón con etiqueta y sin enlace",
      () => tienda({ sections: [texto({ cta_label: "Ver", cta_href: "" })] }),
      "sections.0.data.cta_href",
    ],
    [
      "enlace javascript:",
      () => tienda({ sections: [texto({ cta_label: "Ver", cta_href: "javascript:alert(1)" })] }),
      "sections.0.data.cta_href",
    ],
    ["entrega sin nombre", () => tienda({ delivery_options: [entrega({ name: " " })] }), "delivery_options.0.name"],
    [
      "entrega fija sin precio",
      () => tienda({ delivery_options: [entrega({ price: null })] }),
      "delivery_options.0.price",
    ],
    [
      "entrega fija con precio 0",
      () => tienda({ delivery_options: [entrega({ price: 0 })] }),
      "delivery_options.0.price",
    ],
    [
      "gratis desde 0",
      () => tienda({ delivery_options: [entrega({ free_from: 0 })] }),
      "delivery_options.0.free_from",
    ],
    [
      "banner con título pasado de 40",
      () => tienda({ banner: { ...DEFAULT_STORE.banner, eyebrow: "x".repeat(81) } }),
      "banner.eyebrow",
    ],
    [
      "anuncio de más de 140",
      () => tienda({ announcement: { enabled: true, text: "x".repeat(141), link: null } }),
      "announcement.text",
    ],
  ])("marca %s en su campo", (_n, armar, path) => {
    expect(paths(armar())).toContain(path);
  });

  it("indica el índice de la sección con error", () => {
    expect(paths(tienda({ sections: [texto(), { ...texto({ title: "" }), id: "s2" }] }))).toEqual([
      "sections.1.data.title",
    ]);
  });

  it("no exige título a image_text ni a benefits pero sí a sus ítems", () => {
    const imageText: StoreSection = {
      id: "a",
      type: "image_text",
      hidden: false,
      data: { panels: [{ title: "", body: "", cta_label: "", cta_href: "", image: "" }] },
    };
    const benefits: StoreSection = {
      id: "b",
      type: "benefits",
      hidden: false,
      data: { items: [{ icon: "star", title: "", detail: "" }] },
    };
    const errores = paths(tienda({ sections: [imageText, benefits] }));
    expect(errores).toEqual(
      expect.arrayContaining([
        "sections.0.data.panels.0.title",
        "sections.0.data.panels.0.image",
        "sections.1.data.items.0.title",
      ]),
    );
    expect(errores.some((p) => p === "sections.0.data.title" || p === "sections.1.data.title")).toBe(false);
  });

  it("pide al menos un producto en modo manual y ninguno en los otros", () => {
    const productos = (mode: "manual" | "newest", product_ids: string[]): StoreSection => ({
      id: "p",
      type: "products",
      hidden: false,
      data: { title: "Elegidos", mode, count: 4, product_ids },
    });
    expect(paths(tienda({ sections: [productos("manual", [])] }))).toContain("sections.0.data.product_ids");
    expect(paths(tienda({ sections: [productos("manual", ["a"])] }))).toEqual([]);
    expect(paths(tienda({ sections: [productos("newest", [])] }))).toEqual([]);
  });

  it("limita a 20 secciones y 10 entregas", () => {
    const veintiuna = Array.from({ length: 21 }, (_, i) => ({ ...texto(), id: `s${i}` }));
    const once = Array.from({ length: 11 }, (_, i) => entrega({ id: `e${i}` }));
    expect(paths(tienda({ sections: veintiuna })).length).toBeGreaterThan(0);
    expect(paths(tienda({ delivery_options: once })).length).toBeGreaterThan(0);
    expect(paths(tienda({ sections: veintiuna.slice(0, 20) }))).toEqual([]);
  });

  it.each([
    ["enlace de más de 240", () => tienda({ sections: [texto({ cta_label: "Ver", cta_href: `/${"a".repeat(240)}` })] }), "sections.0.data.cta_href"],
    ["precio por encima del máximo", () => tienda({ delivery_options: [entrega({ price: 10000000000 })] }), "delivery_options.0.price"],
    ["precio con tres decimales", () => tienda({ delivery_options: [entrega({ price: 10.123 })] }), "delivery_options.0.price"],
    ["gratis desde por encima del máximo", () => tienda({ delivery_options: [entrega({ free_from: 10000000000 })] }), "delivery_options.0.free_from"],
    ["gratis desde con tres decimales", () => tienda({ delivery_options: [entrega({ free_from: 5.555 })] }), "delivery_options.0.free_from"],
    ["gratis desde en 0 sin precio fijo", () => tienda({ delivery_options: [entrega({ pricing: "free", price: null, free_from: 0 })] }), "delivery_options.0.free_from"],
    ["detalle de más de 120", () => tienda({ delivery_options: [entrega({ detail: "x".repeat(121) })] }), "delivery_options.0.detail"],
  ])("marca %s", (_n, armar, path) => {
    expect(paths(armar())).toContain(path);
  });

  it.each([
    ["image_text sin paneles", { id: "a", type: "image_text", hidden: false, data: { panels: [] } }, "sections.0.data.panels"],
    [
      "image_text con 3 paneles",
      {
        id: "a",
        type: "image_text",
        hidden: false,
        data: { panels: Array.from({ length: 3 }, () => ({ title: "t", body: "", cta_label: "", cta_href: "", image: "scene:crema" })) },
      },
      "sections.0.data.panels",
    ],
    ["benefits sin ítems", { id: "a", type: "benefits", hidden: false, data: { items: [] } }, "sections.0.data.items"],
    [
      "benefits con 5 ítems",
      { id: "a", type: "benefits", hidden: false, data: { items: Array.from({ length: 5 }, () => ({ icon: "star", title: "t", detail: "" })) } },
      "sections.0.data.items",
    ],
    [
      "benefits con ícono inválido",
      { id: "a", type: "benefits", hidden: false, data: { items: [{ icon: "nada", title: "t", detail: "" }] } },
      "sections.0.data.items.0.icon",
    ],
    [
      "grilla con 1 imagen",
      { id: "a", type: "image_grid", hidden: false, data: { title: "t", link_label: "", link_href: "", items: [{ image: "scene:crema", title: "a", href: "" }] } },
      "sections.0.data.items",
    ],
    [
      "grilla con 5 imágenes",
      {
        id: "a",
        type: "image_grid",
        hidden: false,
        data: { title: "t", link_label: "", link_href: "", items: Array.from({ length: 5 }, () => ({ image: "scene:crema", title: "a", href: "" })) },
      },
      "sections.0.data.items",
    ],
    [
      "grilla con enlace javascript:",
      { id: "a", type: "image_grid", hidden: false, data: { title: "t", link_label: "", link_href: "javascript:x", items: [{ image: "scene:crema", title: "a", href: "" }, { image: "scene:crema", title: "b", href: "" }] } },
      "sections.0.data.link_href",
    ],
    [
      "grilla con imagen sin elegir",
      { id: "a", type: "image_grid", hidden: false, data: { title: "t", link_label: "", link_href: "", items: [{ image: "", title: "a", href: "" }, { image: "scene:crema", title: "b", href: "" }] } },
      "sections.0.data.items.0.image",
    ],
    [
      "productos manual con 9",
      { id: "a", type: "products", hidden: false, data: { title: "t", mode: "manual", count: 4, product_ids: Array.from({ length: 9 }, (_, i) => `id${i}`) } },
      "sections.0.data.product_ids",
    ],
    ["categorías sin título", { id: "a", type: "categories", hidden: false, data: { title: "" } }, "sections.0.data.title"],
  ])("sección inválida: %s", (_n, seccion, path) => {
    expect(paths(tienda({ sections: [seccion as unknown as StoreSection] }))).toContain(path);
  });

  it("cada error trae un mensaje no vacío", () => {
    const errores = validateStore(tienda({ delivery_options: [entrega({ name: "", price: 0 })] }));
    expect(errores.length).toBeGreaterThanOrEqual(2);
    for (const e of errores) expect(e.message.trim()).not.toBe("");
  });
});

describe("sameStore", () => {
  it("es verdadero para copias profundas", () => {
    const a = tienda({ sections: [texto()], delivery_options: [entrega()] });
    expect(sameStore(a, structuredClone(a))).toBe(true);
  });

  it("detecta listas de distinto largo, claves distintas y arreglo contra objeto", () => {
    const base = tienda({ sections: [texto()] });
    expect(sameStore(base, tienda({ sections: [texto(), texto()] }))).toBe(false);
    expect(sameStore(base, { ...base, extra: 1 } as unknown as Store)).toBe(false);
    expect(sameStore(base, { ...base, sections: {} } as unknown as Store)).toBe(false);
    expect(sameStore(base, { ...base, announcement: null } as unknown as Store)).toBe(false);
  });

  it.each([
    ["visible", (s: Store) => ({ ...s, visible: !s.visible })],
    ["paleta", (s: Store) => ({ ...s, palette: "bordo" as const })],
    ["texto del anuncio", (s: Store) => ({ ...s, announcement: { ...s.announcement, text: "otro" } })],
    ["banner", (s: Store) => ({ ...s, banner: { ...s.banner, title_main: "otro" } })],
    ["dato de una sección", (s: Store) => ({ ...s, sections: [texto({ title: "otro" })] })],
    ["orden de entregas", (s: Store) => ({ ...s, delivery_options: [...s.delivery_options].reverse() })],
    ["precio de una entrega", (s: Store) => ({ ...s, delivery_options: [entrega({ id: "e1", price: 1600 }), s.delivery_options[1]!] })],
  ])("detecta cambio en %s", (_n, cambiar) => {
    const base = tienda({ sections: [texto()], delivery_options: [entrega({ id: "e1" }), entrega({ id: "e2", name: "Otro" })] });
    expect(sameStore(base, cambiar(base))).toBe(false);
  });
});

describe("moveItem", () => {
  it.each([
    [[1, 2, 3, 4], 0, 2, [2, 3, 1, 4]],
    [[1, 2, 3, 4], 3, 0, [4, 1, 2, 3]],
    [[1, 2, 3], 1, 1, [1, 2, 3]],
    [[1, 2, 3], 0, 5, [1, 2, 3]],
    [[1, 2, 3], 1, -1, [1, 2, 3]],
  ])("mueve %j de %i a %i", (lista, from, to, esperado) => {
    expect(moveItem(lista, from, to)).toEqual(esperado);
  });

  it("no modifica la lista original", () => {
    const original = [1, 2, 3];
    moveItem(original, 0, 2);
    expect(original).toEqual([1, 2, 3]);
  });
});

describe("newSection", () => {
  it.each(["text", "image_text", "benefits", "image_grid", "products", "categories"] as const)(
    "crea una sección %s visible y con id",
    (type) => {
      const s = newSection(type);
      expect(s.type).toBe(type);
      expect(s.hidden).toBe(false);
      expect(s.id).not.toBe("");
    },
  );

  it("ids distintos en cada llamada", () => {
    expect(newSection("text").id).not.toBe(newSection("text").id);
  });

  it("arranca con la cantidad mínima de elementos y productos automáticos", () => {
    const panel = newSection("image_text");
    const beneficios = newSection("benefits");
    const grilla = newSection("image_grid");
    const productos = newSection("products");
    if (panel.type !== "image_text" || beneficios.type !== "benefits" || grilla.type !== "image_grid" || productos.type !== "products") {
      throw new Error("tipo");
    }
    expect(panel.data.panels).toHaveLength(1);
    expect(beneficios.data.items).toHaveLength(1);
    expect(grilla.data.items).toHaveLength(2);
    expect(productos.data.mode).toBe("best_sellers");
    expect(productos.data.count).toBe(4);
    expect(productos.data.product_ids).toEqual([]);
  });

  it("una sección nueva sin completar no valida", () => {
    expect(validateStore(tienda({ sections: [newSection("text")] })).length).toBeGreaterThan(0);
  });
});
