import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen } from "@testing-library/react";
import { renderConProviders } from "@/test/render-form";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import VistaPreviaPage from "./page";
import Layout, { metadata } from "./layout";

vi.mock("next/font/google", () => ({
  Bodoni_Moda: () => ({ variable: "bodoni" }),
  Figtree: () => ({ variable: "figtree" }),
}));
const api = vi.hoisted(() => ({ get: vi.fn() }));
vi.mock("@/lib/api", async (orig) => ({ ...(await orig<object>()), api }));
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push: vi.fn(), replace: vi.fn(), refresh: vi.fn() }),
  usePathname: () => "/vista-previa",
  useSearchParams: () => new URLSearchParams(),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const borrador = (parcial: Partial<Store> = {}): Store => ({
  ...DEFAULT_STORE,
  banner: { ...DEFAULT_STORE.banner, title_main: "Borrador del admin", cta_label: "Ir ya", cta_href: "/categoria" },
  sections: [],
  ...parcial,
});

const enviar = (data: unknown, origin = window.location.origin) =>
  act(() => {
    window.dispatchEvent(new MessageEvent("message", { data, origin }));
  });

beforeEach(() => {
  vi.spyOn(window, "postMessage").mockImplementation(() => undefined);
  api.get.mockReset();
  api.get.mockResolvedValue({ data: {} });
});

describe("Vista previa", () => {
  it("al montar avisa al padre que está lista", () => {
    const aviso = vi.spyOn(window.parent, "postMessage").mockImplementation(() => undefined);
    renderConProviders(<VistaPreviaPage />);
    expect(aviso).toHaveBeenCalledWith({ type: "cinnamon:vista-previa-lista" }, expect.anything());
  });

  it("dibuja el inicio con el borrador recibido del mismo origen", async () => {
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador() });
    expect(await screen.findByText(/Borrador del admin/)).toBeInTheDocument();
  });

  it.each([
    ["otro origen", { type: "cinnamon:vista-previa", store: borrador() }, "https://evil.test"],
    ["otro tipo", { type: "otra-cosa", store: borrador() }, undefined],
    ["sin store", { type: "cinnamon:vista-previa" }, undefined],
    ["datos que no son un objeto", "hola", undefined],
  ])("ignora el mensaje de %s", async (_caso, data, origin) => {
    renderConProviders(<VistaPreviaPage />);
    enviar(data, origin);
    expect(screen.queryByText(/Borrador del admin/)).not.toBeInTheDocument();
  });

  it("con visible:false muestra el cartel", async () => {
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador({ visible: false }) });
    expect(await screen.findByText("Tienda por el momento no disponible")).toBeInTheDocument();
  });

  it("los enlaces no navegan", async () => {
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador() });
    const enlace = await screen.findByRole("link", { name: "Ir ya" });
    const clic = new MouseEvent("click", { bubbles: true, cancelable: true });
    act(() => {
      enlace.dispatchEvent(clic);
    });
    expect(clic.defaultPrevented).toBe(true);
  });

  it("antes de recibir el borrador no dibuja nada", () => {
    const { container } = renderConProviders(<VistaPreviaPage />);
    expect(container.querySelector(".tienda")).toBeNull();
  });

  it("usa la paleta del borrador", async () => {
    const { container } = renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador({ palette: "dorado" }) });
    await screen.findByText(/Borrador del admin/);
    expect(container.querySelector(".tienda")).toHaveAttribute("data-paleta", "dorado");
  });

  it("los botones y formularios tampoco navegan ni buscan", async () => {
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador() });
    const buscar = (await screen.findAllByRole("button", { name: "Buscar" }))[0]!;
    const clic = new MouseEvent("click", { bubbles: true, cancelable: true });
    act(() => {
      buscar.dispatchEvent(clic);
    });
    expect(clic.defaultPrevented).toBe(true);
  });

  it("pide los productos de las secciones y las categorías, y los muestra", async () => {
    api.get.mockImplementation(async (url: string, config?: { params?: Record<string, unknown> }) => {
      if (url === "/products/public/categories") return { data: { data: [{ id: 1, title: "Labiales", slug: "labiales" }] } };
      if (url === "/products/public/best-sellers") return { data: { products: [{ id: 5, title: "Más vendido X", price: 10, stock: 1, images: ["a.jpg"] }] } };
      if (url === "/products/public/selection") return { data: { products: [{ id: 6, title: "Elegido Y", price: 10, stock: 1 }] } };
      return { data: { data: { products: [{ id: 7, title: `Novedad ${config?.params?.limit}`, price: 10, stock: 1 }] } } };
    });
    const seccion = (id: string, mode: string, ids: string[] = []) => ({
      id,
      type: "products",
      hidden: false,
      data: { title: `T-${id}`, mode, count: 4, product_ids: ids },
    });
    renderConProviders(<VistaPreviaPage />);
    enviar({
      type: "cinnamon:vista-previa",
      store: borrador({
        sections: [
          seccion("a", "best_sellers"),
          seccion("b", "manual", ["6"]),
          seccion("c", "manual", []),
          seccion("d", "newest"),
          { ...seccion("e", "newest"), hidden: true },
        ] as never,
      }),
    });
    expect(await screen.findByText("Más vendido X")).toBeInTheDocument();
    expect(await screen.findByText("Elegido Y")).toBeInTheDocument();
    expect(await screen.findByText("Novedad 4")).toBeInTheDocument();
    expect(screen.queryByText("T-c")).not.toBeInTheDocument();
    expect(screen.queryByText("T-e")).not.toBeInTheDocument();
  });

  it("no se indexa", () => {
    expect(metadata.robots).toEqual({ index: false, follow: false });
  });
});

