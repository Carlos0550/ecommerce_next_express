import { describe, expect, it } from "vitest";
import { NextRequest } from "next/server";
import { config, proxy } from "@/proxy";

function pedir(path: string, headers: Record<string, string>) {
  return proxy(new NextRequest(`http://0.0.0.0:3001${path}`, { headers }));
}

describe("proxy de admin.", () => {
  it("redirige la raíz de admin. al panel, con el host y protocolo públicos", () => {
    const res = pedir("/", {
      host: "admin.cinnamon-makeup.com",
      "x-forwarded-proto": "https",
    });
    expect(res.status).toBe(307);
    expect(res.headers.get("location")).toBe("https://admin.cinnamon-makeup.com/admin");
  });

  it("prefiere x-forwarded-host y asume https sin protocolo", () => {
    const res = pedir("/", {
      host: "cinnamon-front:3001",
      "x-forwarded-host": "admin.cinnamon-makeup.com",
    });
    expect(res.headers.get("location")).toBe("https://admin.cinnamon-makeup.com/admin");
  });

  it.each([
    ["cinnamon-makeup.com", "/"],
    ["www.cinnamon-makeup.com", "/"],
    ["admin.cinnamon-makeup.com", "/admin"],
    ["admin.cinnamon-makeup.com", "/producto/x"],
  ])("deja pasar %s%s", (host, path) => {
    const res = pedir(path, { host });
    expect(res.headers.get("location")).toBeNull();
    expect(res.headers.get("x-middleware-next")).toBe("1");
  });

  it("sin host deja pasar", () => {
    const res = pedir("/", {});
    expect(res.headers.get("location")).toBeNull();
  });

  it("solo corre en la raíz", () => {
    expect(config.matcher).toBe("/");
  });
});
