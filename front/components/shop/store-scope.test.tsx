import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { StoreScope } from "@/components/shop/store-scope";

const server = vi.hoisted(() => ({ fetchStore: vi.fn() }));
vi.mock("@/lib/shop/server", () => server);
vi.mock("next/font/google", () => ({
  Bodoni_Moda: () => ({ variable: "bodoni" }),
  Figtree: () => ({ variable: "figtree" }),
}));

afterEach(cleanup);

describe("StoreScope", () => {
  it.each([
    [{ palette: "dorado" }, "dorado"],
    [{ palette: "verde" }, "rosa"],
    [null, "rosa"],
  ])("con la tienda %j la paleta es %s", async (store, paleta) => {
    server.fetchStore.mockResolvedValue(store);
    const { container } = render(await StoreScope({ children: <p>hola</p> }));
    expect(container.querySelector(".tienda")).toHaveAttribute("data-paleta", paleta);
    expect(container).toHaveTextContent("hola");
  });
});