describe("Vista previa: reenvíos y fallas", () => {
  const seccion = { id: "a", type: "products", hidden: false, data: { title: "Lista", mode: "best_sellers", count: 4, product_ids: [] } };

  it("al reenviar el mismo borrador no vuelve a pedir los productos", async () => {
    api.get.mockImplementation(async (url: string) =>
      url === "/products/public/best-sellers" ? { data: { products: [{ id: 1, title: "Cacheado", price: 1, stock: 1 }] } } : { data: {} },
    );
    renderConProviders(<VistaPreviaPage />);
    const mensaje = { type: "cinnamon:vista-previa", store: borrador({ sections: [seccion] as never }) };
    enviar(mensaje);
    await screen.findByText("Cacheado");
    const pedidos = () => api.get.mock.calls.filter((c) => c[0] === "/products/public/best-sellers").length;
    expect(pedidos()).toBe(1);
    enviar({ ...mensaje, store: borrador({ sections: [seccion] as never, palette: "bordo" }) });
    await screen.findByText("Cacheado");
    expect(pedidos()).toBe(1);
  });

  it("si fallan los productos o las categorías sigue mostrando el borrador", async () => {
    api.get.mockRejectedValue(new Error("sin red"));
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador({ sections: [seccion] as never }) });
    expect(await screen.findByText(/Borrador del admin/)).toBeInTheDocument();
    expect(screen.queryByText("Lista")).not.toBeInTheDocument();
  });

  it("deja de escuchar al desmontarse", async () => {
    const { unmount } = renderConProviders(<VistaPreviaPage />);
    unmount();
    enviar({ type: "cinnamon:vista-previa", store: borrador() });
    expect(screen.queryByText(/Borrador del admin/)).not.toBeInTheDocument();
  });

  it("el layout deja pasar el contenido", () => {
    expect(Layout({ children: "x" })).toBe("x");
  });
});

describe("Vista previa: interacción", () => {
  it("tocar un lugar que no es enlace no cancela nada", async () => {
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador() });
    const titulo = await screen.findByRole("heading", { level: 1 });
    const clic = new MouseEvent("click", { bubbles: true, cancelable: true });
    act(() => {
      titulo.dispatchEvent(clic);
    });
    expect(clic.defaultPrevented).toBe(false);
  });

  it("si el borrador cambia antes de que lleguen los productos descarta la respuesta vieja", async () => {
    let resolver: (v: unknown) => void = () => undefined;
    api.get.mockImplementation((url: string) =>
      url === "/products/public/best-sellers"
        ? new Promise((r) => {
            resolver = r;
          })
        : Promise.resolve({ data: {} }),
    );
    const seccion = { id: "a", type: "products", hidden: false, data: { title: "Lista", mode: "best_sellers", count: 4, product_ids: [] } };
    renderConProviders(<VistaPreviaPage />);
    enviar({ type: "cinnamon:vista-previa", store: borrador({ sections: [seccion] as never }) });
    await screen.findByText(/Borrador del admin/);
    enviar({ type: "cinnamon:vista-previa", store: borrador({ sections: [] }) });
    await act(async () => resolver({ data: { products: [{ id: 1, title: "Tardío", price: 1, stock: 1 }] } }));
    expect(screen.queryByText("Tardío")).not.toBeInTheDocument();
  });
});
