import { afterEach, describe, expect, it, vi } from "vitest";
import {
  CC_PAYMENT_LABELS,
  CC_PAYMENT_METHODS,
  ClienteCCFormSchema,
  DeudaBulkFormSchema,
  DeudaEditSchema,
  PagoFormSchema,
  parseARS,
  parseProductosPreview,
  todayIso,
} from "@/lib/schemas/cuenta-corriente";
import { parsear } from "@/test/schema-helpers";

describe("ClienteCCFormSchema", () => {
  const valido = { nombre: "Ana", telefono: "1155550000" };

  it("acepta un cliente mínimo", () => {
    const r = parsear(ClienteCCFormSchema, valido);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual(valido);
  });

  it("acepta un cliente completo", () => {
    const completo = {
      ...valido,
      email: "ana@mail.com",
      direccion: "Calle 1",
      notas: "vip",
    };
    const r = parsear(ClienteCCFormSchema, completo);
    expect(r.data).toEqual(completo);
  });

  it.each([["nombre", "El nombre es obligatorio"], ["telefono", "El teléfono es obligatorio"]])(
    "rechaza %s vacío con '%s'",
    (campo, mensaje) => {
      const r = parsear(ClienteCCFormSchema, { ...valido, [campo]: "" });
      expect(r.fallas).toEqual([{ path: campo, message: mensaje }]);
    }
  );

  it.each([["nombre"], ["telefono"]])("rechaza que falte %s", (campo) => {
    const r = parsear(ClienteCCFormSchema, { ...valido, [campo]: undefined });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual([campo]);
  });

  it.each([[""], ["a@b.co"], ["nombre.apellido+tag@dominio.com.ar"], [undefined]])(
    "acepta el email %j",
    (email) => {
      expect(parsear(ClienteCCFormSchema, { ...valido, email }).ok).toBe(true);
    }
  );

  it.each([["sin-arroba"], ["a@"], ["@b.com"], ["a b@c.com"], [" "]])(
    "rechaza el email %j con 'Email inválido' en email",
    (email) => {
      const r = parsear(ClienteCCFormSchema, { ...valido, email });
      expect(r.ok).toBe(false);
      expect(r.fallas.every((f) => f.path === "email")).toBe(true);
      expect(r.fallas.map((f) => f.message)).toContain("Email inválido");
    }
  );

  it.each([[5], [null]])("rechaza el email %j que no es string en email", (email) => {
    const r = parsear(ClienteCCFormSchema, { ...valido, email });
    expect(r.ok).toBe(false);
    expect(r.fallas.every((f) => f.path === "email")).toBe(true);
  });
});

describe("DeudaBulkFormSchema", () => {
  const valido = { productos: "1 Labial 100", fecha_default: "2026-03-09" };

  it("acepta datos válidos", () => {
    const r = parsear(DeudaBulkFormSchema, valido);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual(valido);
  });

  it("rechaza productos vacío con 'Cargá al menos un producto' en productos", () => {
    const r = parsear(DeudaBulkFormSchema, { ...valido, productos: "" });
    expect(r.fallas).toEqual([
      { path: "productos", message: "Cargá al menos un producto" },
    ]);
  });

  it.each([[""], ["09/03/2026"], ["2026-3-9"], ["2026-03-09T00:00"], ["x"]])(
    "rechaza fecha_default %j con 'Fecha inválida' en fecha_default",
    (fecha_default) => {
      const r = parsear(DeudaBulkFormSchema, { ...valido, fecha_default });
      expect(r.fallas).toEqual([
        { path: "fecha_default", message: "Fecha inválida" },
      ]);
    }
  );

  it("rechaza que falte fecha_default en fecha_default", () => {
    const r = parsear(DeudaBulkFormSchema, { productos: "x" });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.path)).toEqual(["fecha_default"]);
  });
});

