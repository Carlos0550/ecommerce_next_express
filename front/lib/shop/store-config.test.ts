import { describe, expect, it } from "vitest";
import {
  DEFAULT_STORE,
  SCENE_IDS,
  assignCategoryScenes,
  categorySceneId,
  deliveryPriceLabel,
  isPalette,
  normalizeStore,
  deliveryCost,
  freeShippingGap,
  isSafeHref,
  sceneFrom,
  type DeliveryOption,
} from "@/lib/shop/store-config";

const opcion = (parcial: Partial<DeliveryOption>): DeliveryOption => ({
  id: "d1",
  name: "Envío",
  detail: null,
  kind: "shipping",
  pricing: "fixed",
  price: 1500,
  free_from: null,
  active: true,
  ...parcial,
});

describe("deliveryCost", () => {
  it.each([
    ["free", { pricing: "free", price: null }, 5000, 0],
    ["arrange", { pricing: "arrange", price: null }, 5000, 0],
    ["fixed sin free_from", { pricing: "fixed", price: 1500, free_from: null }, 5000, 1500],
    ["fixed bajo free_from", { pricing: "fixed", price: 1500, free_from: 10000 }, 9999, 1500],
    ["fixed en el límite exacto", { pricing: "fixed", price: 1500, free_from: 10000 }, 10000, 0],
    ["fixed sobre free_from", { pricing: "fixed", price: 1500, free_from: 10000 }, 10001, 0],
    ["fixed con decimales", { pricing: "fixed", price: 1234.5, free_from: null }, 100, 1234.5],
  ] as const)("%s", (_caso, parcial, subtotal, esperado) => {
    expect(deliveryCost(opcion(parcial), subtotal)).toBe(esperado);
  });
});

describe("freeShippingGap", () => {
  const fija = (parcial: Partial<DeliveryOption>) =>
    opcion({ pricing: "fixed", price: 1500, free_from: 20000, ...parcial });

  it.each([
    ["debajo del 50 %", 9999],
    ["alcanzó el gratis", 20000],
    ["pasó el gratis", 25000],
  ])("sin aviso %s", (_caso, subtotal) => {
    expect(freeShippingGap([fija({})], subtotal)).toBeNull();
  });

  it.each([
    [10000, 10000],
    [15000, 5000],
    [19999, 1],
  ])("con subtotal %d faltan %d", (subtotal, missing) => {
    expect(freeShippingGap([fija({ name: "Moto" })], subtotal)).toEqual({ name: "Moto", missing });
  });

  it("elige la entrega de menor faltante", () => {
    const opciones = [
      fija({ id: "a", name: "Lejos", free_from: 40000 }),
      fija({ id: "b", name: "Cerca", free_from: 22000 }),
      fija({ id: "c", name: "Medio", free_from: 30000 }),
    ];
    expect(freeShippingGap(opciones, 20000)).toEqual({ name: "Cerca", missing: 2000 });
  });

  it("ignora las que no son fixed con free_from", () => {
    const opciones = [
      opcion({ pricing: "free", price: null }),
      opcion({ pricing: "arrange", price: null }),
      fija({ free_from: null }),
    ];
    expect(freeShippingGap(opciones, 15000)).toBeNull();
    expect(freeShippingGap([], 15000)).toBeNull();
  });
});

describe("isSafeHref", () => {
  it.each(["/", "/categoria", "/categoria/labiales?x=1", "https://cinnamon.test/x", "http://cinnamon.test"])(
    "acepta %s",
    (href) => expect(isSafeHref(href)).toBe(true),
  );

  it.each([
    "javascript:alert(1)",
    "JavaScript:alert(1)",
    " javascript:alert(1)",
    "data:text/html,<b>x</b>",
    "vbscript:x",
    "//evil.test",
    "/\\evil.test",
    "evil.test",
    "ftp://x.test",
    "/ruta con espacio",
    "https://a b.test",
    "/x\u0000y",
    "/x\ny",
    "/x\ty",
    "/x\u007fy",
    "\u0001/x",
  ])("rechaza %s", (href) => expect(isSafeHref(href)).toBe(false));
});

describe("sceneFrom", () => {
  it.each([
    ["scene:crema", "crema"],
    ["scene:banner", "banner"],
    ["scene:labial-grande", "labial-grande"],
  ])("%s", (imagen, id) => expect(sceneFrom(imagen)).toBe(id));

  it("una escena desconocida es crema", () => {
    expect(sceneFrom("scene:no-existe")).toBe("crema");
    expect(sceneFrom("cualquier cosa")).toBe("crema");
  });

  it.each(["https://cdn.test/a.png", "http://cdn.test/a.jpg"])("%s es una URL", (url) =>
    expect(sceneFrom(url)).toBeNull(),
  );
});

