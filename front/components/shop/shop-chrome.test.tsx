import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { useAuthStore } from "@/stores/auth.store";
import { ReducedHeader } from "@/components/shop/reduced-header";
import { Announcement } from "@/components/shop/announcement";
import { SafeLink } from "@/components/shop/safe-link";
import { ShopFooter } from "@/components/shop/shop-footer";
import { ShopBottomBar } from "@/components/shop/shop-bottom-bar";
import { useCartStore } from "@/stores/cart.store";
import type { DeliveryOption } from "@/lib/shop/store-config";

const ruta = vi.hoisted(() => ({ actual: "/" }));
const server = vi.hoisted(() => ({ fetchStore: vi.fn() }));
vi.mock("@/lib/shop/server", () => server);
vi.mock("next/font/google", () => ({
  Bodoni_Moda: () => ({ variable: "bodoni" }),
  Figtree: () => ({ variable: "figtree" }),
}));
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push: vi.fn() }),
  usePathname: () => ruta.actual,
}));

afterEach(cleanup);
beforeEach(() => {
  ruta.actual = "/";
  useAuthStore.setState({ token: null, user: null } as never);
  useCartStore.setState({ items: [] } as never);
});

describe("ReducedHeader", () => {
  it("muestra el nombre, Mi cuenta y Mis órdenes", () => {
    render(<ReducedHeader />);
    expect(screen.getByText("Cinnamon")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Mi cuenta" })).toHaveAttribute("href", "/login");
    expect(screen.getByRole("link", { name: "Mis órdenes" })).toHaveAttribute("href", "/orders");
  });

  it.each([
    [{ name: "Ana", role: "CUSTOMER" }, "/account"],
    [{ name: "Admin", role: "ADMIN" }, "/admin"],
  ])("con sesión %j Mi cuenta va a %s", (user, href) => {
    useAuthStore.setState({ token: "t", user } as never);
    render(<ReducedHeader />);
    expect(screen.getByRole("link", { name: "Mi cuenta" })).toHaveAttribute("href", href);
  });

  it.each([
    ["/account", "Mi cuenta"],
    ["/orders", "Mis órdenes"],
  ])("marca %s como página actual", (path, nombre) => {
    ruta.actual = path;
    render(<ReducedHeader />);
    expect(screen.getByRole("link", { name: nombre })).toHaveAttribute("aria-current", "page");
  });

  it("no muestra buscador ni carrito", () => {
    render(<ReducedHeader />);
    expect(screen.queryByRole("search")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Carrito/ })).not.toBeInTheDocument();
  });
});