describe("DeudaEditSchema", () => {
  const valido = {
    cantidad: "2",
    titulo: "Labial",
    precio_unit: "150.5",
    fecha: "2026-03-09",
  };

  it("acepta datos válidos y convierte cantidad y precio_unit a número", () => {
    const r = parsear(DeudaEditSchema, valido);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual({ ...valido, cantidad: 2, precio_unit: 150.5 });
  });

  it("conserva notas cuando vienen", () => {
    const r = parsear(DeudaEditSchema, { ...valido, notas: "n" });
    expect((r.data as { notas: string }).notas).toBe("n");
  });

  it.each([
    ["1", 1],
    [7, 7],
    [" 3 ", 3],
    ["1e1", 10],
  ])("cantidad %j se transforma en %j", (cantidad, esperado) => {
    const r = parsear(DeudaEditSchema, { ...valido, cantidad });
    expect(r.ok).toBe(true);
    expect((r.data as { cantidad: number }).cantidad).toBe(esperado);
  });

  it.each([[0], ["0"], [""], [-1], ["-4"], [null]])(
    "rechaza cantidad %j con 'La cantidad debe ser mayor a 0' en cantidad",
    (cantidad) => {
      const r = parsear(DeudaEditSchema, { ...valido, cantidad });
      expect(r.fallas).toEqual([
        { path: "cantidad", message: "La cantidad debe ser mayor a 0" },
      ]);
    }
  );

  it.each([["2.5"], [1.1], ["abc"], [NaN], [undefined]])(
    "rechaza cantidad %j que no es entero en el campo cantidad",
    (cantidad) => {
      const r = parsear(DeudaEditSchema, { ...valido, cantidad });
      expect(r.ok).toBe(false);
      expect(r.fallas.every((f) => f.path === "cantidad")).toBe(true);
    }
  );

  it("rechaza una cantidad decimal negativa también por no ser positiva", () => {
    const r = parsear(DeudaEditSchema, { ...valido, cantidad: "-2.5" });
    expect(r.ok).toBe(false);
    expect(r.fallas.map((f) => f.message)).toContain(
      "La cantidad debe ser mayor a 0"
    );
  });

  it("rechaza titulo vacío con 'Requerido' en titulo", () => {
    const r = parsear(DeudaEditSchema, { ...valido, titulo: "" });
    expect(r.fallas).toEqual([{ path: "titulo", message: "Requerido" }]);
  });

  it.each([["0.01", 0.01], [5, 5], [" 9 ", 9]])(
    "precio_unit %j se transforma en %j",
    (precio_unit, esperado) => {
      const r = parsear(DeudaEditSchema, { ...valido, precio_unit });
      expect((r.data as { precio_unit: number }).precio_unit).toBe(esperado);
    }
  );

  it.each([[0], ["0"], [""], [-1], ["-0.5"], [null]])(
    "rechaza precio_unit %j con 'El precio debe ser mayor a 0' en precio_unit",
    (precio_unit) => {
      const r = parsear(DeudaEditSchema, { ...valido, precio_unit });
      expect(r.fallas).toEqual([
        { path: "precio_unit", message: "El precio debe ser mayor a 0" },
      ]);
    }
  );

  it.each([["abc"], [NaN], [undefined]])(
    "rechaza precio_unit %j no numérico en el campo precio_unit",
    (precio_unit) => {
      const r = parsear(DeudaEditSchema, { ...valido, precio_unit });
      expect(r.ok).toBe(false);
      expect(r.fallas.map((f) => f.path)).toEqual(["precio_unit"]);
    }
  );

  it.each([[""], ["09-03-2026"], ["2026-03-9"], ["mañana"]])(
    "rechaza fecha %j con 'Fecha inválida' en fecha",
    (fecha) => {
      const r = parsear(DeudaEditSchema, { ...valido, fecha });
      expect(r.fallas).toEqual([{ path: "fecha", message: "Fecha inválida" }]);
    }
  );
});

describe("PagoFormSchema", () => {
  const valido = {
    monto: "500",
    payment_method: "TARJETA",
    fecha: "2026-03-09",
  };

  it("acepta un pago válido y convierte monto a número", () => {
    const r = parsear(PagoFormSchema, valido);
    expect(r.ok).toBe(true);
    expect(r.data).toEqual({ ...valido, monto: 500 });
  });

  it("conserva notas cuando vienen", () => {
    const r = parsear(PagoFormSchema, { ...valido, notas: "n" });
    expect((r.data as { notas: string }).notas).toBe("n");
  });

  it.each([["0.5", 0.5], [10, 10], [" 3 ", 3]])(
    "monto %j se transforma en %j",
    (monto, esperado) => {
      const r = parsear(PagoFormSchema, { ...valido, monto });
      expect((r.data as { monto: number }).monto).toBe(esperado);
    }
  );

  it.each([[0], ["0"], [""], [-1], ["-20"], [null]])(
    "rechaza monto %j con 'El monto debe ser mayor a 0' en monto",
    (monto) => {
      const r = parsear(PagoFormSchema, { ...valido, monto });
      expect(r.fallas).toEqual([
        { path: "monto", message: "El monto debe ser mayor a 0" },
      ]);
    }
  );

  it.each([["abc"], [NaN], [undefined]])(
    "rechaza monto %j no numérico en el campo monto",
    (monto) => {
      const r = parsear(PagoFormSchema, { ...valido, monto });
      expect(r.ok).toBe(false);
      expect(r.fallas.map((f) => f.path)).toEqual(["monto"]);
    }
  );

  it.each(CC_PAYMENT_METHODS.map((m) => [m]))(
    "acepta el método de pago %s",
    (payment_method) => {
      expect(parsear(PagoFormSchema, { ...valido, payment_method }).ok).toBe(true);
    }
  );

  it.each([["CHEQUE"], ["tarjeta"], [""], [undefined]])(
    "rechaza el método de pago %j en payment_method",
    (payment_method) => {
      const r = parsear(PagoFormSchema, { ...valido, payment_method });
      expect(r.ok).toBe(false);
      expect(r.fallas.map((f) => f.path)).toEqual(["payment_method"]);
    }
  );

  it.each([[""], ["09/03/2026"], ["2026-03-09T10:00"]])(
    "rechaza fecha %j con 'Fecha inválida' en fecha",
    (fecha) => {
      const r = parsear(PagoFormSchema, { ...valido, fecha });
      expect(r.fallas).toEqual([{ path: "fecha", message: "Fecha inválida" }]);
    }
  );
});

