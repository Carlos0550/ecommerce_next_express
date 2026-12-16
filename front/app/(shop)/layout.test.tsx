import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import { useAuthStore } from "@/stores/auth.store";
import ShopLayout from "./layout";

const server = vi.hoisted(() => ({ fetchStore: vi.fn(), fetchPublicCategories: vi.fn() }));
const ruta = vi.hoisted(() => ({ actual: "/" }));
vi.mock("@/lib/shop/server", () => server);
vi.mock("next/font/google", () => ({
  Bodoni_Moda: () => ({ variable: "bodoni" }),
  Figtree: () => ({ variable: "figtree" }),
}));
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push: vi.fn() }),
  usePathname: () => ruta.actual,
  useSearchParams: () => new URLSearchParams(),
}));

afterEach(cleanup);
beforeEach(() => {
  Object.values(server).forEach((f) => f.mockReset());
  ruta.actual = "/";
  useAuthStore.setState({ token: null, user: null } as never);
  server.fetchPublicCategories.mockResolvedValue([{ id: 1, title: "Labiales", slug: "labiales" }]);
});

const store = (parcial: Partial<Store> = {}): Store => ({ ...DEFAULT_STORE, ...parcial });
const pintar = async () => {
  const resultado = render(await ShopLayout({ children: <p>contenido de la página</p> }));
  return { ...resultado, tienda: resultado.container.querySelector(".tienda") as HTMLElement };
};

describe("Layout de la tienda", () => {
  it.each(["rosa", "bordo", "dorado"] as const)("la paleta %s llega desde el servidor", async (palette) => {
    server.fetchStore.mockResolvedValue(store({ palette }));
    const { tienda } = await pintar();
    expect(tienda).toHaveAttribute("data-paleta", palette);
  });

  it("una paleta desconocida cae en rosa", async () => {
    server.fetchStore.mockResolvedValue(store({ palette: "verde" as never }));
    const { tienda } = await pintar();
    expect(tienda).toHaveAttribute("data-paleta", "rosa");
  });

  it.each(["/", "/categoria", "/cart", "/checkout", "/faq", "/producto/1"])(
    "si no se puede leer la configuración, %s muestra solo el cartel en rosa",
    async (path) => {
      ruta.actual = path;
      server.fetchStore.mockResolvedValue(null);
      const { tienda } = await pintar();
      expect(tienda).toHaveAttribute("data-paleta", "rosa");
      expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
      expect(screen.queryByText("contenido de la página")).not.toBeInTheDocument();
      expect(screen.queryByRole("navigation", { name: "Principal" })).not.toBeInTheDocument();
    },
  );

  it.each(["/account", "/orders"])(
    "si no se puede leer la configuración, %s sigue funcionando con el encabezado reducido",
    async (path) => {
      ruta.actual = path;
      server.fetchStore.mockResolvedValue(null);
      await pintar();
      expect(screen.getByText("contenido de la página")).toBeInTheDocument();
      expect(screen.getByRole("navigation", { name: "Mi cuenta" })).toBeInTheDocument();
      expect(screen.queryByRole("navigation", { name: "Navegación móvil" })).not.toBeInTheDocument();
    },
  );

  it("abierta muestra anuncio, encabezado, pie y barra inferior", async () => {
    server.fetchStore.mockResolvedValue(
      store({ announcement: { enabled: true, text: "Retiro gratis", link: null } }),
    );
    await pintar();
    expect(screen.getByText("Retiro gratis")).toBeInTheDocument();
    expect(within(screen.getByRole("navigation", { name: "Principal" })).getByRole("link", { name: "Labiales" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Navegación móvil" })).toBeInTheDocument();
    expect(screen.getByRole("contentinfo")).toBeInTheDocument();
    expect(screen.getByText("contenido de la página")).toBeInTheDocument();
  });

  it.each(["/", "/categoria", "/cart", "/checkout", "/faq", "/producto/1"])(
    "apagada en %s muestra solo el cartel, sin menú ni contenido",
    async (path) => {
      ruta.actual = path;
      server.fetchStore.mockResolvedValue(store({ visible: false }));
      await pintar();
      expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Ver mis pedidos" })).toHaveAttribute("href", "/orders");
      expect(screen.queryByText("contenido de la página")).not.toBeInTheDocument();
      expect(screen.queryByRole("navigation", { name: "Principal" })).not.toBeInTheDocument();
      expect(screen.queryByRole("navigation", { name: "Navegación móvil" })).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Labiales" })).not.toBeInTheDocument();
    },
  );

  it.each(["/account", "/orders", "/orders/o1"])(
    "apagada en %s deja pasar la página con el encabezado reducido",
    async (path) => {
      ruta.actual = path;
      server.fetchStore.mockResolvedValue(store({ visible: false }));
      await pintar();
      expect(screen.getByText("contenido de la página")).toBeInTheDocument();
      const cuenta = screen.getByRole("navigation", { name: "Mi cuenta" });
      expect(cuenta).toHaveTextContent("Mi cuenta");
      expect(cuenta).toHaveTextContent("Mis órdenes");
      expect(screen.queryByRole("search")).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name: /Carrito/ })).not.toBeInTheDocument();
      expect(screen.queryByRole("navigation", { name: "Navegación móvil" })).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Labiales" })).not.toBeInTheDocument();
    },
  );
});

describe("Layout: datos incompletos", () => {
  it("una tienda sin anuncio ni entregas no rompe", async () => {
    server.fetchStore.mockResolvedValue({ visible: true, palette: "rosa" } as never);
    await pintar();
    expect(screen.getByText("contenido de la página")).toBeInTheDocument();
    expect(screen.getByText("Entrega a coordinar")).toBeInTheDocument();
  });
});
