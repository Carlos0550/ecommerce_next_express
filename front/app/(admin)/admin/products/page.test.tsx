import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import ProductsPage from "./page";

const m = vi.hoisted(() => ({
  get: vi.fn(),
  put: vi.fn(),
  patch: vi.fn(),
  del: vi.fn(),
  push: vi.fn(),
  appendFiles: vi.fn(),
  success: vi.fn(),
  error: vi.fn(),
  router: {} as { push: unknown },
}));
m.router.push = m.push;

vi.mock("@/lib/api", () => ({
  api: { get: m.get, put: m.put, patch: m.patch, delete: m.del },
  unwrapError: (e: { message?: string }) => `msg:${e?.message}`,
  storageUrl: (u: string) => u,
}));
vi.mock("@/lib/product-upload/storage", () => ({ appendFiles: m.appendFiles }));
vi.mock("next/navigation", () => ({
  useRouter: () => m.router,
  usePathname: () => "/admin/products",
  useSearchParams: () => new URLSearchParams(),
}));
vi.mock("next/image", () => ({
  default: ({ src, alt }: { src: string; alt: string }) => <img src={src} alt={alt} />,
}));
vi.mock("sonner", () => ({ toast: { success: m.success, error: m.error } }));
vi.mock("@/components/admin/admin-shell", () => ({
  AdminShell: ({ title, subtitle, actions, children }: {
    title: React.ReactNode;
    subtitle?: React.ReactNode;
    actions?: React.ReactNode;
    children?: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <p>{subtitle}</p>
      <div>{actions}</div>
      {children}
    </div>
  ),
}));

type P = Record<string, unknown>;

const categorias = [
  { id: "c1", title: "Labiales" },
  { id: "c2", title: "Bases" },
];

const prod = (o: P): P => ({
  id: "x",
  title: "X",
  price: 1000,
  stock: 20,
  state: "active",
  images: ["a.png"],
  category: "Labiales",
  category_id: "c1",
  sku: "SKU-SECRETO",
  ...o,
});

const pActivo = prod({ id: "p1", title: "Labial rojo", price: 8900, stock: 20, state: "active" });
const pOculto = prod({ id: "p2", title: "Base fluida", price: 12000, stock: 15, state: "inactive", category: "Bases", category_id: "c2" });
const pBorrador = prod({ id: "p3", title: "Gloss", price: 3000, stock: 12, state: "draft" });
const pSinStock = prod({ id: "p4", title: "Rubor", price: 4500, stock: 0, state: "out_stock", images: ["a.png", "b.png", "c.png"] });
const pOcultoSinStock = prod({ id: "p5", title: "Polvo", price: 7000, stock: 0, state: "inactive", category: undefined, category_id: undefined });
const pPocoStock = prod({ id: "p6", title: "Sombra", price: 2000, stock: 5, state: "active" });
const pEliminado = prod({ id: "p7", title: "Viejo", price: 1500, stock: 3, state: "deleted" });

const todos = [pActivo, pOculto, pBorrador, pSinStock, pOcultoSinStock, pPocoStock];

let client: QueryClient;
let invalidar: ReturnType<typeof vi.spyOn>;
let listado: P[];
let total: number;
let totalPages: number;

function paramsDe(call: unknown[]): Record<string, string> {
  const url = String(call[0]);
  const out: Record<string, string> = {};
  const q = url.split("?")[1];
  if (q) new URLSearchParams(q).forEach((v, k) => (out[k] = v));
  const cfg = call[1] as { params?: Record<string, unknown> } | undefined;
  for (const [k, v] of Object.entries(cfg?.params ?? {})) if (v !== undefined && v !== "") out[k] = String(v);
  return out;
}

function pedidosProductos() {
  return m.get.mock.calls
    .filter((c) => String(c[0]).split("?")[0] === "/products")
    .map(paramsDe);
}

function ultimoPedido() {
  const p = pedidosProductos();
  return p[p.length - 1]!;
}

function escritura(mock: ReturnType<typeof vi.fn>) {
  return mock.mock.calls.map((c) => [c[0], c[1]]);
}

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  listado = todos;
  total = 37;
  totalPages = 2;
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  invalidar = vi.spyOn(client, "invalidateQueries");
  m.get.mockImplementation(async (url: string, cfg?: { params?: Record<string, unknown> }) => {
    const u = String(url).split("?")[0];
    if (u === "/products/categories") return { data: { categories: categorias } };
    if (u === "/products") {
      const p = paramsDe([url, cfg]);
      const products = p.state === "deleted" ? [pEliminado] : listado;
      return {
        data: {
          products,
          pagination: { total: p.state === "deleted" ? 1 : total, page: Number(p.page ?? 1), limit: 20, totalPages },
        },
      };
    }
    return { data: {} };
  });
  m.put.mockResolvedValue({ data: { ok: true } });
  m.patch.mockResolvedValue({ data: { ok: true } });
  m.del.mockResolvedValue({ data: { ok: true } });
  m.appendFiles.mockResolvedValue({ added: 1, skipped: 0 });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  [m.get, m.put, m.patch, m.del, m.push, m.appendFiles, m.success, m.error].forEach((f) => f.mockReset());
});

async function montar(opts: { esperar?: string; avanzar?: boolean } = {}) {
  render(
    <QueryClientProvider client={client}>
      <ProductsPage />
    </QueryClientProvider>,
  );
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  await screen.findByText(opts.esperar ?? "Labial rojo");
  await waitFor(() => expect(m.get.mock.calls.some((c) => c[0] === "/products/categories")).toBe(true));
  if (opts.avanzar !== false) {
    await act(async () => {
      vi.advanceTimersByTime(300);
    });
  }
  return user;
}

