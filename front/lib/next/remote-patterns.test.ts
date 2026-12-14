import { describe, expect, it } from "vitest";
import { remotePatternsFromHosts } from "@/lib/next/remote-patterns";

describe("remotePatternsFromHosts", () => {
  it.each([[undefined], [""], ["  "], [" , ,"]])("sin hosts %j no agrega patrones", (raw) => {
    expect(remotePatternsFromHosts(raw)).toEqual([]);
  });

  it("arma un patrón https con cualquier path por host, sin espacios", () => {
    expect(remotePatternsFromHosts(" minio.example.com ,cdn.example.com")).toEqual([
      { protocol: "https", hostname: "minio.example.com", pathname: "/**" },
      { protocol: "https", hostname: "cdn.example.com", pathname: "/**" },
    ]);
  });

  it.each([
    ["https://minio.example.com", "minio.example.com"],
    ["https://minio.example.com/images/x.png", "minio.example.com"],
    ["http://minio.example.com:9000/", "minio.example.com"],
  ])("de la URL %j toma solo el host %j", (raw, host) => {
    expect(remotePatternsFromHosts(raw)).toEqual([
      { protocol: "https", hostname: host, pathname: "/**" },
    ]);
  });

  it("ignora una URL inválida y conserva las demás", () => {
    expect(remotePatternsFromHosts("https://,b.example.com")).toEqual([
      { protocol: "https", hostname: "b.example.com", pathname: "/**" },
    ]);
  });

  it("no repite hosts", () => {
    expect(remotePatternsFromHosts("a.example.com,a.example.com")).toHaveLength(1);
  });
});
