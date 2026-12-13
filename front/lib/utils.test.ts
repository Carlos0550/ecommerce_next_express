import { describe, expect, it } from "vitest";
import { formatARS } from "@/lib/utils";

describe("formatARS", () => {
  it.each([
    [null, "$ 0"],
    [undefined, "$ 0"],
    ["no es un número", "$ 0"],
    [1500, "$ 1.500"],
    ["2500000", "$ 2.500.000"],
  ])("formatea %s como %s", (entrada, esperado) => {
    expect(formatARS(entrada as number | string | null | undefined)).toBe(esperado);
  });
});
