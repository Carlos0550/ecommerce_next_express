import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { StoreClosed } from "@/components/shop/store-closed";

afterEach(cleanup);

describe("StoreClosed", () => {
  it("muestra el nombre, el aviso y el enlace a Mis órdenes", () => {
    render(<StoreClosed />);
    expect(screen.getByText("Cinnamon")).toBeInTheDocument();
    expect(screen.getByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver mis pedidos" })).toHaveAttribute("href", "/orders");
  });

  it("no muestra buscador, carrito ni productos", () => {
    render(<StoreClosed />);
    expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /carrito/i })).not.toBeInTheDocument();
    expect(screen.queryByText("Agregar al carrito")).not.toBeInTheDocument();
  });
});
