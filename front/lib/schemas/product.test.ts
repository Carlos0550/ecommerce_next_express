import { describe, expect, it } from "vitest";
import { CategoryFormSchema, ProductFormSchema } from "@/lib/schemas/product";
import { parsear } from "@/test/schema-helpers";

const base = { title: "Labial", price: "10", stock: "3" };

describe("ProductFormSchema", () => {
  it("acepta un producto mínimo válido y convierte price y stock a número", () => {
    const r = parsear(ProductFormSchema, base);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual({ title: "Labial", price: 10, stock: 3 });
  });

  it("conserva los campos opcionales cuando vienen", () => {
    const r = parsear(ProductFormSchema, {
      ...base,
      category_id: "c1",
    });
    expect(r.data).toEqual({
      title: "Labial",
      price: 10,
      stock: 3,
      category_id: "c1",
    });
  });

  it("descarta el sku, que ya no es parte del formulario", () => {
    const r = parsear(ProductFormSchema, { ...base, sku: "S-1" });
    expect(r.ok).toBe(true);
    expect(r.data).toEqual({ title: "Labial", price: 10, stock: 3 });
    expect(r.data).not.toHaveProperty("sku");
  });

  it("no exige sku", () => {
    expect(parsear(ProductFormSchema, base).ok).toBe(true);
  });

  it("rechaza title vacío con 'Requerido' en title", () => {
    const r = parsear(ProductFormSchema, { ...base, title: "" });
    expect(r.fallas).toEqual([{ path: "title", message: "Requerido" }]);
  });

  it("rechaza un producto sin title en title", () => {
    const r = parsear(ProductFormSchema, { price: "1", stock: "1" });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual(["title"]);
  });

  it.each([
    ["10", 10],
    [10, 10],
    ["10.5", 10.5],
    [0, 0],
    ["0", 0],
    [" 7 ", 7],
    ["1e2", 100],
  ])("price %j se transforma en %j", (price, esperado) => {
    const r = parsear(ProductFormSchema, { ...base, price });
    expect(r.ok).toBe(true);
    expect((r.data as { price: number }).price).toBe(esperado);
  });

  it.each([[""], ["   "], ["\t"]])("rechaza price vacío %j con 'Precio inválido' en price", (price) => {
    const r = parsear(ProductFormSchema, { ...base, price });
    expect(r.ok).toBe(false);
    expect(r.fallas).toEqual([{ path: "price", message: "Precio inválido" }]);
  });

  it.each([
    ["-1"],
    [-0.01],
    ["abc"],
    ["NaN"],
    [Infinity],
    ["Infinity"],
    ["1,5"],
  ])("rechaza price %j con 'Precio inválido' en price", (price) => {
    const r = parsear(ProductFormSchema, { ...base, price });
    expect(r.ok).toBe(false);
    expect(r.fallas).toEqual([{ path: "price", message: "Precio inválido" }]);
  });

  it.each([[null], [undefined], [true], [{}], [[]], [NaN]])(
    "rechaza price %j que no es string ni número, en el campo price",
    (price) => {
      const r = parsear(ProductFormSchema, { ...base, price });
      expect(r.ok).toBe(false);
      expect(r.fallas.length).toBeGreaterThan(0);
      expect(r.fallas.every((f) => f.path === "price")).toBe(true);
    }
  );

  it.each([
    ["3", 3],
    [3, 3],
    [0, 0],
    ["0", 0],
    ["", 0],
    ["  ", 0],
    ["1e2", 100],
  ])("stock %j se transforma en %j", (stock, esperado) => {
    const r = parsear(ProductFormSchema, { ...base, stock });
    expect(r.ok).toBe(true);
    expect((r.data as { stock: number }).stock).toBe(esperado);
  });

  it.each([
    ["1.5"],
    [2.5],
    ["-1"],
    [-3],
    ["abc"],
    [Infinity],
  ])("rechaza stock %j con 'Stock inválido' en stock", (stock) => {
    const r = parsear(ProductFormSchema, { ...base, stock });
    expect(r.ok).toBe(false);
    expect(r.fallas).toEqual([{ path: "stock", message: "Stock inválido" }]);
  });

  it.each([[null], [undefined], [false], [NaN]])(
    "rechaza stock %j que no es string ni número, en el campo stock",
    (stock) => {
      const r = parsear(ProductFormSchema, { ...base, stock });
      expect(r.ok).toBe(false);
      expect(r.fallas.every((f) => f.path === "stock")).toBe(true);
    }
  );

  it("informa todos los campos inválidos a la vez", () => {
    const r = parsear(ProductFormSchema, { title: "", price: "x", stock: "1.5" });
    expect(r.fallas).toEqual(
      expect.arrayContaining([
        { path: "title", message: "Requerido" },
        { path: "price", message: "Precio inválido" },
        { path: "stock", message: "Stock inválido" },
      ])
    );
    expect(r.fallas).toHaveLength(3);
  });

  it("descarta la descripción, que ya no existe en la API", () => {
    const r = parsear(ProductFormSchema, { ...base, description: "vieja" });
    expect(r.ok).toBe(true);
    expect(r.data).not.toHaveProperty("description");
  });

  it("rechaza category_id con un tipo que no es string", () => {
    const r = parsear(ProductFormSchema, { ...base, category_id: 5 });
    expect(r.ok).toBe(false);
    expect(r.fallas.every((f) => f.path === "category_id")).toBe(true);
  });
});

describe("CategoryFormSchema", () => {
  it.each([
    [{ title: "Labiales" }],
    [{ title: "Labiales", slug: "labiales" }],
    [{ title: "Labiales", slug: "" }],
  ])("acepta %j", (entrada) => {
    const r = parsear(CategoryFormSchema, entrada);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual(entrada);
  });

  it("rechaza title vacío con 'Requerido' en title", () => {
    const r = parsear(CategoryFormSchema, { title: "", slug: "x" });
    expect(r.fallas).toEqual([{ path: "title", message: "Requerido" }]);
  });

  it.each([[undefined], [null], [3]])("rechaza title %j en title", (title) => {
    const r = parsear(CategoryFormSchema, { title });
    expect(r.ok).toBe(false);
    expect(r.fallas.every((f) => f.path === "title")).toBe(true);
  });

  it("rechaza un slug que no es string en slug", () => {
    const r = parsear(CategoryFormSchema, { title: "a", slug: 4 });
    expect(r.ok).toBe(false);
    expect(r.fallas.every((f) => f.path === "slug")).toBe(true);
  });
});
