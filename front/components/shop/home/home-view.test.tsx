import { afterEach, describe, expect, it } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import { renderConProviders } from "@/test/render-form";
import { HomeView } from "@/components/shop/home/home-view";
import { DEFAULT_STORE, type Store } from "@/lib/shop/store-config";
import type { Category, Product } from "@/lib/types";

afterEach(cleanup);

const producto = (id: number, title: string): Product =>
  ({ id, title, price: 1000, stock: 3, category_id: 1, images: [], state: "active" }) as Product;

const categoria = (id: number, title: string, image: string | null = null): Category => ({ id, title, image, slug: `c${id}` });

const seccion = (id: string, type: string, data: Record<string, unknown>, hidden = false) =>
  ({ id, type, hidden, data }) as unknown as Store["sections"][number];

const tienda = (sections: Store["sections"]): Store => ({
  ...DEFAULT_STORE,
  banner: {
    enabled: true,
    eyebrow: "Nueva colección",
    title_main: "Tu color,",
    title_accent: "a tu manera.",
    subtitle: "Labiales y más",
    cta_label: "Ver novedades",
    cta_href: "/categoria",
    image: "",
  },
  sections,
});

const pintar = (sections: Store["sections"], products: Record<string, Product[]> = {}, categories: Category[] = []) =>
  renderConProviders(<HomeView store={tienda(sections)} categories={categories} products={products} />);

const titulos = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);

