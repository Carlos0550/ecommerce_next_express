import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { useCartStore } from "@/stores/cart.store";
import { ProductCard } from "@/components/shop/product-card";
import type { Product } from "@/lib/types";

const sonido = vi.hoisted(() => vi.fn());
vi.mock("@/lib/sound", () => ({ playAddToCartSound: sonido }));

afterEach(cleanup);
beforeEach(() => {
  sonido.mockReset();
  useCartStore.setState({ items: [] } as never);
});

const producto = (parcial: Partial<Product> = {}): Product =>
  ({
    id: 1,
    title: "Labial Rubí",
    price: 2500,
    stock: 5,
    category_id: 3,
    category: { id: 3, title: "Labiales" },
    images: [{ id: "i", url: "https://cdn.test/a.jpg" }],
    state: "active",
    ...parcial,
  }) as Product;

describe("ProductCard", () => {
  it("muestra categoría, nombre, precio y el botón de agregar", () => {
    renderConProviders(<ProductCard product={producto()} />);
    expect(screen.getByText("Labiales")).toBeInTheDocument();
    expect(screen.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.getByText(/2\.?500/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Agregar al carrito" })).toBeEnabled();
  });

  it("agregar suma al carrito y suena", async () => {
    renderConProviders(<ProductCard product={producto()} />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Agregar al carrito" }));
    expect(useCartStore.getState().items).toMatchObject([{ product_id: 1, quantity: 1 }]);
    expect(sonido).toHaveBeenCalledTimes(1);
  });

  it("sin stock muestra la etiqueta y el botón deshabilitado", async () => {
    renderConProviders(<ProductCard product={producto({ stock: 0 })} />);
    expect(screen.getByText("Sin stock")).toBeInTheDocument();
    const boton = screen.getByRole("button", { name: "Agregar al carrito" });
    expect(boton).toBeDisabled();
    await userEvent.setup().click(boton);
    expect(useCartStore.getState().items).toEqual([]);
    expect(sonido).not.toHaveBeenCalled();
  });

  it("en el máximo avisa y no suma", async () => {
    useCartStore.setState({
      items: [{ product_id: 1, title: "Labial Rubí", price: 2500, quantity: 5, stock: 5 }],
    } as never);
    renderConProviders(<ProductCard product={producto({ stock: 5 })} />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Agregar al carrito" }));
    expect(await screen.findByText("Máximo disponible: 5")).toBeInTheDocument();
    expect(useCartStore.getState().items[0]!.quantity).toBe(5);
    expect(sonido).not.toHaveBeenCalled();
  });

  it("sin foto muestra el nombre y ninguna imagen", () => {
    renderConProviders(<ProductCard product={producto({ images: [] })} />);
    expect(screen.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.queryByRole("img")).not.toBeInTheDocument();
  });

  it("enlaza a la ficha del producto", () => {
    renderConProviders(<ProductCard product={producto({ slug: "labial-rubi" })} />);
    expect(screen.getByRole("link", { name: /Labial Rubí/ })).toHaveAttribute("href", "/producto/labial-rubi");
  });
});