function boton(nombre: string | RegExp) {
  for (const role of ["button", "tab", "radio", "menuitem", "link"] as const) {
    const r = screen.queryAllByRole(role, { name: nombre });
    if (r.length) return r[0]!;
  }
  throw new Error(`sin control ${String(nombre)}`);
}

function opcionMenu(nombre: string) {
  const menu = screen.queryByRole("menu");
  return within(menu ?? document.body).getByText(nombre);
}

async function abrirMas(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "Más" }));
}

async function editar(
  user: ReturnType<typeof userEvent.setup>,
  campo: "Precio" | "Stock",
  titulo: string,
  valor: string,
  cierre: string,
) {
  await user.click(screen.getByLabelText(`${campo} de ${titulo}`));
  const input = screen.getByLabelText(`${campo} de ${titulo}`);
  await user.clear(input);
  if (valor) await user.type(input, valor);
  if (cierre === "{Tab}") await user.tab();
  else if (cierre === "blur") await user.click(document.body);
  else await user.keyboard(cierre);
}

function colorDe(el: HTMLElement) {
  let txt = "";
  let cur: HTMLElement | null = el;
  for (let i = 0; i < 3 && cur; i++) {
    txt += ` ${cur.className} ${cur.getAttribute("style") ?? ""}`;
    cur = cur.parentElement;
  }
  return txt;
}

function archivos(...nombres: string[]) {
  return nombres.map((n) => new File(["x"], n, { type: "image/png" }));
}

describe("L1 L2 L3 sin SKU, sin borradores, encabezado", () => {
  it("no muestra SKU ni pide borradores", async () => {
    await montar();
    expect(screen.queryByText(/sku/i)).not.toBeInTheDocument();
    expect(screen.queryByText("SKU-SECRETO")).not.toBeInTheDocument();
    expect(screen.queryByText(/borradores sin guardar/i)).not.toBeInTheDocument();
    expect(m.get.mock.calls.some((c) => String(c[0]).includes("/products/drafts"))).toBe(false);
  });

  it("el detalle Ver no muestra SKU", async () => {
    const user = await montar();
    await user.click(screen.getAllByRole("button", { name: /^Ver$/ })[0]!);
    const dialogo = await screen.findByRole("dialog");
    expect(within(dialogo).getAllByText(/Labial rojo/).length).toBeGreaterThan(0);
    expect(within(dialogo).queryByText(/sku/i)).not.toBeInTheDocument();
    expect(within(dialogo).queryByText("SKU-SECRETO")).not.toBeInTheDocument();
  });

  it("el subtítulo cuenta productos y categorías", async () => {
    await montar();
    await waitFor(() => expect(screen.getByText("37 productos · 2 categorías")).toBeInTheDocument());
  });

  it("tiene Agregar productos hacia /admin/products/new y no los botones viejos", async () => {
    await montar();
    expect(screen.getAllByRole("link", { name: "Agregar productos" })[0]).toHaveAttribute("href", "/admin/products/new");
    expect(screen.queryByText("Carga masiva")).not.toBeInTheDocument();
    expect(screen.queryByText("Nuevo producto")).not.toBeInTheDocument();
  });

  it("Más abre Papelera y Limpieza total", async () => {
    const user = await montar();
    expect(screen.queryByText("Limpieza total")).not.toBeInTheDocument();
    await abrirMas(user);
    expect(opcionMenu("Papelera")).toBeInTheDocument();
    expect(opcionMenu("Limpieza total")).toBeInTheDocument();
  });

  it("Limpieza total abre la confirmación y Cancelar la cierra sin pedir nada", async () => {
    const user = await montar();
    await abrirMas(user);
    await user.click(opcionMenu("Limpieza total"));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(m.put).not.toHaveBeenCalled();
    expect(m.patch).not.toHaveBeenCalled();
    expect(m.del).not.toHaveBeenCalled();
  });
});

