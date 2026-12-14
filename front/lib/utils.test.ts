import { describe, expect, it } from "vitest";
import { cn, formatARS } from "@/lib/utils";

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

describe("cn", () => {
  it.each([
    [["px-2", "px-4"], "px-4"],
    [["px-2 px-4"], "px-4"],
    [["text-sm", "text-lg"], "text-lg"],
    [["bg-red-500", "bg-blue-500"], "bg-blue-500"],
    [["bg-red-500 bg-blue-500"], "bg-blue-500"],
    [["p-2", "px-4"], "p-2 px-4"],
    [["px-4", "p-2"], "p-2"],
    [["rounded-md", "rounded-lg"], "rounded-lg"],
    [["size-4", "size-6"], "size-6"],
    [["size-4", "w-6"], "size-4 w-6"],
    [["bg-black/50", "bg-black/20"], "bg-black/20"],
    [["bg-red-500", "bg-red-500/20"], "bg-red-500/20"],
    [["shadow-xs", "shadow-lg"], "shadow-lg"],
    [["hover:bg-accent", "hover:bg-primary"], "hover:bg-primary"],
    [["hover:bg-accent", "bg-primary"], "hover:bg-accent bg-primary"],
    [["dark:bg-input/30", "dark:bg-input/50"], "dark:bg-input/50"],
    [["has-[>svg]:px-3", "has-[>svg]:px-2.5"], "has-[>svg]:px-2.5"],
    [["top-[50%]", "top-0"], "top-0"],
    [["max-w-[calc(100%-2rem)]", "sm:max-w-lg"], "max-w-[calc(100%-2rem)] sm:max-w-lg"],
    [["sm:max-w-lg", "sm:max-w-[460px]"], "sm:max-w-[460px]"],
    [["text-red-500", "text-lg"], "text-red-500 text-lg"],
    [["origin-(--radix-popover-content-transform-origin)", "origin-center"], "origin-center"],
    [["outline-none", "outline-hidden"], "outline-hidden"],
  ])("cn(%j) devuelve %j", (entradas, esperado) => {
    expect(cn(...entradas)).toBe(esperado);
  });

  it.each([
    [[undefined, null, false, 0, "", "flex"], "flex"],
    [[false && "hidden", "block"], "block"],
    [[], ""],
    [[undefined], ""],
  ])("ignora valores falsy en %j", (entradas, esperado) => {
    expect(cn(...(entradas as Parameters<typeof cn>))).toBe(esperado);
  });

  it.each([
    [["a", { b: true, c: false }, ["d", { e: true }]], "a b d e"],
    [["flex", { hidden: false }, ["items-center"]], "flex items-center"],
    [[{ "px-2": true }, { "px-4": true }], "px-4"],
    [["px-2", ["px-3", [{ "px-5": true }]]], "px-5"],
  ])("une entradas condicionales %j", (entradas, esperado) => {
    expect(cn(...(entradas as Parameters<typeof cn>))).toBe(esperado);
  });

  it("no pisa un valor condicional falso con el anterior", () => {
    expect(cn("px-2", { "px-4": false })).toBe("px-2");
  });

  it("conserva clases personalizadas que no son de Tailwind", () => {
    expect(cn("font-grotesk toaster", "group")).toBe("font-grotesk toaster group");
  });
});
