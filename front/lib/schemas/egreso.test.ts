import { describe, expect, it } from "vitest";
import {
  EGRESO_PAYMENT_METHODS,
  EgresoCategoryFormSchema,
  EgresoFormSchema,
} from "@/lib/schemas/egreso";
import { parsear } from "@/test/schema-helpers";

const valido = {
  title: "Alquiler",
  amount: "1500.5",
  payment_method: "EFECTIVO",
  category_id: "c1",
  egreso_date: "2026-03-09",
};

describe("EgresoFormSchema", () => {
  it("acepta un egreso válido y convierte amount a número", () => {
    const r = parsear(EgresoFormSchema, valido);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual({ ...valido, amount: 1500.5 });
  });

  it("conserva description cuando viene", () => {
    const r = parsear(EgresoFormSchema, { ...valido, description: "nota" });
    expect((r.data as { description: string }).description).toBe("nota");
  });

  it("rechaza title vacío con 'Requerido' en title", () => {
    const r = parsear(EgresoFormSchema, { ...valido, title: "" });
    expect(r.fallas).toEqual([{ path: "title", message: "Requerido" }]);
  });

  it("rechaza un egreso sin title en title", () => {
    const r = parsear(EgresoFormSchema, { ...valido, title: undefined });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual(["title"]);
  });

  it.each([
    ["12", 12],
    [12, 12],
    ["0.01", 0.01],
    [" 5 ", 5],
    ["1e3", 1000],
  ])("amount %j se transforma en %j", (amount, esperado) => {
    const r = parsear(EgresoFormSchema, { ...valido, amount });
    expect(r.ok).toBe(true);
    expect((r.data as { amount: number }).amount).toBe(esperado);
  });

  it.each([[0], ["0"], [""], ["   "], [-1], ["-5"], ["-0.5"], [null]])(
    "rechaza amount %j con 'Monto debe ser mayor a 0' en amount",
    (amount) => {
      const r = parsear(EgresoFormSchema, { ...valido, amount });
      expect(r.fallas).toEqual([
        { path: "amount", message: "Monto debe ser mayor a 0" },
      ]);
    }
  );

  it.each([["abc"], [NaN], [undefined], [{}]])(
    "rechaza amount %j no numérico en el campo amount",
    (amount) => {
      const r = parsear(EgresoFormSchema, { ...valido, amount });
      expect(r.ok).toBe(false);
      expect(r.fallas.map((f) => f.path)).toEqual(["amount"]);
    }
  );

  it.each(EGRESO_PAYMENT_METHODS.map((m) => [m]))(
    "acepta el método de pago %s",
    (payment_method) => {
      const r = parsear(EgresoFormSchema, { ...valido, payment_method });
      expect(r.ok).toBe(true);
    }
  );

  it.each([["CHEQUE"], ["efectivo"], [""], [undefined], [3]])(
    "rechaza el método de pago %j en payment_method",
    (payment_method) => {
      const r = parsear(EgresoFormSchema, { ...valido, payment_method });
      expect(r.ok).toBe(false);
      expect(r.fallas.map((f) => f.path)).toEqual(["payment_method"]);
    }
  );

  it("rechaza category_id vacío con 'Elegí una categoría' en category_id", () => {
    const r = parsear(EgresoFormSchema, { ...valido, category_id: "" });
    expect(r.fallas).toEqual([
      { path: "category_id", message: "Elegí una categoría" },
    ]);
  });

  it("rechaza un egreso sin category_id en category_id", () => {
    const r = parsear(EgresoFormSchema, { ...valido, category_id: undefined });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual(["category_id"]);
  });

  it.each([
    ["2026-01-31"],
    ["1999-12-01"],
  ])("acepta la fecha %s", (egreso_date) => {
    expect(parsear(EgresoFormSchema, { ...valido, egreso_date }).ok).toBe(true);
  });

  it.each([
    [""],
    ["09/03/2026"],
    ["2026-3-9"],
    ["2026-03-09T10:00:00"],
    [" 2026-03-09"],
    ["2026-03-09 "],
    ["hoy"],
  ])("rechaza la fecha %j con 'Fecha inválida' en egreso_date", (egreso_date) => {
    const r = parsear(EgresoFormSchema, { ...valido, egreso_date });
    expect(r.fallas).toEqual([
      { path: "egreso_date", message: "Fecha inválida" },
    ]);
  });

  it("informa todos los campos inválidos a la vez", () => {
    const r = parsear(EgresoFormSchema, {
      title: "",
      amount: 0,
      payment_method: "EFECTIVO",
      category_id: "",
      egreso_date: "x",
    });
    expect(r.fallas).toEqual(
      expect.arrayContaining([
        { path: "title", message: "Requerido" },
        { path: "amount", message: "Monto debe ser mayor a 0" },
        { path: "category_id", message: "Elegí una categoría" },
        { path: "egreso_date", message: "Fecha inválida" },
      ])
    );
    expect(r.fallas).toHaveLength(4);
  });
});

describe("EgresoCategoryFormSchema", () => {
  it.each([
    [{ title: "Servicios" }],
    [{ title: "Servicios", description: "luz y gas" }],
    [{ title: "Servicios", color: "" }],
    [{ title: "Servicios", color: "#fff" }],
    [{ title: "Servicios", color: "#FFAA00" }],
    [{ title: "Servicios", color: "#a1b2c3" }],
  ])("acepta %j", (entrada) => {
    const r = parsear(EgresoCategoryFormSchema, entrada);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual(entrada);
  });

  it("rechaza title vacío con 'Requerido' en title", () => {
    const r = parsear(EgresoCategoryFormSchema, { title: "" });
    expect(r.fallas).toEqual([{ path: "title", message: "Requerido" }]);
  });

  it.each([
    ["fff"],
    ["#ff"],
    ["#ffff"],
    ["#fffff"],
    ["#fffffff"],
    ["#ggg"],
    ["rojo"],
    [" #fff"],
    ["#fff "],
  ])("rechaza el color %j con 'Color inválido' en color", (color) => {
    const r = parsear(EgresoCategoryFormSchema, { title: "a", color });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual(["color"]);
    expect(r.fallas.map((f) => f.message)).toContain("Color inválido");
  });

  it("rechaza un color que no es string en color", () => {
    const r = parsear(EgresoCategoryFormSchema, { title: "a", color: 5 });
    expect(r.ok).toBe(false);
    expect(r.fallas.every((f) => f.path === "color")).toBe(true);
  });
});