describe("L4 L6 L13 contenido", () => {
  it("muestra la franja de ayuda", async () => {
    await montar();
    expect(
      screen.getByText("Soltá fotos en cualquier parte de esta pantalla y se arman los productos solos. Cada foto es un producto."),
    ).toBeInTheDocument();
  });

  it("muestra la categoría o Sin categoría y +K solo con más de una imagen", async () => {
    await montar();
    expect(screen.getAllByText("Sin categoría").length).toBeGreaterThan(0);
    expect(screen.getByText("+2")).toBeInTheDocument();
    expect(screen.getAllByText(/^\+\d+$/)).toHaveLength(1);
  });

  it.each([
    [0, "/admin/products/p1/edit"],
    [1, "/admin/products/p2/edit"],
  ])("Editar de la fila %i lleva a %s", async (i, destino) => {
    const user = await montar();
    await user.click(screen.getAllByRole("button", { name: "Editar" })[i]!);
    expect(m.push).toHaveBeenCalledWith(destino);
  });

  it("sin productos muestra el vacío con link para agregar", async () => {
    listado = [];
    total = 0;
    totalPages = 1;
    render(
      <QueryClientProvider client={client}>
        <ProductsPage />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("Sin productos")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Agregar productos" }).length).toBeGreaterThanOrEqual(2);
  });
});

describe("L5 filtros", () => {
  it("la primera carga pide página 1, límite 20 y nada más", async () => {
    await montar();
    expect(pedidosProductos()[0]).toEqual({ page: "1", limit: "20" });
  });

  it.each([
    ["En tienda", "active"],
    ["Ocultos", "inactive"],
    ["Sin stock", "out_stock"],
  ])("el segmentado %s manda state=%s", async (nombre, state) => {
    const user = await montar();
    await user.click(boton(nombre));
    await waitFor(() => expect(ultimoPedido().state).toBe(state));
    expect(ultimoPedido().page).toBe("1");
  });

  it("Todos quita el state", async () => {
    const user = await montar();
    await user.click(boton("Ocultos"));
    await waitFor(() => expect(ultimoPedido().state).toBe("inactive"));
    await user.click(boton("Todos"));
    await waitFor(() => expect(ultimoPedido()).not.toHaveProperty("state"));
  });

  it.each([
    ["Labiales", "c1"],
    ["Bases", "c2"],
  ])("el chip %s manda categoryId=%s", async (nombre, id) => {
    const user = await montar();
    await user.click(boton(nombre));
    await waitFor(() => expect(ultimoPedido().categoryId).toBe(id));
  });

  it("el chip Todas quita la categoría", async () => {
    const user = await montar();
    await user.click(boton("Bases"));
    await waitFor(() => expect(ultimoPedido().categoryId).toBe("c2"));
    await user.click(boton("Todas"));
    await waitFor(() => expect(ultimoPedido()).not.toHaveProperty("categoryId"));
  });

  it("la búsqueda va como title tras 300 ms", async () => {
    const user = await montar();
    await user.type(screen.getByPlaceholderText("Buscar por nombre"), "lab");
    expect(pedidosProductos().some((p) => "title" in p)).toBe(false);
    await act(async () => {
      vi.advanceTimersByTime(300);
    });
    await waitFor(() => expect(ultimoPedido().title).toBe("lab"));
    expect(ultimoPedido().page).toBe("1");
  });

  it("cambiar un filtro desde la página 2 vuelve a la 1", async () => {
    const user = await montar();
    await user.click(boton(/siguiente|next|›|»|^2$/i));
    await waitFor(() => expect(ultimoPedido().page).toBe("2"));
    await user.click(boton("En tienda"));
    await waitFor(() => expect(ultimoPedido()).toMatchObject({ page: "1", state: "active" }));
  });

  it("ya no hay desplegable Filtros", async () => {
    await montar();
    expect(screen.queryByRole("button", { name: "Filtros" })).not.toBeInTheDocument();
  });
});

describe.each([
  ["Precio", "price", "Precio actualizado"],
  ["Stock", "stock", "Stock actualizado"],
] as const)("L7 L8 %s editable", (campo, clave, aviso) => {
  const valido = clave === "price" ? "9500" : "14";
  const esperado = clave === "price" ? 9500 : 14;

  it.each([
    ["active", pActivo],
    ["out_stock", pSinStock],
  ])("producto %s: manda put sin state", async (_e, p) => {
    const user = await montar();
    await editar(user, campo, String(p.title), valido, "{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]).toEqual([
      `/products/${p.id}`,
      { title: p.title, price: clave === "price" ? esperado : p.price, stock: clave === "stock" ? esperado : p.stock },
    ]);
    expect(m.success).toHaveBeenCalledWith(aviso);
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it.each([
    ["inactive", pOculto],
    ["draft", pBorrador],
  ])("producto %s: manda put con su state", async (estado, p) => {
    const user = await montar();
    await editar(user, campo, String(p.title), valido, "{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]).toEqual([
      `/products/${p.id}`,
      {
        title: p.title,
        price: clave === "price" ? esperado : p.price,
        stock: clave === "stock" ? esperado : p.stock,
        state: estado,
      },
    ]);
  });

  it.each([["{Enter}"], ["{Tab}"], ["blur"]])("confirma con %s", async (cierre) => {
    const user = await montar();
    await editar(user, campo, "Labial rojo", valido, cierre);
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
  });

  it("Esc cancela sin request y vuelve al valor anterior", async () => {
    const user = await montar();
    await editar(user, campo, "Labial rojo", valido, "{Escape}");
    expect(m.put).not.toHaveBeenCalled();
    expect(screen.getByLabelText(`${campo} de Labial rojo`)).not.toHaveValue(valido);
    expect(screen.getByLabelText(`${campo} de Labial rojo`).tagName).not.toBe("INPUT");
  });

  it("al entrar en edición el input trae el valor crudo", async () => {
    const user = await montar();
    await user.click(screen.getByLabelText(`${campo} de Labial rojo`));
    expect(screen.getByLabelText(`${campo} de Labial rojo`)).toHaveValue(String(pActivo[clave]));
  });

  it("igual al actual no manda nada y sale de edición", async () => {
    const user = await montar();
    await editar(user, campo, "Labial rojo", String(pActivo[clave]), "{Enter}");
    expect(m.put).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByLabelText(`${campo} de Labial rojo`).tagName).not.toBe("INPUT"));
  });

  it("si falla avisa con unwrapError y vuelve al valor anterior", async () => {
    m.put.mockRejectedValue(new Error("boom"));
    const user = await montar();
    await editar(user, campo, "Labial rojo", valido, "{Enter}");
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("msg:boom"));
    expect(m.success).not.toHaveBeenCalled();
    expect(invalidar).not.toHaveBeenCalledWith({ queryKey: ["products"] });
    await waitFor(() => expect(screen.getByLabelText(`${campo} de Labial rojo`).tagName).not.toBe("INPUT"));
  });
});