describe("Announcement", () => {
  const anuncio = (parcial: Partial<{ enabled: boolean; text: string; link: string | null }>) => ({
    enabled: true,
    text: "Retiro gratis en Candelaria",
    link: null,
    ...parcial,
  });

  it("se ve si está prendido", () => {
    render(<Announcement announcement={anuncio({})} />);
    expect(screen.getByText("Retiro gratis en Candelaria")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it.each([
    ["apagado", { enabled: false }],
    ["con texto en blanco", { text: "   " }],
  ])("no se ve %s", (_caso, parcial) => {
    const { container } = render(<Announcement announcement={anuncio(parcial)} />);
    expect(container).toBeEmptyDOMElement();
  });

  it.each([
    ["/ofertas", "/ofertas"],
    ["https://cinnamon.test/x", "https://cinnamon.test/x"],
  ])("con enlace seguro %s es un enlace", (link, href) => {
    render(<Announcement announcement={anuncio({ link })} />);
    expect(screen.getByRole("link", { name: "Retiro gratis en Candelaria" })).toHaveAttribute("href", href);
  });

  it.each(["javascript:alert(1)", "data:text/html,x", "//evil.test", "https://a b.test"])(
    "con enlace inseguro %s se ve solo el texto",
    (link) => {
      render(<Announcement announcement={anuncio({ link })} />);
      expect(screen.getByText("Retiro gratis en Candelaria")).toBeInTheDocument();
      expect(screen.queryByRole("link")).not.toBeInTheDocument();
    },
  );
});

describe("SafeLink", () => {
  it("un enlace externo abre sin referrer ni opener", () => {
    render(<SafeLink href="https://cinnamon.test/x">Ir</SafeLink>);
    expect(screen.getByRole("link", { name: "Ir" })).toHaveAttribute("rel", "noopener noreferrer");
  });

  it("tolera espacios alrededor de una ruta interna", () => {
    render(<SafeLink href="  /faq ">Ir</SafeLink>);
    expect(screen.getByRole("link", { name: "Ir" })).toHaveAttribute("href", "/faq");
  });

  it("un href inseguro deja solo el contenido", () => {
    render(<SafeLink href="javascript:alert(1)">Ir</SafeLink>);
    expect(screen.getByText("Ir")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });
});

const entrega = (parcial: Partial<DeliveryOption>): DeliveryOption => ({
  id: "d",
  name: "Retiro",
  detail: null,
  kind: "pickup",
  pricing: "free",
  price: null,
  free_from: null,
  active: true,
  ...parcial,
});

describe("ShopFooter", () => {
  it("lista categorías (hasta 8) y las entregas activas", () => {
    const categorias = Array.from({ length: 10 }, (_, i) => ({ id: i + 1, title: `Cat ${i + 1}`, slug: `c${i + 1}` }));
    render(
      <ShopFooter
        categories={categorias}
        deliveryOptions={[entrega({ name: "Retiro en Candelaria" }), entrega({ id: "x", name: "Oculta", active: false })]}
      />,
    );
    expect(screen.getByRole("link", { name: "Cat 8" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cat 9" })).not.toBeInTheDocument();
    expect(screen.getByText("Retiro en Candelaria")).toBeInTheDocument();
    expect(screen.queryByText("Oculta")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Preguntas frecuentes" })).toHaveAttribute("href", "/faq");
  });

  it("sin entregas dice Entrega a coordinar", () => {
    render(<ShopFooter categories={[]} deliveryOptions={[]} />);
    expect(screen.getByText("Entrega a coordinar")).toBeInTheDocument();
  });
});

describe("ShopBottomBar", () => {
  it.each([
    ["/", "Inicio"],
    ["/categoria/labiales", "Catálogo"],
    ["/producto/3", "Catálogo"],
    ["/cart", "Carrito"],
    ["/checkout", "Carrito"],
    ["/orders", "Órdenes"],
    ["/account", "Cuenta"],
  ])("en %s marca %s", (path, nombre) => {
    ruta.actual = path;
    render(<ShopBottomBar />);
    const activos = screen.getAllByRole("link").filter((l) => l.getAttribute("aria-current") === "page");
    expect(activos.map((l) => l.textContent?.replace(/\d+$/, ""))).toEqual([nombre]);
  });

  it("el contador del carrito no suma los no disponibles", () => {
    useCartStore.setState({
      items: [
        { product_id: 1, title: "A", price: 1, quantity: 2 },
        { product_id: 2, title: "B", price: 1, quantity: 5, unavailable: true },
      ],
    } as never);
    render(<ShopBottomBar />);
    expect(screen.getByRole("link", { name: /Carrito/ })).toHaveTextContent("2");
  });
});

describe("ShopFooter: categoría sin slug", () => {
  it("usa el id", () => {
    render(<ShopFooter categories={[{ id: 5, title: "Sin slug" }]} deliveryOptions={[]} />);
    expect(screen.getByRole("link", { name: "Sin slug" })).toHaveAttribute("href", "/categoria/5");
  });
});

describe("Layouts de ingreso", () => {
  it.each(["login", "register", "recuperar"])("el de %s aplica la paleta de la tienda", async (carpeta) => {
    const { default: LayoutIngreso } = await import(`../../app/${carpeta}/layout`);
    server.fetchStore.mockResolvedValue({ palette: "bordo" });
    const raiz = LayoutIngreso({ children: <p>form</p> });
    const { container } = render(await raiz.type(raiz.props));
    expect(container.querySelector(".tienda")).toHaveAttribute("data-paleta", "bordo");
    expect(container).toHaveTextContent("form");
  });
});
