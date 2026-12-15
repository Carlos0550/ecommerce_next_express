import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AxiosError, AxiosHeaders, type AxiosAdapter, type InternalAxiosRequestConfig } from "axios";

const programar = vi.hoisted(() => vi.fn());

vi.mock("@/lib/shop/revalidate", async (importOriginal) => {
  const real = await importOriginal<typeof import("@/lib/shop/revalidate")>();
  return { ...real, programarRevalidacionTienda: programar };
});

import { api, storageUrl, unwrapError } from "@/lib/api";
import { useAuthStore } from "@/stores/auth.store";
import { translateError } from "@/lib/error-messages";

const adaptadorOriginal = api.defaults.adapter;

function responder(status: number, data: unknown = {}): AxiosAdapter {
  return async (config: InternalAxiosRequestConfig) => {
    const response = { data, status, statusText: String(status), headers: {}, config };
    if (status >= 400) {
      throw new AxiosError("fallo", String(status), config, null, response);
    }
    return response;
  };
}

beforeEach(() => {
  programar.mockClear();
  useAuthStore.setState({ token: null, user: null });
});

afterEach(() => {
  api.defaults.adapter = adaptadorOriginal;
  window.history.replaceState(null, "", "/");
});

describe("interceptor de revalidación de la tienda", () => {
  it.each([
    ["post", "/products/save-product"],
    ["put", "/products/p1"],
    ["patch", "/products/status/p1/active"],
    ["delete", "/products/p1"],
    ["post", "/sales/save"],
    ["delete", "/sales/3"],
    ["post", "/orders/create"],
    ["patch", "/orders/3/status"],
  ] as const)("programa la revalidación tras %s %s exitoso", async (method, url) => {
    api.defaults.adapter = responder(200, { ok: true });
    await api.request({ method, url });
    expect(programar).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["get", "/products/public"],
    ["post", "/products/draft/tmp1"],
    ["post", "/orders/3/receipt"],
    ["post", "/cart/merge"],
    ["put", "/bank-accounts"],
  ] as const)("no la programa tras %s %s", async (method, url) => {
    api.defaults.adapter = responder(200, { ok: true });
    await api.request({ method, url });
    expect(programar).not.toHaveBeenCalled();
  });

  it("no la programa si la escritura falla", async () => {
    api.defaults.adapter = responder(500, { message: "boom" });
    await expect(api.post("/products/save-product", {})).rejects.toBeInstanceOf(AxiosError);
    expect(programar).not.toHaveBeenCalled();
  });

  it("devuelve la respuesta sin tocarla", async () => {
    api.defaults.adapter = responder(201, { ok: true, id: "p9" });
    const res = await api.post("/products/save-product", {});
    expect(res.status).toBe(201);
    expect(res.data).toEqual({ ok: true, id: "p9" });
  });

  it("no la programa en el servidor", async () => {
    api.defaults.adapter = responder(200, {});
    vi.stubGlobal("window", undefined);
    try {
      await api.post("/products/save-product", {});
    } finally {
      vi.unstubAllGlobals();
    }
    expect(programar).not.toHaveBeenCalled();
  });
});