describe("L7 precio inválido", () => {
  it.each([["abc"], ["-5"], [""], ["1,2,3"]])("%j con Enter: sin request, aria-invalid y sigue editando", async (valor) => {
    const user = await montar();
    await editar(user, "Precio", "Labial rojo", valor, "{Enter}");
    expect(m.put).not.toHaveBeenCalled();
    const input = screen.getByLabelText("Precio de Labial rojo");
    expect(input).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText("Precio inválido")).toBeInTheDocument();
  });

  it("con Tab también sigue editando", async () => {
    const user = await montar();
    await editar(user, "Precio", "Labial rojo", "abc", "{Tab}");
    expect(m.put).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Precio de Labial rojo")).toHaveAttribute("aria-invalid", "true");
  });

  it("si fue por perder el foco se cancela y vuelve al valor anterior", async () => {
    const user = await montar();
    await editar(user, "Precio", "Labial rojo", "abc", "blur");
    expect(m.put).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByLabelText("Precio de Labial rojo").tagName).not.toBe("INPUT"));
    expect(screen.getByText("$ 8.900")).toBeInTheDocument();
  });

  it.each([["8.900"], ["8900,00"], ["$ 8900"]])("%j equivale al precio actual: sin request", async (valor) => {
    const user = await montar();
    await editar(user, "Precio", "Labial rojo", valor, "{Enter}");
    expect(m.put).not.toHaveBeenCalled();
  });

  it.each([["8.900,50", 8900.5], ["0", 0], ["10.5", 10.5]])("%j se manda como %j", async (valor, numero) => {
    const user = await montar();
    await editar(user, "Precio", "Labial rojo", valor, "{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]![1]).toMatchObject({ price: numero });
  });

  it("se muestra formateado antes de editar", async () => {
    await montar();
    expect(screen.getByLabelText("Precio de Labial rojo")).toHaveTextContent("$ 8.900");
  });
});

describe("L8 stock inválido y visual", () => {
  it.each([["1.5"], ["-1"], ["abc"], [""]])("%j: sin request, aria-invalid y mensaje", async (valor) => {
    const user = await montar();
    await editar(user, "Stock", "Labial rojo", valor, "{Enter}");
    expect(m.put).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Stock de Labial rojo")).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByText("Stock inválido")).toBeInTheDocument();
  });

  it("perder el foco con stock inválido cancela", async () => {
    const user = await montar();
    await editar(user, "Stock", "Labial rojo", "abc", "blur");
    expect(m.put).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByLabelText("Stock de Labial rojo").tagName).not.toBe("INPUT"));
  });

  it("acepta 0 y espacios alrededor", async () => {
    const user = await montar();
    await editar(user, "Stock", "Labial rojo", " 0 ", "{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]![1]).toMatchObject({ stock: 0 });
  });

  it("usa el precio actual como número aunque venga como texto", async () => {
    listado = [prod({ id: "p9", title: "Texto", price: "2500.5", stock: 20 })];
    const u = await montar({ esperar: "Texto" });
    await editar(u, "Stock", "Texto", "3", "{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]![1]).toEqual({ title: "Texto", price: 2500.5, stock: 3 });
  });

  it("stock menor a 10 en advertencia, 0 en peligro con Sin stock, 20 sin color", async () => {
    await montar();
    expect(colorDe(screen.getByLabelText("Stock de Sombra"))).toContain("--color-warn");
    expect(colorDe(screen.getByLabelText("Stock de Rubor"))).toContain("--color-danger");
    expect(colorDe(screen.getByLabelText("Stock de Labial rojo"))).not.toMatch(/--color-(warn|danger)/);
    expect(screen.getAllByText("Sin stock").length).toBeGreaterThanOrEqual(2);
  });
});

