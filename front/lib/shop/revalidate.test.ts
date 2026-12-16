import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  ESPERA_REVALIDACION_MS,
  afectaTienda,
  programarRevalidacionTienda,
} from "@/lib/shop/revalidate";

describe("afectaTienda", () => {
  it.each([
    ["post", "/products/save-product"],
    ["put", "/products/abc123"],
    ["patch", "/products/status/abc/active"],
    ["delete", "/products/abc123"],
    ["post", "/products/bulk"],
    ["post", "/products/categories"],
    ["put", "/products/categories/cat1"],
    ["patch", "/products/categories/status/cat1/inactive"],
    ["post", "/sales/save"],
    ["put", "/sales/12"],
    ["delete", "/sales/12"],
    ["post", "/orders/create"],
    ["patch", "/orders/7/status"],
    ["put", "/store"],
    ["POST", "/products/save-product"],
    ["post", "/products/save-product?x=1"],
    ["post", "products/save-product"],
    ["post", "https://api.example.com/products/save-product"],
    ["post", "https://api.example.com/api/products/save-product"],
  ])("%s %s afecta a la tienda", (method, url) => {
    expect(afectaTienda(method, url)).toBe(true);
  });

  it.each([
    ["get", "/products/abc"],
    ["get", "/sales"],
    [undefined, "/products/abc"],
    ["post", undefined],
    ["post", "/products/draft/tmp1"],
    ["delete", "/products/draft/tmp1"],
    ["post", "/orders/7/receipt"],
    ["post", "/cart/merge"],
    ["put", "/bank-accounts"],
    ["get", "/store"],
    ["put", "/banner"],
    ["post", "/faq"],
    ["post", "/egresos"],
    ["post", "/productsx"],
    ["post", "/auth/products"],
  ])("%s %s no afecta a la tienda", (method, url) => {
    expect(afectaTienda(method, url)).toBe(false);
  });
});

describe("programarRevalidacionTienda", () => {
  let fetchMock: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    vi.useFakeTimers();
    fetchMock = vi.fn().mockResolvedValue(new Response(null, { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
  });

  afterEach(() => {
    vi.runOnlyPendingTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("llama una vez a /api/revalidate-shop pasada la espera", () => {
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS - 1);
    expect(fetchMock).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledWith("/api/revalidate-shop", { method: "POST" });
  });

  it("agrupa varias escrituras seguidas en una sola llamada, contada desde la última", () => {
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS - 100);
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS - 100);
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS - 1);
    expect(fetchMock).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("vuelve a llamar si hay otra escritura después de una revalidación", () => {
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS);
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("no rompe si la llamada falla", async () => {
    fetchMock.mockRejectedValue(new Error("red caída"));
    programarRevalidacionTienda();
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await vi.runAllTimersAsync();
  });

  it("no programa nada en el servidor", () => {
    vi.stubGlobal("window", undefined);
    programarRevalidacionTienda();
    vi.unstubAllGlobals();
    vi.stubGlobal("fetch", fetchMock);
    vi.advanceTimersByTime(ESPERA_REVALIDACION_MS * 2);
    expect(fetchMock).not.toHaveBeenCalled();
  });
});