describe("CC_PAYMENT_LABELS", () => {
  it("tiene una etiqueta para cada método de pago", () => {
    expect(CC_PAYMENT_METHODS.map((m) => CC_PAYMENT_LABELS[m])).toEqual([
      "Efectivo",
      "Tarjeta",
      "Transferencia",
      "QR",
      "Ninguno",
    ]);
  });
});

describe("parseARS", () => {
  it.each([
    ["1.234,50", 1234.5],
    ["1,234.50", 1234.5],
    ["1.234.567,89", 1234567.89],
    ["1,234,567.89", 1234567.89],
    ["1234,50", 1234.5],
    ["1234.50", 1234.5],
    ["1,5", 1.5],
    ["1.500,5", 1500.5],
    ["1.234", 1.234],
    ["  12 3 ", 123],
    ["-5", -5],
    ["0", 0],
  ])("convierte %j en %j", (entrada, esperado) => {
    expect(parseARS(entrada)).toBeCloseTo(esperado, 6);
  });

  it.each([[""], ["   "], ["abc"], ["..."]])("devuelve NaN para %j", (entrada) => {
    expect(parseARS(entrada)).toBeNaN();
  });
});

describe("parseProductosPreview", () => {
  it.each([[""], ["   "], ["\n\n"], [" \r\n \r\n"]])(
    "devuelve una lista vacía para %j",
    (texto) => {
      expect(parseProductosPreview(texto)).toEqual([]);
    }
  );

  it("calcula cantidad, título, precio y total de cada línea", () => {
    expect(
      parseProductosPreview("2 Labial rojo 1.500,50\n3 Gloss 100")
    ).toEqual([
      { cantidad: 2, titulo: "Labial rojo", precio_unit: 1500.5, total: 3001 },
      { cantidad: 3, titulo: "Gloss", precio_unit: 100, total: 300 },
    ]);
  });

  it("acepta saltos CRLF e ignora líneas en blanco al numerar", () => {
    const r = parseProductosPreview("1 A 10\r\n\r\n  \r\nmal");
    expect(r).toHaveLength(2);
    expect(r[1]!.error).toBe("Línea 2: formato inválido (CANT TITULO PRECIO)");
  });

  it.each([
    ["Labial 10"],
    ["1 Labial"],
    ["x 1 10"],
    ["1 Labial diez"],
  ])("marca %j con formato inválido", (linea) => {
    expect(parseProductosPreview(linea)).toEqual([
      {
        cantidad: 0,
        titulo: linea,
        precio_unit: 0,
        total: 0,
        error: "Línea 1: formato inválido (CANT TITULO PRECIO)",
      },
    ]);
  });

  it.each([["-5"], ["..."], [",,"]])(
    "marca el precio %s como inválido conservando cantidad y título",
    (precio) => {
      expect(parseProductosPreview(`4 Gloss ${precio}`)).toEqual([
        {
          cantidad: 4,
          titulo: "Gloss",
          precio_unit: 0,
          total: 0,
          error: `Línea 1: precio inválido (${precio})`,
        },
      ]);
    }
  );

  it.each([
    ["0 Gloss 5", 0, 5, 0],
    ["3 Gloss 0", 3, 0, 0],
  ])("acepta %j con total calculado", (linea, cantidad, precio, total) => {
    expect(parseProductosPreview(linea)).toEqual([
      { cantidad, titulo: "Gloss", precio_unit: precio, total },
    ]);
  });

  it("numera el error según la posición de la línea", () => {
    const r = parseProductosPreview("1 A 10\n2 B 20\nroto");
    expect(r.map((l) => l.error)).toEqual([
      undefined,
      undefined,
      "Línea 3: formato inválido (CANT TITULO PRECIO)",
    ]);
  });
});

describe("todayIso", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it.each([
    [new Date(2026, 2, 9, 12, 0, 0), "2026-03-09"],
    [new Date(2026, 0, 1, 0, 0, 0), "2026-01-01"],
    [new Date(2026, 11, 31, 23, 59, 59), "2026-12-31"],
    [new Date(2028, 1, 29, 8, 0, 0), "2028-02-29"],
  ])("formatea %s como %s", (fecha, esperado) => {
    vi.useFakeTimers();
    vi.setSystemTime(fecha);
    expect(todayIso()).toBe(esperado);
  });
});