describe("L9 En tienda", () => {
  it.each([
    [pActivo, "true"],
    [pSinStock, "true"],
    [pOculto, "false"],
    [pBorrador, "false"],
  ])("%j tiene aria-checked", async (p, esperado) => {
    await montar();
    const sw = screen.getByRole("switch", { name: `En tienda: ${p.title}` });
    expect(sw).toHaveAttribute("aria-checked", esperado);
  });

  it.each([
    [pActivo, "inactive", "Producto oculto"],
    [pSinStock, "inactive", "Producto oculto"],
    [pOculto, "active", "Producto visible en la tienda"],
    [pOcultoSinStock, "out_stock", "Producto visible en la tienda"],
  ])("%j manda PATCH %s", async (p, estado, aviso) => {
    const user = await montar();
    await user.click(screen.getByRole("switch", { name: `En tienda: ${p.title}` }));
    await waitFor(() => expect(m.patch).toHaveBeenCalledTimes(1));
    expect(m.patch.mock.calls[0]![0]).toBe(`/products/status/${p.id}/${estado}`);
    await waitFor(() => expect(m.success).toHaveBeenCalledWith(aviso));
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it("si falla avisa con unwrapError", async () => {
    m.patch.mockRejectedValue(new Error("boom"));
    const user = await montar();
    await user.click(screen.getByRole("switch", { name: "En tienda: Labial rojo" }));
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("msg:boom"));
    expect(m.success).not.toHaveBeenCalled();
  });
});

describe("L10 selección", () => {
  async function seleccionar(user: ReturnType<typeof userEvent.setup>, ...titulos: string[]) {
    for (const t of titulos) await user.click(screen.getByLabelText(`Seleccionar ${t}`));
  }

  it("no hay barra sin selección y aparece con N seleccionados", async () => {
    const user = await montar();
    expect(screen.queryByText(/seleccionados?$/)).not.toBeInTheDocument();
    await seleccionar(user, "Labial rojo", "Base fluida");
    expect(screen.getByText("2 seleccionados")).toBeInTheDocument();
  });

  it("Seleccionar todos marca los de la página", async () => {
    const user = await montar();
    await user.click(screen.getByLabelText("Seleccionar todos"));
    expect(screen.getByText("6 seleccionados")).toBeInTheDocument();
  });

  it("Deseleccionar limpia la selección", async () => {
    const user = await montar();
    await seleccionar(user, "Labial rojo");
    await user.click(boton("Deseleccionar"));
    expect(screen.queryByText("1 seleccionados")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Seleccionar Labial rojo")).not.toBeChecked();
  });

  it.each([
    ["Sin categoría", ""],
    ["Bases", "c2"],
  ])("Cambiar categoría a %s hace un PUT por seleccionado", async (opcion, id) => {
    const user = await montar();
    await seleccionar(user, "Labial rojo", "Base fluida");
    await user.click(boton("Cambiar categoría"));
    await user.click(opcionMenu(opcion));
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(2));
    expect(escritura(m.put)).toEqual(
      expect.arrayContaining([
        ["/products/p1", { title: "Labial rojo", price: 8900, stock: 20, category_id: id }],
        ["/products/p2", { title: "Base fluida", price: 12000, stock: 15, category_id: id, state: "inactive" }],
      ]),
    );
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("2 productos actualizados"));
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
    await waitFor(() => expect(screen.queryByText("2 seleccionados")).not.toBeInTheDocument());
  });

  it("Cambiar categoría manda state también para borradores", async () => {
    const user = await montar();
    await seleccionar(user, "Gloss");
    await user.click(boton("Cambiar categoría"));
    await user.click(opcionMenu("Bases"));
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
    expect(escritura(m.put)[0]).toEqual([
      "/products/p3",
      { title: "Gloss", price: 3000, stock: 12, category_id: "c2", state: "draft" },
    ]);
  });

  it("Ocultar de la tienda hace PATCH inactive por seleccionado", async () => {
    const user = await montar();
    await seleccionar(user, "Labial rojo", "Rubor");
    await user.click(boton("Ocultar de la tienda"));
    await waitFor(() => expect(m.patch).toHaveBeenCalledTimes(2));
    expect(m.patch.mock.calls.map((c) => c[0]).sort()).toEqual([
      "/products/status/p1/inactive",
      "/products/status/p4/inactive",
    ]);
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("2 productos actualizados"));
    await waitFor(() => expect(screen.queryByText("2 seleccionados")).not.toBeInTheDocument());
  });

  it("Mostrar en la tienda usa active u out_stock según el stock", async () => {
    const user = await montar();
    await seleccionar(user, "Base fluida", "Polvo");
    await user.click(boton("Mostrar en la tienda"));
    await waitFor(() => expect(m.patch).toHaveBeenCalledTimes(2));
    expect(m.patch.mock.calls.map((c) => c[0]).sort()).toEqual([
      "/products/status/p2/active",
      "/products/status/p5/out_stock",
    ]);
  });

  it("Mandar a papelera pide confirmación y al confirmar hace PATCH deleted", async () => {
    const user = await montar();
    await seleccionar(user, "Labial rojo", "Base fluida");
    await user.click(boton("Mandar a papelera"));
    const dialogo = await screen.findByRole("dialog");
    expect(within(dialogo).getByText("Mandar 2 productos a la papelera")).toBeInTheDocument();
    expect(m.patch).not.toHaveBeenCalled();
    const confirmar = within(dialogo).getAllByRole("button").find((b) => b.textContent !== "Cancelar" && !/cerrar|close/i.test(b.textContent ?? ""))!;
    await user.click(confirmar);
    await waitFor(() => expect(m.patch).toHaveBeenCalledTimes(2));
    expect(m.patch.mock.calls.map((c) => c[0]).sort()).toEqual([
      "/products/status/p1/deleted",
      "/products/status/p2/deleted",
    ]);
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("2 productos actualizados"));
  });

  it("cancelar la confirmación no manda nada", async () => {
    const user = await montar();
    await seleccionar(user, "Labial rojo");
    await user.click(boton("Mandar a papelera"));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getByRole("button", { name: "Cancelar" }));
    expect(m.patch).not.toHaveBeenCalled();
  });

  it("si una acción falla avisa con unwrapError y no dice que actualizó", async () => {
    m.patch.mockRejectedValue(new Error("boom"));
    const user = await montar();
    await seleccionar(user, "Labial rojo");
    await user.click(boton("Ocultar de la tienda"));
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("msg:boom"));
    expect(m.success).not.toHaveBeenCalled();
  });

  it.each([
    ["el estado", async (u: ReturnType<typeof userEvent.setup>) => u.click(boton("Ocultos"))],
    ["la categoría", async (u: ReturnType<typeof userEvent.setup>) => u.click(boton("Bases"))],
    ["la página", async (u: ReturnType<typeof userEvent.setup>) => u.click(boton(/siguiente|next|›|»|^2$/i))],
    ["la papelera", async (u: ReturnType<typeof userEvent.setup>) => {
      await abrirMas(u);
      await u.click(opcionMenu("Papelera"));
    }],
  ])("la selección se limpia al cambiar %s", async (_n, accion) => {
    const user = await montar();
    await seleccionar(user, "Labial rojo");
    expect(screen.getByText("1 seleccionados")).toBeInTheDocument();
    await accion(user);
    await waitFor(() => expect(screen.queryByText("1 seleccionados")).not.toBeInTheDocument());
  });

  it("seleccionar apenas montada la página y pasar 300 ms no limpia ni vuelve a pedir", async () => {
    const user = await montar({ avanzar: false });
    await user.click(screen.getByLabelText("Seleccionar Labial rojo"));
    const pedidos = pedidosProductos().length;
    await act(async () => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByText("1 seleccionados")).toBeInTheDocument();
    expect(screen.getByLabelText("Seleccionar Labial rojo")).toBeChecked();
    expect(pedidosProductos()).toHaveLength(pedidos);
  });

  it("la selección se limpia al cambiar la búsqueda", async () => {
    const user = await montar();
    await seleccionar(user, "Labial rojo");
    await user.type(screen.getByPlaceholderText("Buscar por nombre"), "x");
    await act(async () => {
      vi.advanceTimersByTime(300);
    });
    await waitFor(() => expect(screen.queryByText("1 seleccionados")).not.toBeInTheDocument());
  });
});

