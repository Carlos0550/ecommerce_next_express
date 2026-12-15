import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { BrandLogo } from "@/components/brand";

afterEach(cleanup);

describe("BrandLogo", () => {
  it("muestra el logo, el nombre y el rubro de la tienda", () => {
    render(<BrandLogo />);
    expect(screen.getByRole("presentation")).toHaveAttribute("src", "/logo.webp");
    expect(screen.getByText("Cinnamon Makeup")).toBeInTheDocument();
    expect(screen.getByText("Venta de makeup y accesorios")).toBeInTheDocument();
  });

  it("oculta el rubro si no se pide", () => {
    render(<BrandLogo showTag={false} />);
    expect(screen.queryByText("Venta de makeup y accesorios")).not.toBeInTheDocument();
  });
});
