import { describe, expect, it } from "vitest";
import { parsePrice } from "@/lib/price";

describe("parsePrice", () => {
  it.each([
    ["1.500,50", 1500.5],
    ["8900,5", 8900.5],
    ["8.900", 8900],
    ["1.234.567", 1234567],
    ["8900", 8900],
    ["10.5", 10.5],
    ["0", 0],
    ["$ 8.900", 8900],
    ["  $1500  ", 1500],
    ["1.5", 1.5],
    ["1.2345", 1.2345],
    ["0,5", 0.5],
    ["12.345.678,9", 12345678.9],
    [".5", 0.5],
  ])("lee %j como %s", (texto, esperado) => {
    expect(parsePrice(texto)).toBe(esperado);
  });

  it.each([[""], ["   "], ["$"], ["$ "]])("%j es vacío y devuelve null", (texto) => {
    expect(parsePrice(texto)).toBeNull();
  });

  it.each([
    ["abc"],
    ["12abc"],
    ["-5"],
    ["-1,5"],
    ["NaN"],
    ["Infinity"],
    ["1,2,3"],
    ["1,5,"],
    ["1e999"],
    ["--1"],
    ["1.2.3"],
    ["9".repeat(400)],
  ])("%j es inválido y devuelve null", (texto) => {
    expect(parsePrice(texto)).toBeNull();
  });
});