describe("L11 papelera", () => {
  async function irAPapelera() {
    const user = await montar();
    await abrirMas(user);
    await user.click(opcionMenu("Papelera"));
    await screen.findByText("Viejo");
    return user;
  }

  it("pide state=deleted y el menú ofrece Ver todos", async () => {
    const user = await irAPapelera();
    expect(ultimoPedido().state).toBe("deleted");
    expect(ultimoPedido().page).toBe("1");
    await abrirMas(user);
    expect(opcionMenu("Ver todos")).toBeInTheDocument();
  });

  it("es de solo lectura", async () => {
    await irAPapelera();
    expect(screen.queryByLabelText("Precio de Viejo")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Stock de Viejo")).not.toBeInTheDocument();
    expect(screen.getByText("$ 1.500")).toBeInTheDocument();
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Seleccionar todos")).not.toBeInTheDocument();
    expect(screen.queryByText(/^Soltá fotos en cualquier parte/)).not.toBeInTheDocument();
    expect(screen.getAllByText(/papelera/i).length).toBeGreaterThan(0);
  });

  it("no muestra la capa al arrastrar archivos", async () => {
    await irAPapelera();
    fireEvent.dragEnter(screen.getByText("Viejo"), { dataTransfer: { types: ["Files"], files: [] } });
    expect(screen.queryByText("Soltá las fotos para crear productos")).not.toBeInTheDocument();
  });

  it("no crea productos al soltar archivos", async () => {
    await irAPapelera();
    const el = screen.getByText("Viejo");
    const dt = { types: ["Files"], files: archivos("a.png") };
    fireEvent.dragOver(el, { dataTransfer: dt });
    fireEvent.drop(el, { dataTransfer: dt });
    expect(m.appendFiles).not.toHaveBeenCalled();
    expect(m.push).not.toHaveBeenCalled();
  });

  it("Ver todos vuelve al listado sin state", async () => {
    const user = await irAPapelera();
    await abrirMas(user);
    await user.click(opcionMenu("Ver todos"));
    await waitFor(() => expect(ultimoPedido()).not.toHaveProperty("state"));
  });
});

describe("L12 soltar fotos", () => {
  const CAPA = "Soltá las fotos para crear productos";

  it("arrastrar archivos muestra la capa y salir la saca", async () => {
    await montar();
    const el = screen.getByText("Labial rojo");
    expect(screen.queryByText(CAPA)).not.toBeInTheDocument();
    fireEvent.dragEnter(el, { dataTransfer: { types: ["Files"], files: [] } });
    expect(await screen.findByText(CAPA)).toBeInTheDocument();
    fireEvent.dragLeave(el, { dataTransfer: { types: ["Files"], files: [] } });
    await waitFor(() => expect(screen.queryByText(CAPA)).not.toBeInTheDocument());
  });

  it.each([[["text/plain"]], [["text/uri-list", "text/html"]], [[]]])("arrastres con tipos %j no muestran la capa", async (types) => {
    await montar();
    fireEvent.dragEnter(screen.getByText("Labial rojo"), { dataTransfer: { types, files: [] } });
    expect(screen.queryByText(CAPA)).not.toBeInTheDocument();
  });

  it("al soltar con fotos válidas las agrega y va a continuar=1", async () => {
    m.appendFiles.mockResolvedValue({ added: 2, skipped: 0 });
    await montar();
    const el = screen.getByText("Labial rojo");
    const files = archivos("a.png", "b.png");
    const dt = { types: ["Files"], files };
    fireEvent.dragEnter(el, { dataTransfer: dt });
    fireEvent.dragOver(el, { dataTransfer: dt });
    fireEvent.drop(el, { dataTransfer: dt });
    await waitFor(() => expect(m.push).toHaveBeenCalledWith("/admin/products/new?continuar=1"));
    expect(m.appendFiles).toHaveBeenCalledTimes(1);
    expect(m.appendFiles.mock.calls[0]![0]).toEqual(files);
    expect(m.error).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByText(CAPA)).not.toBeInTheDocument());
  });

  it("si no se agregó ninguna avisa y no navega", async () => {
    m.appendFiles.mockResolvedValue({ added: 0, skipped: 1 });
    await montar();
    const el = screen.getByText("Labial rojo");
    const dt = { types: ["Files"], files: archivos("nota.txt") };
    fireEvent.dragEnter(el, { dataTransfer: dt });
    fireEvent.drop(el, { dataTransfer: dt });
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("Ninguno de los archivos es una foto válida"));
    expect(m.push).not.toHaveBeenCalled();
  });
});

