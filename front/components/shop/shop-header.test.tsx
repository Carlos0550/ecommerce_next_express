import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useCartStore } from "@/stores/cart.store";
import { useAuthStore } from "@/stores/auth.store";
import { ShopHeader } from "@/components/shop/shop-header";
import type { Category } from "@/lib/types";

const push = vi.fn();
const params = vi.hoisted(() => ({ current: new URLSearchParams() }));
vi.mock("next/navigation", () => ({
  useRouter: () => ({ push, replace: vi.fn(), refresh: vi.fn() }),
  usePathname: () => "/",
  useSearchParams: () => params.current,
}));

afterEach(cleanup);
beforeEach(() => {
  push.mockReset();
  useCartStore.setState({ items: [] } as never);
  useAuthStore.setState({ token: null, user: null } as never);
});

const categorias = (n: number, titulo = (i: number) => `Categoría ${i}`): Category[] =>
  Array.from({ length: n }, (_, i) => ({ id: i + 1, title: titulo(i + 1), slug: `c${i + 1}` }));

describe("ShopHeader", () => {
  it("muestra el nombre, Inicio, Catálogo, cuenta y carrito", () => {
    render(<ShopHeader categories={categorias(2)} />);
    expect(screen.getByText("Cinnamon")).toBeInTheDocument();
    expect(screen.getByText(/make up & accesorios/i)).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Principal" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Inicio" })).toHaveAttribute("href", "/");
    expect(screen.getByRole("link", { name: "Catálogo" })).toHaveAttribute("href", "/categoria");
    expect(screen.getByRole("link", { name: /mi cuenta/i })).toHaveAttribute("href", "/login");
    expect(screen.getByRole("link", { name: /carrito/i })).toHaveAttribute("href", "/cart");
  });

  it("el carrito lleva el contador", () => {
    useCartStore.setState({
      items: [
        { product_id: 1, title: "A", price: 1, quantity: 2 },
        { product_id: 2, title: "B", price: 1, quantity: 3 },
      ],
    } as never);
    render(<ShopHeader categories={[]} />);
    expect(screen.getByRole("link", { name: /carrito/i })).toHaveTextContent("5");
  });

  it("con más de 6 categorías muestra solo las primeras 6", () => {
    render(<ShopHeader categories={categorias(9)} />);
    for (let i = 1; i <= 6; i++) expect(screen.getByRole("link", { name: `Categoría ${i}` })).toBeInTheDocument();
    for (let i = 7; i <= 9; i++) expect(screen.queryByRole("link", { name: `Categoría ${i}` })).not.toBeInTheDocument();
  });

  it("sin categorías no se rompe", () => {
    render(<ShopHeader categories={[]} />);
    expect(screen.getByRole("link", { name: "Catálogo" })).toBeInTheDocument();
  });

  it("con un nombre de categoría muy largo lo muestra completo", () => {
    const largo = "Productos para el cuidado profundo de la piel sensible";
    render(<ShopHeader categories={categorias(1, () => largo)} />);
    expect(screen.getByRole("link", { name: largo })).toBeInTheDocument();
  });

  it("buscar lleva a /categoria?q=", async () => {
    render(<ShopHeader categories={[]} />);
    const user = userEvent.setup();
    await user.type(screen.getAllByRole("searchbox")[0]!, "labial rojo{Enter}");
    expect(push).toHaveBeenCalledWith("/categoria?q=labial%20rojo");
  });
});

describe("ShopHeader: más casos", () => {
  it("el contador no suma los productos no disponibles y concuerda el singular", () => {
    useCartStore.setState({
      items: [
        { product_id: 1, title: "A", price: 1, quantity: 1 },
        { product_id: 2, title: "B", price: 1, quantity: 9, unavailable: true },
      ],
    } as never);
    render(<ShopHeader categories={[]} />);
    expect(screen.getByRole("link", { name: "Carrito, 1 producto" })).toBeInTheDocument();
  });

  it("sin productos dice 0 productos", () => {
    render(<ShopHeader categories={[]} />);
    expect(screen.getByRole("link", { name: "Carrito, 0 productos" })).toBeInTheDocument();
  });

  it.each([
    [{ name: "Ana", role: "CUSTOMER" }, "/account"],
    [{ name: "Admin", role: "ADMIN" }, "/admin"],
  ])("con sesión %j Mi cuenta va a %s", (user, href) => {
    useAuthStore.setState({ token: "t", user } as never);
    render(<ShopHeader categories={[]} />);
    expect(screen.getByRole("link", { name: "Mi cuenta" })).toHaveAttribute("href", href);
  });

  it("marca la página actual y usa el id si la categoría no tiene slug", () => {
    render(<ShopHeader categories={[{ id: 7, title: "Sin slug" }]} />);
    expect(screen.getByRole("link", { name: "Inicio" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Sin slug" })).toHaveAttribute("href", "/categoria/7");
  });

  it("buscar sin texto va al catálogo", async () => {
    render(<ShopHeader categories={[]} />);
    await userEvent.setup().type(screen.getAllByRole("searchbox")[0]!, "{Enter}");
    expect(push).toHaveBeenCalledWith("/categoria");
  });

  it("el buscador del móvil se abre y se cierra con la lupa", async () => {
    render(<ShopHeader categories={[]} />);
    const user = userEvent.setup();
    const lupa = screen.getByRole("button", { name: "Abrir buscador" });
    expect(lupa).toHaveAttribute("aria-expanded", "false");
    await user.click(lupa);
    expect(lupa).toHaveAttribute("aria-expanded", "true");
    await user.click(lupa);
    expect(lupa).toHaveAttribute("aria-expanded", "false");
  });

  it("toma la búsqueda actual de la dirección", () => {
    params.current = new URLSearchParams("q=gloss");
    render(<ShopHeader categories={[]} />);
    expect(screen.getAllByRole("searchbox")[0]).toHaveValue("gloss");
    params.current = new URLSearchParams();
  });

  it("estática se marca para la vista previa", () => {
    const { container } = render(<ShopHeader categories={[]} estatica />);
    expect(container.querySelector("header")).toHaveClass("estatica");
  });
});
