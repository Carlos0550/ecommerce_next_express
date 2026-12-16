import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { useCartStore } from "@/stores/cart.store";
import { AddToCart } from "@/components/shop/add-to-cart";
import type { Product } from "@/lib/types";

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));
vi.mock("@/lib/sound", () => ({ playAddToCartSound: vi.fn() }));

afterEach(cleanup);
beforeEach(() => {
  push.mockReset();
  useCartStore.setState({ items: [] } as never);
});

const producto = (parcial: Partial<Product> = {}): Product =>
  ({ id: 1, title: "Labial", price: 100, stock: 3, category_id: 1, images: [], state: "active", ...parcial }) as Product;

const cantidad = () => screen.getByRole("group", { name: "Cantidad" });

describe("AddToCart", () => {
  it("la cantidad sube hasta el stock y avisa el máximo", async () => {
    renderConProviders(<AddToCart product={producto()} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Más" }));
    await user.click(screen.getByRole("button", { name: "Más" }));
    expect(cantidad()).toHaveTextContent("3");
    await user.click(screen.getByRole("button", { name: "Más" }));
    expect(screen.getByText("Máximo disponible: 3")).toBeInTheDocument();
    expect(cantidad()).toHaveTextContent("3");
  });

  it("la cantidad baja hasta 1", async () => {
    renderConProviders(<AddToCart product={producto()} />);
    const user = userEvent.setup();
    expect(screen.getByRole("button", { name: "Menos" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Más" }));
    await user.click(screen.getByRole("button", { name: "Menos" }));
    expect(cantidad()).toHaveTextContent("1");
  });

  it("agrega la cantidad elegida y vuelve a 1", async () => {
    renderConProviders(<AddToCart product={producto()} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Más" }));
    await user.click(screen.getByRole("button", { name: "Agregar al carrito" }));
    expect(useCartStore.getState().items[0]!.quantity).toBe(2);
    expect(await screen.findByText("Agregado al carrito")).toBeInTheDocument();
    expect(cantidad()).toHaveTextContent("1");
  });

  it("comprar ahora agrega y va al carrito", async () => {
    renderConProviders(<AddToCart product={producto()} />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Comprar ahora" }));
    expect(useCartStore.getState().items[0]!.quantity).toBe(1);
    expect(push).toHaveBeenCalledWith("/cart");
  });

  it("si ya agregó todo el stock lo dice y no deja agregar", () => {
    useCartStore.setState({ items: [{ product_id: 1, title: "Labial", price: 100, quantity: 3, stock: 3 }] } as never);
    renderConProviders(<AddToCart product={producto()} />);
    expect(screen.getByText("Ya agregaste todo el stock disponible.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Agregar al carrito" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Comprar ahora" })).toBeDisabled();
  });

  it("sin stock muestra Sin stock y bloquea todo", async () => {
    renderConProviders(<AddToCart product={producto({ stock: 0 })} />);
    expect(screen.getByRole("button", { name: "Sin stock" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Más" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Comprar ahora" })).toBeDisabled();
    expect(push).not.toHaveBeenCalled();
  });

  it("un producto en estado out_stock se trata como sin stock", () => {
    renderConProviders(<AddToCart product={producto({ state: "out_stock" })} />);
    expect(screen.getByRole("button", { name: "Sin stock" })).toBeDisabled();
  });
});
