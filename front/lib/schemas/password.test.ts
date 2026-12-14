import { describe, expect, it } from "vitest";
import { NewPasswordSchema, PasswordSchema } from "@/lib/schemas/password";
import { parsear } from "@/test/schema-helpers";

describe("PasswordSchema", () => {
  it.each([["Abc123"], ["aB3456"], ["Contraseña1"], ["Aa1!@#$%"], ["ñÑaB1x"]])(
    "acepta %j",
    (password) => {
      expect(parsear(PasswordSchema, password)).toEqual({
        ok: true,
        data: password,
        fallas: [],
      });
    }
  );

  it.each([
    ["Ab1", "Mínimo 6 caracteres"],
    ["Abcde", "Mínimo 6 caracteres"],
    ["ABCDE1", "Tiene que tener una minúscula"],
    ["ÑÑÑÑA1", "Tiene que tener una minúscula"],
    ["abcde1", "Tiene que tener una mayúscula"],
    ["ñññña1", "Tiene que tener una mayúscula"],
    ["Abcdef", "Tiene que tener un número"],
  ])("rechaza %j con %j", (password, mensaje) => {
    const r = parsear(PasswordSchema, password);
    expect(r.ok).toBe(false);
    expect(r.fallas[0]).toEqual({ path: "", message: mensaje });
  });

  it("cuenta caracteres y no bytes", () => {
    expect(parsear(PasswordSchema, "Ab1😀😀").ok).toBe(false);
    expect(parsear(PasswordSchema, "Ab1c😀😀").ok).toBe(true);
  });

  it("informa todas las reglas que faltan", () => {
    expect(parsear(PasswordSchema, "").fallas.map((f) => f.message)).toEqual([
      "Mínimo 6 caracteres",
      "Tiene que tener una minúscula",
      "Tiene que tener una mayúscula",
      "Tiene que tener un número",
    ]);
  });
});

describe("NewPasswordSchema", () => {
  it("acepta dos contraseñas iguales y válidas", () => {
    expect(
      parsear(NewPasswordSchema, { password: "Nueva123", confirm: "Nueva123" }).ok
    ).toBe(true);
  });

  it("marca en confirm cuando no coinciden", () => {
    const r = parsear(NewPasswordSchema, { password: "Nueva123", confirm: "Nueva124" });
    expect(r.fallas).toEqual([
      { path: "confirm", message: "Las contraseñas no coinciden" },
    ]);
  });

  it("marca la regla en password y la diferencia en confirm", () => {
    const r = parsear(NewPasswordSchema, { password: "abc", confirm: "xyz" });
    expect(r.fallas).toEqual(
      expect.arrayContaining([
        { path: "password", message: "Mínimo 6 caracteres" },
        { path: "confirm", message: "Las contraseñas no coinciden" },
      ])
    );
  });
});