describe("DEFAULT_STORE", () => {
  it("es la tienda rosa, visible y con banner y novedades", () => {
    expect(DEFAULT_STORE.visible).toBe(true);
    expect(DEFAULT_STORE.palette).toBe("rosa");
    expect(DEFAULT_STORE.banner.title_main).not.toBe("");
    expect(DEFAULT_STORE.banner.enabled).toBe(true);
    expect(DEFAULT_STORE.banner.image).toBe("");
    expect(DEFAULT_STORE.sections.some((s) => s.type === "products")).toBe(true);
    expect(DEFAULT_STORE.delivery_options).toEqual([]);
  });
});

describe("isPalette y normalizeStore", () => {
  it.each(["rosa", "bordo", "dorado"])("%s es paleta", (p) => expect(isPalette(p)).toBe(true));
  it.each(["verde", "", null, 3])("%j no es paleta", (p) => expect(isPalette(p)).toBe(false));

  it.each([null, undefined, "x", 3])("%j no es una tienda", (v) => expect(normalizeStore(v)).toBeNull());

  it("completa lo que falta con los valores por defecto", () => {
    expect(normalizeStore({})).toEqual({
      visible: true,
      palette: "rosa",
      announcement: { enabled: false, text: "", link: null },
      banner: DEFAULT_STORE.banner,
      sections: [],
      delivery_options: [],
    });
  });

  it("respeta lo recibido y descarta lo inválido", () => {
    const store = normalizeStore({
      visible: false,
      palette: "dorado",
      announcement: { enabled: true, text: "Hola", link: "/x" },
      banner: { title_main: "Otro" },
      sections: [{ id: "a" }],
      delivery_options: "mal",
    })!;
    expect(store).toMatchObject({
      visible: false,
      palette: "dorado",
      announcement: { enabled: true, text: "Hola", link: "/x" },
      sections: [{ id: "a" }],
      delivery_options: [],
    });
    expect(store.banner.title_main).toBe("Otro");
    expect(store.banner.cta_label).toBe(DEFAULT_STORE.banner.cta_label);
    expect(store.banner.enabled).toBe(true);
  });
});

describe("deliveryPriceLabel", () => {
  const dinero = (n: number) => `$${n}`;
  it.each([
    [{ pricing: "arrange", price: null }, 0, "A coordinar"],
    [{ pricing: "free", price: null }, 0, "Gratis"],
    [{ pricing: "fixed", price: 1500, free_from: 10000 }, 5000, "$1500"],
    [{ pricing: "fixed", price: 1500, free_from: 10000 }, 10000, "Gratis"],
  ] as const)("%j con subtotal %d es %s", (parcial, subtotal, esperado) => {
    expect(deliveryPriceLabel(opcion(parcial), subtotal, dinero)).toBe(esperado);
  });
});

describe("escenas de categorías", () => {
  const cats = (n: number) => Array.from({ length: n }, (_, i) => ({ id: i + 1, slug: `cat-${i + 1}` }));

  it("categorySceneId es siempre la misma para la misma categoría y es una escena válida", () => {
    expect(categorySceneId("labiales")).toBe(categorySceneId("labiales"));
    expect(SCENE_IDS).toContain(categorySceneId("labiales"));
  });

  it("no repite escena mientras haya libres", () => {
    const escenas = [...assignCategoryScenes(cats(11)).values()];
    expect(new Set(escenas).size).toBe(11);
  });

  it("con más categorías que escenas repite pero asigna a todas", () => {
    expect(assignCategoryScenes(cats(15)).size).toBe(15);
  });

  it("el reparto no depende del orden recibido", () => {
    const orden = cats(8);
    const alReves = [...orden].reverse();
    expect([...assignCategoryScenes(orden)].sort()).toEqual([...assignCategoryScenes(alReves)].sort());
  });

  it("sin slug usa el id", () => {
    expect(assignCategoryScenes([{ id: 7 }]).get(7)).toBeDefined();
  });
});

describe("escenas de categorías con ids de texto", () => {
  const cats = Array.from({ length: 9 }, (_, i) => ({ id: `cmcat${String(i + 1).padStart(4, "0")}` as never, slug: undefined }));

  it("no repiten escena mientras haya libres", () => {
    expect(new Set(assignCategoryScenes(cats).values()).size).toBe(9);
  });

  it("el reparto no depende del orden recibido", () => {
    const a = assignCategoryScenes(cats);
    const b = assignCategoryScenes([...cats].reverse());
    expect([...a].sort()).toEqual([...b].sort());
  });

  it("categorySceneId es estable para un id de texto", () => {
    expect(categorySceneId("cmcat0001")).toBe(categorySceneId("cmcat0001"));
  });
});
