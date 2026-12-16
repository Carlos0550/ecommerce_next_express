import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { FaqAccordion } from "@/components/shop/faq-accordion";
import { CategoryChips } from "@/components/shop/category-chips";
import { ProductGridPaginated } from "@/components/shop/product-grid-paginated";

vi.mock("@/lib/sound", () => ({ playAddToCartSound: vi.fn() }));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("FaqAccordion", () => {
  const items = [
    { id: 1, question: "¿Envían?", answer: "Sí." },
    { id: 2, question: "¿Cambios?", answer: "A los 10 días." },
  ] as never;

  it("abre la primera y cambia de pregunta", async () => {
    render(<FaqAccordion items={items} />);
    const user = userEvent.setup();
    expect(screen.getByText("Sí.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /¿Envían\?/ })).toHaveAttribute("aria-expanded", "true");
    await user.click(screen.getByRole("button", { name: /¿Cambios\?/ }));
    expect(screen.getByText("A los 10 días.")).toBeInTheDocument();
    expect(screen.queryByText("Sí.")).not.toBeInTheDocument();
  });

  it("al tocar la abierta se cierra", async () => {
    render(<FaqAccordion items={items} />);
    await userEvent.setup().click(screen.getByRole("button", { name: /¿Envían\?/ }));
    expect(screen.queryByText("Sí.")).not.toBeInTheDocument();
  });

  it("sin preguntas no muestra nada", () => {
    const { container } = render(<FaqAccordion items={[]} />);
    expect(container.firstElementChild).toBeEmptyDOMElement();
  });
});

describe("CategoryChips", () => {
  const cats = [
    { id: 1, title: "Labiales", slug: "labiales" },
    { id: 2, title: "Bases" },
  ];

  it("Todo está activo sin categoría y enlaza por slug o por id", () => {
    render(<CategoryChips categories={cats} />);
    expect(screen.getByRole("link", { name: "Todo" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("link", { name: "Labiales" })).toHaveAttribute("href", "/categoria/labiales");
    expect(screen.getByRole("link", { name: "Bases" })).toHaveAttribute("href", "/categoria/2");
  });

  it("marca la categoría activa", () => {
    render(<CategoryChips categories={cats} activeId={2} />);
    expect(screen.getByRole("link", { name: "Bases" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("link", { name: "Todo" })).toHaveAttribute("aria-current", "false");
  });
});

describe("ProductGridPaginated", () => {
  const producto = (id: number, title: string, images?: unknown) =>
    ({ id, title, price: 10, stock: 1, category_id: 1, images, state: "active" }) as never;

  it("normaliza las imágenes que llegan como texto", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => Response.json({ products: [producto(2, "Con foto", ["a.jpg"])], pagination: { hasNextPage: false } })),
    );
    const { container } = renderConProviders(<ProductGridPaginated initialProducts={[producto(1, "Uno")]} initialHasMore />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Ver más" }));
    expect(await screen.findByText("Con foto")).toBeInTheDocument();
    expect(container.querySelectorAll("img")).toHaveLength(1);
  });

  it("sin más páginas no muestra Ver más", () => {
    renderConProviders(<ProductGridPaginated initialProducts={[producto(1, "Uno")]} initialHasMore={false} />);
    expect(screen.queryByRole("button", { name: "Ver más" })).not.toBeInTheDocument();
  });

  it("si no hay forma de paginar no rompe con una respuesta rara", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => Response.json({})));
    renderConProviders(<ProductGridPaginated initialProducts={[producto(1, "Uno")]} initialHasMore />);
    await userEvent.setup().click(screen.getByRole("button", { name: "Ver más" }));
    await screen.findByText("Uno");
    expect(screen.queryByRole("button", { name: "Ver más" })).not.toBeInTheDocument();
  });
});