describe("interceptor de autenticación", () => {
  it("manda el token guardado como Bearer", async () => {
    useAuthStore.setState({ token: "tok123" });
    let auth: unknown;
    api.defaults.adapter = async (config) => {
      auth = config.headers.get("Authorization");
      return { data: {}, status: 200, statusText: "OK", headers: {}, config };
    };
    await api.get("/products/public");
    expect(auth).toBe("Bearer tok123");
  });

  it("no manda Authorization sin token", async () => {
    let auth: unknown = "x";
    api.defaults.adapter = async (config) => {
      auth = config.headers.get("Authorization");
      return { data: {}, status: 200, statusText: "OK", headers: {}, config };
    };
    await api.get("/products/public");
    expect(auth).toBeUndefined();
  });

  it("un 401 en el admin cierra la sesión y manda al login", async () => {
    useAuthStore.setState({ token: "tok", user: { id: 1 } as never });
    window.history.replaceState(null, "", "/admin/products");
    const replace = vi.fn();
    const original = window.location;
    Object.defineProperty(window, "location", {
      configurable: true,
      value: { ...original, pathname: "/admin/products", replace },
    });
    try {
      api.defaults.adapter = responder(401);
      await expect(api.get("/products")).rejects.toBeInstanceOf(AxiosError);
    } finally {
      Object.defineProperty(window, "location", { configurable: true, value: original });
    }
    expect(useAuthStore.getState().token).toBeNull();
    expect(replace).toHaveBeenCalledWith("/admin/login");
  });

  it("un 401 fuera del admin cierra la sesión sin redirigir", async () => {
    useAuthStore.setState({ token: "tok" });
    const replace = vi.fn();
    const original = window.location;
    Object.defineProperty(window, "location", {
      configurable: true,
      value: { ...original, pathname: "/account", replace },
    });
    try {
      api.defaults.adapter = responder(401);
      await expect(api.get("/shop/me")).rejects.toBeInstanceOf(AxiosError);
    } finally {
      Object.defineProperty(window, "location", { configurable: true, value: original });
    }
    expect(useAuthStore.getState().token).toBeNull();
    expect(replace).not.toHaveBeenCalled();
  });

  it("otro error no cierra la sesión", async () => {
    useAuthStore.setState({ token: "tok" });
    api.defaults.adapter = responder(403);
    await expect(api.get("/products")).rejects.toBeInstanceOf(AxiosError);
    expect(useAuthStore.getState().token).toBe("tok");
  });

  it("en el servidor rechaza sin tocar la sesión", async () => {
    useAuthStore.setState({ token: "tok" });
    api.defaults.adapter = responder(401);
    vi.stubGlobal("window", undefined);
    try {
      await expect(api.get("/products")).rejects.toBeInstanceOf(AxiosError);
    } finally {
      vi.unstubAllGlobals();
    }
    expect(useAuthStore.getState().token).toBe("tok");
  });
});

describe("storageUrl", () => {
  it.each([
    [null, ""],
    [undefined, ""],
    ["", ""],
    ["https://cdn.example.com/a.png", "https://cdn.example.com/a.png"],
    ["http://cdn.example.com/a.png", "http://cdn.example.com/a.png"],
  ])("%s → %s", (entrada, salida) => {
    expect(storageUrl(entrada)).toBe(salida);
  });

  it("arma la ruta relativa contra el storage de la API", () => {
    expect(storageUrl("/products/a.png")).toMatch(/\/storage\/products\/a\.png$/);
    expect(storageUrl("products/a.png")).toMatch(/\/storage\/products\/a\.png$/);
  });
});

describe("unwrapError", () => {
  function axiosConData(data: unknown, code?: string) {
    const err = new AxiosError("Request failed", code);
    err.response = {
      data,
      status: 400,
      statusText: "Bad Request",
      headers: {},
      config: { headers: new AxiosHeaders() },
    };
    return err;
  }

  it("usa el mensaje legible del backend", () => {
    expect(unwrapError(axiosConData({ message: "Categoría no encontrada" }))).toBe(
      "Categoría no encontrada",
    );
  });

  it("traduce el código cuando el mensaje es un código", () => {
    expect(unwrapError(axiosConData({ message: "invalid_credentials" }))).toBe(
      translateError("invalid_credentials"),
    );
  });

  it("prefiere el campo error al traducir", () => {
    expect(unwrapError(axiosConData({ error: "invalid_credentials", message: "" }))).toBe(
      translateError("invalid_credentials"),
    );
  });

  it("sin datos usa el código de axios", () => {
    const err = new AxiosError("Network Error", "ERR_NETWORK");
    expect(unwrapError(err)).toBe(translateError("ERR_NETWORK"));
  });

  it("sin código usa el mensaje de axios", () => {
    const err = new AxiosError("Network Error");
    expect(unwrapError(err)).toBe(translateError("Network Error"));
  });

  it("traduce un Error común", () => {
    expect(unwrapError(new Error("algo raro"))).toBe(translateError("algo raro"));
  });

  it("con cualquier otra cosa da el mensaje por defecto", () => {
    expect(unwrapError(42)).toBe(translateError(null));
  });
});