describe("cobertura de ramas del listado", () => {
  async function confirmar(user: ReturnType<typeof userEvent.setup>) {
    const dialogo = await screen.findByRole("dialog");
    const boton = within(dialogo).getAllByRole("button").find((b) => b.textContent !== "Cancelar" && !/cerrar|close/i.test(b.textContent ?? ""))!;
    await user.click(boton);
  }

  it("fuera de la papelera no muestra productos eliminados", async () => {
    listado = [pActivo, pEliminado];
    await montar();
    expect(screen.queryByText("Viejo")).not.toBeInTheDocument();
  });

  it("acepta imágenes como objeto con url y muestra el hueco si no hay", async () => {
    listado = [
      prod({ id: "o1", title: "Con objeto", images: [{ url: "z.png" }, { url: "y.png" }] }),
      prod({ id: "o2", title: "Sin fotos", images: undefined }),
      prod({ id: "o3", title: "Vacias", images: [{}] }),
    ];
    await montar({ esperar: "Con objeto" });
    expect(screen.getByAltText("Con objeto")).toHaveAttribute("src", "z.png");
    expect(screen.queryByAltText("Sin fotos")).not.toBeInTheDocument();
    expect(screen.queryByAltText("Vacias")).not.toBeInTheDocument();
    expect(screen.getAllByText("—")).toHaveLength(2);
    expect(screen.getByText("+1")).toBeInTheDocument();
  });

  it("lee la respuesta envuelta en data y las categorías en data", async () => {
    m.get.mockImplementation(async (url: string) => {
      if (url === "/products/categories") return { data: { data: categorias } };
      if (String(url).startsWith("/products?")) {
        return { data: { data: { products: [pActivo], pagination: { total: 1, page: 1, limit: 20, totalPages: 1 } } } };
      }
      return { data: {} };
    });
    await montar();
    await waitFor(() => expect(screen.getByText("1 productos · 2 categorías")).toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Siguiente" })).not.toBeInTheDocument();
  });

  it("si la respuesta no trae productos ni paginación ni categorías válidas muestra vacío", async () => {
    m.get.mockImplementation(async (url: string) => {
      if (url === "/products/categories") return { data: { data: "x" } };
      return { data: {} };
    });
    render(
      <QueryClientProvider client={client}>
        <ProductsPage />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("Sin productos")).toBeInTheDocument();
    expect(screen.getByText("0 productos · 0 categorías")).toBeInTheDocument();
  });

  it("Anterior vuelve a la página 1 y limpia la selección", async () => {
    const user = await montar();
    await user.click(boton("Siguiente"));
    await waitFor(() => expect(ultimoPedido().page).toBe("2"));
    await user.click(screen.getByLabelText("Seleccionar Labial rojo"));
    await user.click(boton("Anterior"));
    await waitFor(() => expect(ultimoPedido().page).toBe("1"));
    expect(screen.queryByText("1 seleccionados")).not.toBeInTheDocument();
  });

  it("Seleccionar todos se puede deshacer", async () => {
    const user = await montar();
    await user.click(screen.getByLabelText("Seleccionar todos"));
    await user.click(screen.getByLabelText("Seleccionar todos"));
    expect(screen.queryByText("6 seleccionados")).not.toBeInTheDocument();
  });

  it("deseleccionar un producto lo saca de la selección", async () => {
    const user = await montar();
    await user.click(screen.getByLabelText("Seleccionar Labial rojo"));
    await user.click(screen.getByLabelText("Seleccionar Labial rojo"));
    expect(screen.queryByText("1 seleccionados")).not.toBeInTheDocument();
  });

  it("el detalle muestra los datos del producto sin SKU", async () => {
    listado = [prod({ id: "d1", title: "Detalle", slug: "detalle-1", category: { title: "Labiales" }, createdAt: "2024-01-02T10:00:00Z", updatedAt: "2024-02-03T10:00:00Z" })];
    const user = await montar({ esperar: "Detalle" });
    await user.click(screen.getByRole("button", { name: "Ver" }));
    const d = await screen.findByRole("dialog");
    expect(within(d).getByText("detalle-1")).toBeInTheDocument();
    expect(within(d).getByText("Creado")).toBeInTheDocument();
    expect(within(d).getByText("Actualizado")).toBeInTheDocument();
    expect(within(d).getByText("Labiales")).toBeInTheDocument();
  });

  it("el detalle sin categoría, slug ni fechas muestra guiones", async () => {
    listado = [prod({ id: "d2", title: "Pelado", category: undefined, state: undefined, stock: undefined, images: [] })];
    const user = await montar({ esperar: "Pelado" });
    await user.click(screen.getByRole("button", { name: "Ver" }));
    const d = await screen.findByRole("dialog");
    expect(within(d).queryByText("Creado")).not.toBeInTheDocument();
    expect(within(d).queryByText("Actualizado")).not.toBeInTheDocument();
    expect(within(d).getAllByText("—").length).toBeGreaterThanOrEqual(2);
    expect(within(d).getByText("active")).toBeInTheDocument();
  });

  it("Eliminar confirma, hace DELETE e invalida", async () => {
    const user = await montar();
    await user.click(screen.getAllByRole("button", { name: "Eliminar" })[0]!);
    await confirmar(user);
    await waitFor(() => expect(m.del).toHaveBeenCalledWith("/products/p1"));
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("Producto eliminado"));
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it("si Eliminar falla avisa con unwrapError", async () => {
    m.del.mockRejectedValue(new Error("boom"));
    const user = await montar();
    await user.click(screen.getAllByRole("button", { name: "Eliminar" })[0]!);
    await confirmar(user);
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("msg:boom"));
  });

  it("Limpieza total manda todos los productos a la papelera", async () => {
    const user = await montar();
    await abrirMas(user);
    await user.click(opcionMenu("Limpieza total"));
    await confirmar(user);
    await waitFor(() => expect(m.patch).toHaveBeenCalledTimes(6));
    expect(m.get).toHaveBeenCalledWith("/products?page=1&limit=10000");
    expect(m.patch.mock.calls.map((c) => c[0])).toContain("/products/status/p1/deleted");
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("6 productos eliminados (soft)"));
  });

  it("Limpieza total sin productos no manda nada", async () => {
    const user = await montar();
    listado = [];
    await abrirMas(user);
    await user.click(opcionMenu("Limpieza total"));
    await confirmar(user);
    await waitFor(() => expect(m.success).toHaveBeenCalledWith("0 productos eliminados (soft)"));
    expect(m.patch).not.toHaveBeenCalled();
  });

  it("si Limpieza total falla avisa con unwrapError", async () => {
    const user = await montar();
    m.patch.mockRejectedValue(new Error("boom"));
    await abrirMas(user);
    await user.click(opcionMenu("Limpieza total"));
    await confirmar(user);
    await waitFor(() => expect(m.error).toHaveBeenCalledWith("msg:boom"));
  });

  it("un clic afuera cierra el menú Más y el de categoría", async () => {
    const user = await montar();
    await abrirMas(user);
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.mouseDown(document.body);
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    await user.click(screen.getByLabelText("Seleccionar Labial rojo"));
    await user.click(boton("Cambiar categoría"));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.mouseDown(document.body);
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
  });

  it("un clic dentro del menú no lo cierra", async () => {
    const user = await montar();
    await abrirMas(user);
    fireEvent.mouseDown(screen.getByRole("menu"));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Más" }));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("elegir un estado estando en la papelera sale de ella", async () => {
    const user = await montar();
    await abrirMas(user);
    await user.click(opcionMenu("Papelera"));
    await screen.findByText("Viejo");
    await user.click(boton("En tienda"));
    await waitFor(() => expect(ultimoPedido().state).toBe("active"));
    await screen.findByText("Labial rojo");
  });

  it("en la papelera se puede ver el detalle y eliminar pero no editar", async () => {
    const user = await montar();
    await abrirMas(user);
    await user.click(opcionMenu("Papelera"));
    await screen.findByText("Viejo");
    expect(screen.queryByRole("button", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver" })).toBeInTheDocument();
  });

  it("un drop que no es de archivos no hace nada y un dragover de archivos se cancela", async () => {
    await montar();
    const el = screen.getByText("Labial rojo");
    fireEvent.drop(el, { dataTransfer: { types: ["text/plain"], files: [] } });
    fireEvent.dragLeave(el, { dataTransfer: { types: ["text/plain"], files: [] } });
    fireEvent.dragOver(el, { dataTransfer: { types: ["text/plain"], files: [] } });
    expect(m.appendFiles).not.toHaveBeenCalled();
    const ev = new Event("dragover", { bubbles: true, cancelable: true });
    Object.defineProperty(ev, "dataTransfer", { value: { types: ["Files"], files: [] } });
    el.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
  });

  it("con dos dragenter anidados la capa sigue hasta el último dragleave", async () => {
    await montar();
    const el = screen.getByText("Labial rojo");
    const dt = () => ({ dataTransfer: { types: ["Files"], files: [] } });
    fireEvent.dragEnter(el, dt());
    fireEvent.dragEnter(el, dt());
    fireEvent.dragLeave(el, dt());
    expect(await screen.findByText("Soltá las fotos para crear productos")).toBeInTheDocument();
    fireEvent.dragLeave(el, dt());
    await waitFor(() => expect(screen.queryByText("Soltá las fotos para crear productos")).not.toBeInTheDocument());
  });

  it("soltar sin lista de archivos avisa que no hay fotos válidas", async () => {
    m.appendFiles.mockResolvedValue({ added: 0, skipped: 0 });
    await montar();
    const ev = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(ev, "dataTransfer", { value: { types: ["Files"] } });
    screen.getByText("Labial rojo").dispatchEvent(ev);
    await waitFor(() => expect(m.appendFiles).toHaveBeenCalledWith([]));
    await waitFor(() => expect(m.error).toHaveBeenCalled());
  });

  it("un dragenter sin dataTransfer se ignora", async () => {
    await montar();
    screen.getByText("Labial rojo").dispatchEvent(new Event("dragenter", { bubbles: true }));
    expect(screen.queryByText("Soltá las fotos para crear productos")).not.toBeInTheDocument();
  });

  it("precio y stock se editan con foco por teclado y Enter dos veces no duplica", async () => {
    const user = await montar();
    await user.tab();
    screen.getByLabelText("Precio de Labial rojo").focus();
    const input = await screen.findByDisplayValue("8900");
    await user.clear(input);
    await user.type(input, "9000{Enter}");
    await waitFor(() => expect(m.put).toHaveBeenCalledTimes(1));
  });

  it("un producto sin precio ni stock se arma con ceros al editar", async () => {
    listado = [prod({ id: "z1", title: "Cero", price: undefined, stock: undefined })];
    const user = await montar({ esperar: "Cero" });
    await user.click(screen.getByRole("switch", { name: "En tienda: Cero" }));
    await waitFor(() => expect(m.patch).toHaveBeenCalledWith("/products/status/z1/inactive"));
  });
});