describe("HomeView", () => {
  it("muestra el banner con su botón", () => {
    pintar([]);
    expect(screen.getByText(/Tu color,/)).toBeInTheDocument();
    expect(screen.getByText(/a tu manera\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver novedades" })).toHaveAttribute("href", "/categoria");
  });

  const conBanner = (banner: Partial<Store["banner"]>) => {
    const store = tienda([seccion("a", "text", { title: "Primera", body: "x", cta_label: "", cta_href: "" })]);
    store.banner = { ...store.banner, ...banner };
    return renderConProviders(<HomeView store={store} categories={[]} products={{}} />);
  };

  it.each(["", "scene:banner", "scene:crema"])("con la imagen %j el banner es solo texto", (image) => {
    conBanner({ image });
    const portada = screen.getByRole("region", { name: "Portada" });
    expect(portada).toHaveClass("hero-texto");
    expect(within(portada).getByRole("heading", { level: 1 })).toHaveTextContent("Tu color,");
    expect(within(portada).queryByRole("img")).not.toBeInTheDocument();
  });

  it("con una foto subida la muestra al lado del texto", () => {
    conBanner({ image: "https://cdn.test/foto.png" });
    const portada = screen.getByRole("region", { name: "Portada" });
    expect(portada).not.toHaveClass("hero-texto");
    expect(within(portada).getByRole("img", { name: "Portada de Cinnamon" })).toBeInTheDocument();
  });

  it("apagado no se dibuja nada del banner y siguen las secciones", () => {
    conBanner({ enabled: false, image: "https://cdn.test/foto.png" });
    expect(screen.queryByRole("region", { name: "Portada" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Tu color,/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver novedades" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Cinnamon");
    expect(titulos()).toContain("Primera");
  });

  it("dibuja las secciones en el orden recibido", () => {
    pintar(
      [
        seccion("a", "text", { title: "Primera", body: "x", cta_label: "", cta_href: "" }),
        seccion("b", "products", { title: "Segunda", mode: "newest", count: 4, product_ids: [] }),
        seccion("c", "text", { title: "Tercera", body: "y", cta_label: "", cta_href: "" }),
      ],
      { b: [producto(1, "Labial")] },
    );
    expect(titulos().filter((t) => ["Primera", "Segunda", "Tercera"].includes(t ?? ""))).toEqual([
      "Primera",
      "Segunda",
      "Tercera",
    ]);
  });

  it("una sección de productos con productos los muestra con su botón", () => {
    pintar(
      [seccion("b", "products", { title: "Más vendidos", mode: "best_sellers", count: 4, product_ids: [] })],
      { b: [producto(1, "Labial Rubí"), producto(2, "Gloss")] },
    );
    expect(screen.getByRole("heading", { name: "Más vendidos" })).toBeInTheDocument();
    expect(screen.getByText("Labial Rubí")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Agregar al carrito" })).toHaveLength(2);
  });

  it.each([
    ["con lista vacía", { b: [] }],
    ["sin entrada", {}],
  ])("una sección de productos %s no se muestra", (_caso, products) => {
    pintar([seccion("b", "products", { title: "Vacía", mode: "manual", count: 4, product_ids: ["x"] })], products);
    expect(screen.queryByText("Vacía")).not.toBeInTheDocument();
  });

  it("categories sin categorías no se muestra", () => {
    pintar([seccion("c", "categories", { title: "Nuestras categorías" })], {}, []);
    expect(screen.queryByText("Nuestras categorías")).not.toBeInTheDocument();
  });

  it("categories con categorías las enlaza, con o sin imagen", () => {
    pintar(
      [seccion("c", "categories", { title: "Nuestras categorías" })],
      {},
      [categoria(1, "Labiales"), categoria(2, "Bases", "https://cdn.test/b.jpg")],
    );
    expect(screen.getByRole("heading", { name: "Nuestras categorías" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Labiales/ })).toHaveAttribute("href", "/categoria/c1");
    expect(screen.getByRole("link", { name: /Bases/ })).toHaveAttribute("href", "/categoria/c2");
  });

  it("ignora un tipo de sección desconocido y sigue con las demás", () => {
    pintar([
      seccion("x", "carrusel_nuevo", { title: "Rara" }),
      seccion("a", "text", { title: "Bienvenida", body: "Hola", cta_label: "", cta_href: "" }),
    ]);
    expect(screen.queryByText("Rara")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Bienvenida" })).toBeInTheDocument();
  });

  it("text muestra su cuerpo y un botón con enlace seguro", () => {
    pintar([seccion("a", "text", { title: "Hola", body: "Cuerpo del texto", cta_label: "Conocenos", cta_href: "/faq" })]);
    expect(screen.getByText("Cuerpo del texto")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Conocenos" })).toHaveAttribute("href", "/faq");
  });

  it.each(["javascript:alert(1)", "//evil.test", "data:text/html,x"])("no enlaza el href inseguro %s", (href) => {
    pintar([seccion("a", "text", { title: "Hola", body: "x", cta_label: "Ir", cta_href: href })]);
    const enlace = screen.queryByRole("link", { name: "Ir" });
    expect(enlace === null || enlace.getAttribute("href") !== href).toBe(true);
  });

  it("benefits muestra cada beneficio", () => {
    pintar([
      seccion("b", "benefits", {
        items: [
          { icon: "store", title: "Retiro en Candelaria", detail: "Coordinás y pasás" },
          { icon: "truck", title: "Envíos en la zona", detail: "Llegamos a tu puerta" },
        ],
      }),
    ]);
    expect(screen.getByText("Retiro en Candelaria")).toBeInTheDocument();
    expect(screen.getByText("Llegamos a tu puerta")).toBeInTheDocument();
  });

  it("image_text muestra sus paneles con título y botón", () => {
    pintar([
      seccion("i", "image_text", {
        panels: [
          { title: "Labios que hablan", body: "Colores", cta_label: "Ver productos", cta_href: "/categoria", image: "scene:labial-grande" },
          { title: "Piel que brilla", body: "Bases", cta_label: "", cta_href: "", image: "https://cdn.test/p.jpg" },
        ],
      }),
    ]);
    expect(screen.getByText("Labios que hablan")).toBeInTheDocument();
    expect(screen.getByText("Piel que brilla")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver productos" })).toHaveAttribute("href", "/categoria");
  });

  it("image_grid muestra el título, el enlace y cada ítem", () => {
    pintar([
      seccion("g", "image_grid", {
        title: "Lo nuevo",
        link_label: "Ver todo",
        link_href: "/categoria",
        items: [
          { image: "scene:crema", title: "Cremas", href: "/categoria/cremas" },
          { image: "scene:trazo", title: "Trazos", href: "" },
        ],
      }),
    ]);
    expect(screen.getByRole("heading", { name: "Lo nuevo" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver todo" })).toHaveAttribute("href", "/categoria");
    expect(screen.getByRole("link", { name: /Cremas/ })).toHaveAttribute("href", "/categoria/cremas");
    expect(screen.getByText("Trazos")).toBeInTheDocument();
  });
});

describe("HomeView: casos límite", () => {
  const producto4 = [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => producto(n, `Prod ${n}`));
  const prods = (count: number, mode = "newest") =>
    seccion("p", "products", { title: "Lista", mode, count, product_ids: [] });

  it("una sección oculta no se dibuja", () => {
    pintar([seccion("a", "text", { title: "Oculta", body: "", cta_label: "", cta_href: "" }, true)]);
    expect(screen.queryByText("Oculta")).not.toBeInTheDocument();
  });

  it.each([
    [4, 4],
    [8, 8],
  ])("con count %d muestra como máximo %d productos", (count, esperado) => {
    pintar([prods(count)], { p: producto4 });
    expect(screen.getAllByRole("button", { name: "Agregar al carrito" })).toHaveLength(esperado);
  });

  it("en modo manual muestra todos los elegidos", () => {
    pintar([prods(4, "manual")], { p: producto4.slice(0, 6) });
    expect(screen.getAllByRole("button", { name: "Agregar al carrito" })).toHaveLength(6);
  });

  it.each([
    ["benefits", { items: [] }],
    ["image_text", { panels: [] }],
  ])("%s sin contenido no se muestra", (type, data) => {
    const { container } = pintar([seccion("x", type, data)]);
    expect(container.querySelector(".benef, .imgtexto")).toBeNull();
  });

  it("un panel único ocupa todo el ancho y sin texto ni botón no los dibuja", () => {
    const { container } = pintar([
      seccion("i", "image_text", { panels: [{ title: "Solo", body: "", cta_label: "", cta_href: "", image: "scene:crema" }] }),
    ]);
    expect(screen.getByText("Solo")).toBeInTheDocument();
    expect(container.querySelector(".solo")).not.toBeNull();
    expect(within(container.querySelector(".solo") as HTMLElement).queryByRole("link")).toBeNull();
  });

  it("un beneficio con ícono desconocido igual se muestra", () => {
    pintar([seccion("b", "benefits", { items: [{ icon: "raro", title: "Beneficio raro", detail: "d" }] })]);
    expect(screen.getByText("Beneficio raro")).toBeInTheDocument();
  });

  it("el banner sin eyebrow, acento, subtítulo ni botón válido muestra solo el título", () => {
    const store = tienda([]);
    store.banner = { ...store.banner, eyebrow: "", title_accent: "", subtitle: "", cta_label: "Ir", cta_href: "javascript:x" };
    renderConProviders(<HomeView store={store} categories={[]} products={{}} />);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Tu color,");
    expect(screen.queryByRole("link", { name: "Ir" })).not.toBeInTheDocument();
  });

  it("las categorías con foto la muestran y las demás usan escenas distintas", () => {
    pintar(
      [seccion("c", "categories", { title: "Cats" })],
      {},
      [categoria(1, "Con foto", "https://cdn.test/a.jpg"), categoria(2, "Sin A"), categoria(3, "Sin B")],
    );
    expect(screen.getByRole("img", { name: "Con foto" })).toBeInTheDocument();
    const a = screen.getByRole("img", { name: "Sin A" }).innerHTML + screen.getByRole("img", { name: "Sin A" }).className;
    const b = screen.getByRole("img", { name: "Sin B" }).innerHTML + screen.getByRole("img", { name: "Sin B" }).className;
    expect(a).not.toBe(b);
  });

  it("la escena de una categoría sin foto no depende del orden recibido", () => {
    const cats = [categoria(1, "Uno"), categoria(2, "Dos"), categoria(3, "Tres")];
    const firma = (lista: Category[]) => {
      const { unmount } = pintar([seccion("c", "categories", { title: "Cats" })], {}, lista);
      const r = Object.fromEntries(cats.map((c) => [c.title, screen.getByRole("img", { name: c.title }).outerHTML]));
      unmount();
      return r;
    };
    expect(firma([...cats].reverse())).toEqual(firma(cats));
  });

  it("image_grid sin enlace seguro en un ítem lo dibuja sin enlace y sin botón de ver todo", () => {
    pintar([
      seccion("g", "image_grid", {
        title: "Grilla",
        link_label: "Ver",
        link_href: "javascript:x",
        items: [{ image: "scene:crema", title: "Sin enlace", href: "javascript:x" }, { image: "scene:trazo", title: "", href: "/x" }],
      }),
    ]);
    expect(screen.getByText("Sin enlace")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Sin enlace/ })).not.toBeInTheDocument();
  });

  it("text sin cuerpo ni botón muestra solo el título", () => {
    pintar([seccion("t", "text", { title: "Solo título", body: "", cta_label: "", cta_href: "" })]);
    expect(screen.getByRole("heading", { name: "Solo título" })).toBeInTheDocument();
  });
});

describe("HomeView: datos incompletos", () => {
  it.each(["benefits", "image_text", "image_grid"])("%s sin su lista no rompe", (type) => {
    pintar([seccion("x", type, type === "image_grid" ? { title: "G", link_label: "", link_href: "" } : {})]);
    expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument();
  });

  it("image_grid con ítem sin href lo dibuja sin enlace", () => {
    pintar([seccion("g", "image_grid", { title: "G", link_label: "", link_href: "", items: [{ image: "scene:crema", title: "Plano" }] })]);
    expect(screen.getByText("Plano")).toBeInTheDocument();
  });

  it("un botón sin enlace no se dibuja", () => {
    pintar([seccion("t", "text", { title: "T", body: "b", cta_label: "Ir", cta_href: undefined })]);
    expect(screen.queryByRole("link", { name: "Ir" })).not.toBeInTheDocument();
  });
});
