import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AxiosError } from "axios";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import { DEFAULT_STORE, type DeliveryOption, type Store, type StoreSection } from "@/lib/shop/store-config";
import TiendaPage from "./page";

const push = vi.fn();
vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/tienda",
  useRouter: () => ({ replace: vi.fn(), push }),
}));

let ancho = false;

beforeEach(() => {
  ancho = false;
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: (query: string) => ({
      matches: ancho,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
      onchange: null,
    }),
  });
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  push.mockReset();
});

type User = ReturnType<typeof userEvent.setup>;

const retiro: DeliveryOption = {
  id: "d1",
  name: "Retiro en Candelaria",
  detail: "Coordinamos el horario",
  kind: "pickup",
  pricing: "free",
  price: null,
  free_from: null,
  active: true,
};
const envio: DeliveryOption = {
  id: "d2",
  name: "Envío en la zona",
  detail: null,
  kind: "shipping",
  pricing: "fixed",
  price: 1200,
  free_from: 20000,
  active: true,
};
const seccion = (id: string, type: "text" | "categories", title: string): StoreSection =>
  type === "text"
    ? { id, type, hidden: false, data: { title, body: "", cta_label: "", cta_href: "" } }
    : { id, type, hidden: false, data: { title } };

const manual = (ids: string[]): StoreSection => ({
  id: "sp",
  type: "products",
  hidden: false,
  data: { title: "Elegidos", mode: "manual", count: 4, product_ids: ids },
});

function guardada(extra: Partial<Store> = {}): Store {
  return {
    ...DEFAULT_STORE,
    announcement: { enabled: true, text: "Retiro gratis", link: null },
    sections: [seccion("s1", "text", "Bienvenida"), seccion("s2", "categories", "Categorías")],
    delivery_options: [retiro, envio],
    ...extra,
  };
}

type Prod = { id: string; title: string; price: number };
const CATALOGO: Prod[] = [
  { id: "cmprod0001", title: "Labial Rojo", price: 1000 },
  { id: "cmprod0002", title: "Base Mate", price: 2000 },
  { id: "cmprod0003", title: "Gloss Cristal", price: 1500 },
];

function montar(
  store: Store = guardada(),
  opciones: { catalogo?: Prod[]; seleccion?: Prod[] | Error } = {},
) {
  const catalogo = opciones.catalogo ?? CATALOGO;
  const get = vi.spyOn(api, "get").mockImplementation(async (url: string, cfg?: unknown) => {
    if (url === "/store/admin") return { data: { store } };
    if (url.startsWith("/products/public/selection")) {
      if (opciones.seleccion instanceof Error) throw opciones.seleccion;
      const pedidos = String((cfg as { params: { ids: string } }).params.ids).split(",");
      const lista = opciones.seleccion ?? catalogo;
      return { data: { products: lista.filter((p) => pedidos.includes(p.id)) } };
    }
    if (url.startsWith("/products?")) {
      const t = new URL(url, "http://x").searchParams.get("title")?.toLowerCase();
      const lista = t ? catalogo.filter((p) => p.title.toLowerCase().includes(t)) : catalogo;
      return { data: { ok: true, products: lista.map((p) => ({ ...p, price: String(p.price), stock: 5, images: [], state: "active" })) } };
    }
    throw new Error(`GET inesperado ${url}`);
  });
  const put = vi
    .spyOn(api, "put")
    .mockImplementation(async (_u, body) => ({ data: { store: (body as { store: Store }).store } }));
  const post = vi.spyOn(api, "post").mockResolvedValue({ data: { success: true, url: "https://cdn/x.png" } });
  renderConProviders(<TiendaPage />);
  return { get, put, post, user: userEvent.setup() };
}

function errorApi(details: { path: string; message: string }[]) {
  return new AxiosError("x", "ERR_BAD_REQUEST", undefined, undefined, {
    status: 400,
    statusText: "Bad Request",
    headers: {},
    config: {} as never,
    data: { ok: false, error: "invalid_store", message: "Revisá los datos de la tienda", details },
  });
}

const pestana = (nombre: string) => screen.getByRole("tab", { name: new RegExp(`^${nombre}`) });
const guardar = () => screen.getByRole("button", { name: /^(Guardar cambios|Guardando…)$/ });
const enviado = (put: { mock: { calls: unknown[][] } }, n = 0) =>
  (put.mock.calls[n]![1] as { store: Store }).store;

async function irA(user: User, tab: string) {
  await screen.findByRole("tab", { name: new RegExp(`^${tab}`) });
  await user.click(pestana(tab));
}

async function nuevaEntrega(user: User, nombre: string) {
  await user.click(screen.getByRole("button", { name: "Agregar opción" }));
  const d = within(await screen.findByRole("dialog"));
  await user.type(d.getByRole("textbox", { name: /^Nombre/ }), nombre);
  return d;
}

async function confirmar(user: User, boton: string) {
  const d = within(await screen.findByRole("dialog"));
  await user.click(d.getByRole("button", { name: boton }));
}

function vistaPrevia() {
  const marco = screen.getByTitle("Vista previa de la tienda") as HTMLIFrameElement;
  const win = marco.contentWindow!;
  const enviar = vi.spyOn(win, "postMessage").mockImplementation(() => {});
  const avisar = (origin: string = window.location.origin) =>
    act(() => {
      window.dispatchEvent(
        new MessageEvent("message", { data: { type: "cinnamon:vista-previa-lista" }, origin, source: win }),
      );
    });
  return { enviar, avisar };
}

describe("Carga", () => {
  it("pide la configuración completa y muestra pestañas y todo guardado", async () => {
    const { get } = montar();
    expect(await screen.findByRole("tab", { name: "Apariencia" })).toBeInTheDocument();
    expect(get).toHaveBeenCalledWith("/store/admin");
    expect(pestana("Inicio")).toBeInTheDocument();
    expect(pestana("Entregas")).toBeInTheDocument();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(guardar()).toBeDisabled();
    expect(screen.getByRole("button", { name: "Descartar" })).toBeDisabled();
  });

  it("muestra cargando mientras llega la configuración", async () => {
    vi.spyOn(api, "get").mockReturnValue(new Promise(() => {}));
    renderConProviders(<TiendaPage />);
    expect(await screen.findByText("Cargando…")).toBeInTheDocument();
  });

  it("si falla la carga ofrece reintentar", async () => {
    const get = vi.spyOn(api, "get").mockRejectedValue(new Error("caída"));
    renderConProviders(<TiendaPage />);
    const reintentar = await screen.findByRole("button", { name: "Reintentar" });
    get.mockResolvedValue({ data: { store: guardada() } });
    await userEvent.setup().click(reintentar);
    expect(await screen.findByRole("tab", { name: "Apariencia" })).toBeInTheDocument();
  });

  it("una respuesta que no es una tienda cuenta como error de carga", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: { store: null } });
    renderConProviders(<TiendaPage />);
    expect(await screen.findByRole("button", { name: "Reintentar" })).toBeInTheDocument();
  });

  it("si falla una recarga con datos ya cargados, el editor y el borrador siguen", async () => {
    const { get, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    get.mockRejectedValue(new Error("caída"));
    fireEvent(window, new Event("visibilitychange"));
    await waitFor(() => expect(get.mock.calls.filter((c) => c[0] === "/store/admin").length).toBeGreaterThan(1));
    expect(screen.queryByRole("button", { name: "Reintentar" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Dorado/ })).toBeChecked();
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
  });

  it("sin cambios, datos nuevos del servidor se toman y sigue todo guardado", async () => {
    const { get } = montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    get.mockResolvedValue({ data: { store: guardada({ palette: "bordo" }) } });
    fireEvent(window, new Event("visibilitychange"));
    await waitFor(() => expect(screen.getByRole("radio", { name: /Bordó/ })).toBeChecked());
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("con cambios, datos nuevos del servidor no pisan el borrador", async () => {
    const { get, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    const antes = get.mock.calls.length;
    get.mockResolvedValue({ data: { store: guardada({ palette: "bordo" }) } });
    fireEvent(window, new Event("visibilitychange"));
    await waitFor(() => expect(get.mock.calls.length).toBeGreaterThan(antes));
    expect(screen.getByRole("radio", { name: /Dorado/ })).toBeChecked();
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
  });
});

describe("Entregas y dinero", () => {
  it.each([
    ["1.500", 1500],
    ["1500", 1500],
    ["1.234,50", 1234.5],
    ["10.000", 10000],
  ])("el precio fijo %s se guarda como %d", async (texto, numero) => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Express");
    await user.click(d.getByRole("radio", { name: "Precio fijo" }));
    await user.type(d.getByRole("textbox", { name: /^Precio fijo/ }), texto);
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    const lista = enviado(put).delivery_options;
    expect(lista).toHaveLength(3);
    expect(lista[2]).toMatchObject({
      id: expect.any(String),
      name: "Express",
      detail: null,
      kind: "shipping",
      pricing: "fixed",
      price: numero,
      free_from: null,
      active: true,
    });
  });

  it.each([
    ["vacío", "", /Ingresá el precio fijo/],
    ["cero", "0", /mayor que 0/],
    ["texto", "abc", /importe válido/],
  ])("rechaza precio fijo %s y no agrega la opción", async (_n, texto, mensaje) => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Express");
    await user.click(d.getByRole("radio", { name: "Precio fijo" }));
    if (texto) await user.type(d.getByRole("textbox", { name: /^Precio fijo/ }), texto);
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    expect(await d.findByText(mensaje)).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
  });

  it.each([
    ["0", /mayor que 0/],
    ["abc", /importe válido/],
  ])("Gratis desde %s no se acepta", async (texto, mensaje) => {
    const { user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Express");
    await user.click(d.getByRole("radio", { name: "Precio fijo" }));
    await user.type(d.getByRole("textbox", { name: /^Precio fijo/ }), "1500");
    await user.type(d.getByRole("textbox", { name: /^Gratis desde/ }), texto);
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    expect(await d.findByText(mensaje)).toBeInTheDocument();
  });

  it("guarda Gratis desde como número y el detalle recortado", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Express");
    await user.type(d.getByRole("textbox", { name: /^Detalle/ }), "  Llega en 2 días ");
    await user.click(d.getByRole("radio", { name: "Precio fijo" }));
    await user.type(d.getByRole("textbox", { name: /^Precio fijo/ }), "1.500");
    await user.type(d.getByRole("textbox", { name: /^Gratis desde/ }), "30.000");
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options[2]).toMatchObject({
      price: 1500,
      free_from: 30000,
      detail: "Llega en 2 días",
    });
  });

  it("el nombre es obligatorio", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Agregar opción" }));
    const d = within(await screen.findByRole("dialog"));
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    expect(await d.findByText("Este campo es obligatorio.")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
  });

  it("cambiar el tipo a retiro se guarda como pickup", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Local");
    await user.click(d.getByRole("radio", { name: "Retiro" }));
    await user.click(d.getByRole("button", { name: "Agregar opción" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options[2]).toMatchObject({ kind: "pickup", pricing: "arrange", price: null });
  });

  it.each([
    ["Gratis", "free"],
    ["A coordinar", "arrange"],
  ])("al cambiar a %s se descartan el precio y Gratis desde", async (etiqueta, pricing) => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Editar Envío en la zona" }));
    const d = within(await screen.findByRole("dialog"));
    expect(d.getByRole("textbox", { name: /^Precio fijo/ })).toHaveValue("1200");
    expect(d.getByRole("textbox", { name: /^Gratis desde/ })).toHaveValue("20000");
    await user.click(d.getByRole("radio", { name: etiqueta }));
    await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options[1]).toMatchObject({ id: "d2", pricing, price: null, free_from: null });
  });

  it("editar conserva el id y cambia solo lo tocado", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Editar Envío en la zona" }));
    const d = within(await screen.findByRole("dialog"));
    const precio = d.getByRole("textbox", { name: /^Precio fijo/ });
    await user.clear(precio);
    await user.type(precio, "1.350,50");
    await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options[1]).toMatchObject({ id: "d2", price: 1350.5, free_from: 20000 });
  });

  it("la lista muestra el precio de cada opción", async () => {
    const { user } = montar();
    await irA(user, "Entregas");
    expect(screen.getByText(/Retiro · Gratis/)).toBeInTheDocument();
    expect(screen.getByText(/1\.200.*gratis desde.*20\.000/)).toBeInTheDocument();
  });

  it("desactivar una opción la manda con active false", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("switch", { name: "Desactivar Retiro en Candelaria" }));
    expect(screen.getByText("Inactiva")).toBeInTheDocument();
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    const lista = enviado(put).delivery_options;
    expect(lista[0]).toMatchObject({ id: "d1", active: false });
    expect(lista[1]).toMatchObject({ id: "d2", active: true });
  });

  it("bajar y subir una opción cambia el orden", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Bajar Retiro en Candelaria" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options.map((o) => o.id)).toEqual(["d2", "d1"]);
    await user.click(screen.getByRole("button", { name: "Subir Retiro en Candelaria" }));
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
  });

  it("borrar pide confirmación y cancelar no cambia nada", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Borrar Envío en la zona" }));
    await confirmar(user, "Cancelar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Envío en la zona")).toBeInTheDocument();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Borrar Envío en la zona" }));
    await confirmar(user, "Borrar");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).delivery_options.map((o) => o.id)).toEqual(["d1"]);
  });

  it("sin entregas aclara que la tienda muestra Entrega a coordinar y deja crear la primera", async () => {
    const { user } = montar(guardada({ delivery_options: [] }));
    await irA(user, "Entregas");
    expect(screen.getByText(/Entrega a coordinar/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Crear la primera opción" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("con 10 opciones no deja agregar más", async () => {
    const diez = Array.from({ length: 10 }, (_, i) => ({ ...retiro, id: `d${i}`, name: `Opción ${i}` }));
    const { user } = montar(guardada({ delivery_options: diez }));
    await irA(user, "Entregas");
    expect(screen.getByRole("button", { name: "Agregar opción" })).toBeDisabled();
  });

  it("cancelar el formulario no agrega nada", async () => {
    const { user } = montar();
    await irA(user, "Entregas");
    const d = await nuevaEntrega(user, "Descartada");
    await user.click(d.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });
});

describe("Tienda visible", () => {
  it("apagarla pide confirmación; cancelar no guarda y conserva el borrador", async () => {
    const { put, user } = montar();
    const sw = await screen.findByRole("switch", { name: "Tienda visible" });
    expect(sw).toBeChecked();
    await user.click(sw);
    await user.click(guardar());
    const d = within(await screen.findByRole("dialog"));
    expect(d.getByText("¿Apagar la tienda?")).toBeInTheDocument();
    await user.click(d.getByRole("button", { name: "Cancelar" }));
    expect(put).not.toHaveBeenCalled();
    expect(screen.getByRole("switch", { name: "Tienda visible" })).not.toBeChecked();
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
  });

  it("confirmar apagar guarda visible false", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("switch", { name: "Tienda visible" }));
    await user.click(guardar());
    await confirmar(user, "Apagar la tienda");
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(enviado(put).visible).toBe(false);
  });

  it("prenderla guarda sin pedir confirmación", async () => {
    const { put, user } = montar(guardada({ visible: false }));
    await user.click(await screen.findByRole("switch", { name: "Tienda visible" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(enviado(put).visible).toBe(true);
  });

  it.each([
    [true, "Las visitantes pueden ver la tienda y comprar."],
    [false, "Las visitantes ven un cartel y no pueden comprar. El admin sigue funcionando."],
  ])("la ayuda acompaña al interruptor (visible %s)", async (visible, ayuda) => {
    montar(guardada({ visible }));
    expect(await screen.findByText(ayuda)).toBeInTheDocument();
  });

  it.each(["Apariencia", "Inicio", "Entregas"])("con la tienda apagada avisa en %s", async (tab) => {
    const { user } = montar(guardada({ visible: false }));
    await irA(user, tab);
    expect(screen.getByText("La tienda está apagada")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir al interruptor" })).toBeInTheDocument();
  });

  it("Ir al interruptor vuelve a Apariencia", async () => {
    const { user } = montar(guardada({ visible: false }));
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Ir al interruptor" }));
    expect(pestana("Apariencia")).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("switch", { name: "Tienda visible" })).toBeInTheDocument();
  });

  it("encendida no muestra el aviso; apagarla en el borrador tampoco hasta guardar", async () => {
    const { user } = montar();
    await user.click(await screen.findByRole("switch", { name: "Tienda visible" }));
    expect(screen.queryByText("La tienda está apagada")).not.toBeInTheDocument();
  });
});

describe("Borrador", () => {
  it("guardar manda todo en un solo PUT /store", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Bordó/ }));
    await user.click(pestana("Inicio"));
    await user.click(screen.getByRole("button", { name: "Ocultar Texto 1" }));
    await user.click(pestana("Entregas"));
    await user.click(screen.getByRole("switch", { name: "Desactivar Retiro en Candelaria" }));
    expect(put).not.toHaveBeenCalled();
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put.mock.calls[0]![0]).toBe("/store");
    const store = enviado(put);
    expect(store.palette).toBe("bordo");
    expect(store.sections[0]).toMatchObject({ id: "s1", hidden: true });
    expect(store.delivery_options[0]).toMatchObject({ id: "d1", active: false });
    expect(await screen.findByText("Todo guardado")).toBeInTheDocument();
  });

  it("guarda el anuncio con su enlace", async () => {
    const { put, user } = montar();
    const enlace = await screen.findByRole("textbox", { name: /^Enlace/ });
    await user.type(enlace, "/categoria");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).announcement).toEqual({ enabled: true, text: "Retiro gratis", link: "/categoria" });
  });

  it("descartar vuelve a lo guardado sin llamar a la API", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Descartar" }));
    expect(screen.getByRole("radio", { name: /Rosa/ })).toBeChecked();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(guardar()).toBeDisabled();
    expect(put).not.toHaveBeenCalled();
  });

  it("volver al valor guardado deja todo guardado", async () => {
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    await user.click(screen.getByRole("radio", { name: /Rosa/ }));
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("con cambios avisa al cerrar o recargar y sin cambios no", async () => {
    const { user } = montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    const limpio = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(limpio);
    expect(limpio.defaultPrevented).toBe(false);
    await user.click(screen.getByRole("radio", { name: /Dorado/ }));
    const sucio = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(sucio);
    expect(sucio.defaultPrevented).toBe(true);
  });

  it("un enlace del menú con cambios pide confirmación; seguir editando no navega", async () => {
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    await user.click(screen.getByRole("link", { name: "Dashboard" }));
    const d = within(await screen.findByRole("dialog"));
    expect(d.getByText("¿Salir sin guardar?")).toBeInTheDocument();
    await user.click(d.getByRole("button", { name: "Seguir editando" }));
    expect(push).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: /Dorado/ })).toBeChecked();
  });

  it("salir sin guardar navega al enlace pedido", async () => {
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    await user.click(screen.getByRole("link", { name: "Dashboard" }));
    await confirmar(user, "Salir sin guardar");
    expect(push).toHaveBeenCalledWith("/admin");
  });

  it("sin cambios los enlaces del menú no preguntan", async () => {
    const { user } = montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    const link = screen.getByRole("link", { name: "Dashboard" });
    link.addEventListener("click", (e) => e.preventDefault());
    await user.click(link);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("el error invalid_store se muestra en su campo y abre su pestaña", async () => {
    const { put, user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("switch", { name: "Desactivar Retiro en Candelaria" }));
    put.mockRejectedValue(errorApi([{ path: "announcement.text", message: "Texto demasiado largo" }]));
    await user.click(guardar());
    expect(await screen.findByText("Texto demasiado largo")).toBeInTheDocument();
    expect(pestana("Apariencia")).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
  });

  it("el error de una sección aparece en su fila y en su formulario", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockRejectedValue(errorApi([{ path: "sections.0.data.title", message: "Título repetido" }]));
    await user.click(guardar());
    const fila = (await screen.findByText("Título repetido")).closest("li") as HTMLElement;
    expect(pestana("Inicio")).toHaveAttribute("aria-selected", "true");
    await user.click(within(fila).getByRole("button", { name: "Editar Texto 1" }));
    const d = within(await screen.findByRole("dialog"));
    expect(await d.findByText("Título repetido")).toBeInTheDocument();
  });

  it("el error de una entrega abre Entregas y marca la fila", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockRejectedValue(errorApi([{ path: "delivery_options.1.price", message: "Precio inválido" }]));
    await user.click(guardar());
    expect(await screen.findByText("Precio inválido")).toBeInTheDocument();
    expect(pestana("Entregas")).toHaveAttribute("aria-selected", "true");
  });

  it("un error de la API sin detalles se avisa y conserva el borrador", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockRejectedValue(new Error("sin red"));
    await user.click(guardar());
    expect(await screen.findByText("sin red")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Dorado/ })).toBeChecked();
    expect(guardar()).toBeEnabled();
  });

  it("una respuesta inválida del PUT cuenta como error", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockResolvedValue({ data: { store: null } });
    await user.click(guardar());
    await waitFor(() => expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument());
    expect(guardar()).toBeEnabled();
  });

  it("no guarda si no valida: anuncio prendido sin texto", async () => {
    const { put, user } = montar();
    const texto = await screen.findByRole("textbox", { name: /^Texto/ });
    await user.clear(texto);
    await user.click(guardar());
    expect(put).not.toHaveBeenCalled();
    expect(await screen.findByText("Este campo es obligatorio.")).toBeInTheDocument();
  });

  it("una validación fallida en otra pestaña la abre y la marca", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    const titulo = screen.getByRole("textbox", { name: /^Título, primera parte/ });
    await user.clear(titulo);
    await irA(user, "Entregas");
    await user.click(guardar());
    expect(put).not.toHaveBeenCalled();
    expect(pestana("Inicio")).toHaveAttribute("aria-selected", "true");
    expect(within(pestana("Inicio")).getByRole("img", { name: "con errores" })).toBeInTheDocument();
  });

  it("el contador del anuncio cuenta sobre 140", async () => {
    montar(guardada({ announcement: { enabled: true, text: "Hola", link: null } }));
    expect(await screen.findByText("4/140")).toBeInTheDocument();
  });

  it("lo que se escribe mientras se guarda no se pierde y queda sin guardar", async () => {
    const { put, user } = montar();
    let terminar: () => void = () => {};
    put.mockImplementation(
      (_u, body) =>
        new Promise((resolve) => {
          terminar = () => resolve({ data: { store: (body as { store: Store }).store } });
        }),
    );
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(guardar()).toBeDisabled();
    const texto = screen.getByRole("textbox", { name: /^Texto/ });
    await user.type(texto, " extra");
    await act(async () => terminar());
    await waitFor(() => expect(guardar()).toHaveTextContent("Guardar cambios"));
    expect(screen.getByRole("textbox", { name: /^Texto/ })).toHaveValue("Retiro gratis extra");
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
    expect(guardar()).toBeEnabled();
  });
});

describe("Banner del inicio", () => {
  it("edita los textos y los manda en el PUT", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    const titulo = screen.getByRole("textbox", { name: /^Título, primera parte/ });
    await user.clear(titulo);
    await user.type(titulo, "Nuevo título");
    await user.type(screen.getByRole("textbox", { name: /^Texto chico/ }), " X");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner).toMatchObject({
      title_main: "Nuevo título",
      eyebrow: `${DEFAULT_STORE.banner.eyebrow} X`,
    });
  });

  it("se puede quitar del inicio conservando los textos", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    const mostrar = screen.getByRole("switch", { name: "Mostrar el banner" });
    expect(mostrar).toHaveAttribute("aria-checked", "true");
    await user.click(mostrar);
    expect(screen.getByRole("textbox", { name: /^Título, primera parte/ })).toHaveValue(DEFAULT_STORE.banner.title_main);
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner).toEqual({ ...DEFAULT_STORE.banner, enabled: false });
  });

  it("apagado se guarda aunque el título esté vacío, prendido no", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    await user.clear(screen.getByRole("textbox", { name: /^Título, primera parte/ }));
    await user.click(guardar());
    expect(put).not.toHaveBeenCalled();
    await user.click(screen.getByRole("switch", { name: "Mostrar el banner" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner).toMatchObject({ enabled: false, title_main: "" });
  });

  it("un botón con texto y sin enlace no valida", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    const enlace = screen.getByRole("textbox", { name: /^Enlace del botón/ });
    await user.clear(enlace);
    await user.click(guardar());
    expect(put).not.toHaveBeenCalled();
    expect(await screen.findByText("Si el botón tiene texto, necesita un enlace.")).toBeInTheDocument();
  });

  it("rechaza un enlace javascript:", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    const enlace = screen.getByRole("textbox", { name: /^Enlace del botón/ });
    await user.clear(enlace);
    await user.type(enlace, "javascript:alert(1)");
    await user.click(guardar());
    expect(put).not.toHaveBeenCalled();
    expect(await screen.findByText("Usá una ruta que empiece con / o un enlace https://")).toBeInTheDocument();
  });
});

describe("Bloques del inicio", () => {
  async function irAInicio(store?: Store, opciones?: Parameters<typeof montar>[1]) {
    const m = montar(store, opciones);
    await irA(m.user, "Inicio");
    return m;
  }

  async function agregar(user: User, tipo: string, primera = true) {
    await user.click(
      screen.getByRole("button", { name: primera ? "Agregar la primera sección" : /^Agregar sección/ }),
    );
    const picker = within(await screen.findByRole("dialog"));
    await user.click(picker.getByRole("button", { name: new RegExp(`^${tipo}`) }));
    return within(await screen.findByRole("dialog"));
  }

  it("vacío invita a agregar la primera sección", async () => {
    await irAInicio(guardada({ sections: [] }));
    expect(screen.getByText("Tu inicio no tiene secciones")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Agregar la primera sección" })).toBeInTheDocument();
  });

  it.each(["Texto", "Imagen con texto", "Beneficios", "Grilla de imágenes", "Productos", "Categorías"])(
    "el selector ofrece el tipo %s",
    async (nombre) => {
      const { user } = await irAInicio(guardada({ sections: [] }));
      await user.click(screen.getByRole("button", { name: "Agregar la primera sección" }));
      const picker = within(await screen.findByRole("dialog"));
      expect(picker.getByRole("button", { name: new RegExp(`^${nombre}`) })).toBeInTheDocument();
    },
  );

  it("agregar una sección de categorías la suma al borrador", async () => {
    const { put, user } = await irAInicio(guardada({ sections: [] }));
    const form = await agregar(user, "Categorías");
    await user.click(form.getByRole("button", { name: "Agregar sección" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    const secciones = enviado(put).sections;
    expect(secciones).toHaveLength(1);
    expect(secciones[0]).toMatchObject({ type: "categories", hidden: false, data: { title: "Categorías" } });
  });

  it("una sección de texto sin título no se agrega", async () => {
    const { put, user } = await irAInicio(guardada({ sections: [] }));
    const form = await agregar(user, "Texto");
    await user.click(form.getByRole("button", { name: "Agregar sección" }));
    expect(await form.findByText("Este campo es obligatorio.")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
  });

  it("cancelar el alta no agrega nada", async () => {
    const { user } = await irAInicio(guardada({ sections: [] }));
    const form = await agregar(user, "Texto");
    await user.click(form.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("subir, bajar y ocultar cambian el borrador", async () => {
    const { put, user } = await irAInicio();
    expect(screen.getByRole("button", { name: "Subir Texto 1" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Bajar Categorías 2" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Bajar Texto 1" }));
    await user.click(screen.getByRole("button", { name: "Ocultar Categorías 1" }));
    expect(screen.getByText("Oculta")).toBeInTheDocument();
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    const secciones = enviado(put).sections;
    expect(secciones.map((s) => s.id)).toEqual(["s2", "s1"]);
    expect(secciones[0]!.hidden).toBe(true);
    expect(secciones[1]!.hidden).toBe(false);
  });

  it("subir una sección la pasa adelante y mostrar la vuelve visible", async () => {
    const { put, user } = await irAInicio(guardada({ sections: [{ ...seccion("s1", "text", "A"), hidden: true }, seccion("s2", "categories", "B")] }));
    await user.click(screen.getByRole("button", { name: "Mostrar Texto 1" }));
    await user.click(screen.getByRole("button", { name: "Subir Categorías 2" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    const secciones = enviado(put).sections;
    expect(secciones.map((s) => s.id)).toEqual(["s2", "s1"]);
    expect(secciones[1]!.hidden).toBe(false);
  });

  it("arrastrar una fila sobre otra la reordena", async () => {
    const { put, user } = await irAInicio();
    const filas = screen.getAllByRole("listitem");
    fireEvent.dragStart(filas[0]!);
    fireEvent.dragOver(filas[1]!);
    fireEvent.drop(filas[1]!);
    fireEvent.dragEnd(filas[0]!);
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).sections.map((s) => s.id)).toEqual(["s2", "s1"]);
  });

  it("duplicar crea una copia con otro id justo después", async () => {
    const { put, user } = await irAInicio();
    await user.click(screen.getByRole("button", { name: "Duplicar Texto 1" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    const secciones = enviado(put).sections;
    expect(secciones).toHaveLength(3);
    expect(secciones[1]!.type).toBe("text");
    expect(secciones[1]!.id).not.toBe("s1");
    expect(secciones[1]!.data).toEqual(secciones[0]!.data);
  });

  it("borrar pide confirmación", async () => {
    const { put, user } = await irAInicio();
    await user.click(screen.getByRole("button", { name: "Borrar Texto 1" }));
    await confirmar(user, "Cancelar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Editar Texto 1" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Borrar Texto 1" }));
    await confirmar(user, "Borrar");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).sections.map((s) => s.id)).toEqual(["s2"]);
  });

  it("editar una sección sin título no la acepta", async () => {
    const { user } = await irAInicio();
    await user.click(screen.getByRole("button", { name: "Editar Texto 1" }));
    const d = within(await screen.findByRole("dialog"));
    await user.clear(d.getByRole("textbox", { name: /^Título/ }));
    await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
    expect(await d.findByText("Este campo es obligatorio.")).toBeInTheDocument();
  });

  it("editar el título lo lleva al borrador", async () => {
    const { put, user } = await irAInicio();
    await user.click(screen.getByRole("button", { name: "Editar Texto 1" }));
    const d = within(await screen.findByRole("dialog"));
    const titulo = d.getByRole("textbox", { name: /^Título/ });
    await user.clear(titulo);
    await user.type(titulo, "Nuevo");
    await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect((enviado(put).sections[0]!.data as { title: string }).title).toBe("Nuevo");
  });

  it("con 20 secciones no deja agregar ni duplicar", async () => {
    const veinte = Array.from({ length: 20 }, (_, i) => seccion(`s${i}`, "categories", `C${i}`));
    await irAInicio(guardada({ sections: veinte }));
    expect(screen.getByRole("button", { name: /^Agregar sección/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Duplicar Categorías 1" })).toBeDisabled();
    expect(screen.getByText("Llegaste al máximo de 20 secciones.")).toBeInTheDocument();
  });

  describe("imagen con texto", () => {
    it("agrega un segundo panel, quita uno y guarda", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Imagen con texto");
      expect(form.queryByRole("button", { name: "Quitar" })).not.toBeInTheDocument();
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Uno");
      await user.click(form.getByRole("button", { name: "Agregar segundo panel" }));
      expect(form.queryByRole("button", { name: "Agregar segundo panel" })).not.toBeInTheDocument();
      const dos = within(form.getByRole("group", { name: "Panel 2" }));
      await user.type(dos.getByRole("textbox", { name: /^Título/ }), "Dos");
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      expect(s.type).toBe("image_text");
      if (s.type !== "image_text") return;
      expect(s.data.panels.map((p) => p.title)).toEqual(["Uno", "Dos"]);
      expect(s.data.panels.every((p) => p.image !== "")).toBe(true);
    });

    it("quitar el primer panel deja el segundo", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Imagen con texto");
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Uno");
      await user.click(form.getByRole("button", { name: "Agregar segundo panel" }));
      await user.type(within(form.getByRole("group", { name: "Panel 2" })).getByRole("textbox", { name: /^Título/ }), "Dos");
      await user.click(within(form.getByRole("group", { name: "Panel 1" })).getByRole("button", { name: "Quitar" }));
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "image_text") throw new Error("tipo");
      expect(s.data.panels.map((p) => p.title)).toEqual(["Dos"]);
    });

    it("un panel con botón y sin enlace no valida y marca el campo", async () => {
      const { user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Imagen con texto");
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Uno");
      await user.type(form.getByRole("textbox", { name: /^Texto del botón/ }), "Ver");
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      expect(await form.findByText("Si el botón tiene texto, necesita un enlace.")).toBeInTheDocument();
    });
  });

  describe("beneficios", () => {
    it("agrega hasta 4, elige ícono y quita", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Beneficios");
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Uno");
      await user.click(form.getByRole("button", { name: "Camión" }));
      for (const n of [2, 3, 4]) {
        await user.click(form.getByRole("button", { name: /^Agregar beneficio/ }));
        await user.type(within(form.getByRole("group", { name: `Beneficio ${n}` })).getByRole("textbox", { name: /^Título/ }), `B${n}`);
      }
      expect(form.queryByRole("button", { name: /^Agregar beneficio/ })).not.toBeInTheDocument();
      await user.click(within(form.getByRole("group", { name: "Beneficio 4" })).getByRole("button", { name: "Quitar" }));
      expect(form.getByRole("button", { name: "Agregar beneficio (3/4)" })).toBeInTheDocument();
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "benefits") throw new Error("tipo");
      expect(s.data.items.map((i) => [i.title, i.icon])).toEqual([
        ["Uno", "truck"],
        ["B2", "star"],
        ["B3", "star"],
      ]);
    });

    it("un beneficio sin título no valida", async () => {
      const { user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Beneficios");
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      expect(await form.findByText("Este campo es obligatorio.")).toBeInTheDocument();
    });
  });

  describe("grilla de imágenes", () => {
    it("pide título, agrega hasta 4 imágenes y no baja de 2", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Grilla de imágenes");
      expect(form.queryByRole("button", { name: "Quitar" })).not.toBeInTheDocument();
      await user.type(form.getAllByRole("textbox", { name: /^Título/ })[0]!, "Combos");
      await user.type(within(form.getByRole("group", { name: "Imagen 1" })).getByRole("textbox", { name: /^Título/ }), "A");
      await user.type(within(form.getByRole("group", { name: "Imagen 2" })).getByRole("textbox", { name: /^Título/ }), "B");
      await user.click(form.getByRole("button", { name: "Agregar imagen (2/4)" }));
      await user.click(form.getByRole("button", { name: "Agregar imagen (3/4)" }));
      expect(form.queryByRole("button", { name: /^Agregar imagen/ })).not.toBeInTheDocument();
      await user.click(within(form.getByRole("group", { name: "Imagen 4" })).getByRole("button", { name: "Quitar" }));
      await user.click(within(form.getByRole("group", { name: "Imagen 3" })).getByRole("button", { name: "Quitar" }));
      expect(form.queryByRole("button", { name: "Quitar" })).not.toBeInTheDocument();
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "image_grid") throw new Error("tipo");
      expect(s.data.title).toBe("Combos");
      expect(s.data.items.map((i) => i.title)).toEqual(["A", "B"]);
    });

    it("sin títulos en las imágenes no valida", async () => {
      const { user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Grilla de imágenes");
      await user.type(form.getAllByRole("textbox", { name: /^Título/ })[0]!, "Combos");
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      expect(await form.findAllByText("Este campo es obligatorio.")).toHaveLength(2);
    });
  });

  describe("productos", () => {
    it("los modos automáticos guardan product_ids vacío y la cantidad elegida", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Productos");
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Top");
      await user.click(form.getByRole("radio", { name: "8 productos" }));
      await user.click(form.getByRole("radio", { name: "Novedades" }));
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      expect(enviado(put).sections[0]).toMatchObject({
        type: "products",
        data: { title: "Top", mode: "newest", count: 8, product_ids: [] },
      });
    });

    it("en manual muestra los elegidos con su nombre, ids de texto, y los pide tal cual", async () => {
      const { get, user } = await irAInicio(guardada({ sections: [manual(["cmprod0001", "cmprod0002"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      const lista = within(await d.findByRole("list", { name: "Productos elegidos" }));
      expect(await lista.findByText("Labial Rojo")).toBeInTheDocument();
      expect(lista.getByText("Base Mate")).toBeInTheDocument();
      expect(get).toHaveBeenCalledWith("/products/public/selection", { params: { ids: "cmprod0001,cmprod0002" } });
    });

    it("solo marca no disponible al producto que la consulta no devolvió", async () => {
      const { user } = await irAInicio(guardada({ sections: [manual(["cmprod0001", "cmprod0009"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      const lista = within(await d.findByRole("list", { name: "Productos elegidos" }));
      expect(await lista.findByText("Producto cmprod0009 (no disponible)")).toBeInTheDocument();
      expect(lista.getByText("Labial Rojo")).toBeInTheDocument();
    });

    it("si la consulta falla no dice no disponible", async () => {
      const { user } = await irAInicio(guardada({ sections: [manual(["cmprod0001"])] }), {
        seleccion: new Error("caída"),
      });
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      expect(await d.findByText("No pudimos cargar el nombre")).toBeInTheDocument();
      expect(d.queryByText(/no disponible/)).not.toBeInTheDocument();
    });

    it("elige del catálogo y lo manda con el id de texto", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [manual(["cmprod0001"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await user.click(await d.findByRole("checkbox", { name: /Gloss Cristal/ }));
      expect(d.getByText("2/8")).toBeInTheDocument();
      await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "products") throw new Error("tipo");
      expect(s.data.product_ids).toEqual(["cmprod0001", "cmprod0003"]);
    });

    it("ordena y quita los elegidos", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [manual(["cmprod0001", "cmprod0002", "cmprod0003"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await within(await d.findByRole("list", { name: "Productos elegidos" })).findByText("Labial Rojo");
      await user.click(d.getByRole("button", { name: "Subir Base Mate" }));
      await user.click(d.getByRole("button", { name: "Quitar Gloss Cristal" }));
      expect(d.getByRole("button", { name: "Subir Base Mate" })).toBeDisabled();
      await user.click(d.getByRole("button", { name: "Bajar Base Mate" }));
      await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "products") throw new Error("tipo");
      expect(s.data.product_ids).toEqual(["cmprod0001", "cmprod0002"]);
    });

    it("destilda un elegido desde el catálogo", async () => {
      const { user } = await irAInicio(guardada({ sections: [manual(["cmprod0001", "cmprod0002"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await user.click(await d.findByRole("checkbox", { name: /Labial Rojo/ }));
      expect(d.getByText("1/8")).toBeInTheDocument();
    });

    it("hasta 8: con 8 elegidos el resto del catálogo queda deshabilitado", async () => {
      const ocho = Array.from({ length: 8 }, (_, i) => `cmprod10${i}`);
      const catalogo: Prod[] = [
        ...ocho.map((id, i) => ({ id, title: `Producto ${i}`, price: 100 })),
        { id: "cmprod0099", title: "Noveno", price: 100 },
      ];
      const { user } = await irAInicio(guardada({ sections: [manual(ocho)] }), { catalogo });
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      expect(await d.findByRole("checkbox", { name: /Noveno/ })).toBeDisabled();
      expect(d.getByText("8/8")).toBeInTheDocument();
      expect(d.getByText("Llegaste al máximo de 8 productos.")).toBeInTheDocument();
    });

    it("el buscador filtra el catálogo", async () => {
      const { get, user } = await irAInicio(guardada({ sections: [manual(["cmprod0001"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await user.type(d.getByRole("searchbox", { name: "Buscar productos en el catálogo" }), "gloss");
      await waitFor(() => expect(get.mock.calls.some((c) => String(c[0]).includes("title=gloss"))).toBe(true));
      await waitFor(() => expect(d.queryByRole("checkbox", { name: /Base Mate/ })).not.toBeInTheDocument());
      expect(d.getByRole("checkbox", { name: /Gloss Cristal/ })).toBeInTheDocument();
    });

    it("sin resultados lo dice", async () => {
      const { user } = await irAInicio(guardada({ sections: [manual(["cmprod0001"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await user.type(d.getByRole("searchbox", { name: "Buscar productos en el catálogo" }), "zzz");
      expect(await d.findByText("Sin resultados.")).toBeInTheDocument();
    });

    it("el catálogo con error ofrece reintentar", async () => {
      const m = montar(guardada({ sections: [manual(["cmprod0001"])] }));
      const original = m.get.getMockImplementation()!;
      m.get.mockImplementation(async (url: string, cfg?: unknown) => {
        if (url.startsWith("/products?")) throw new Error("caída");
        return original(url, cfg as never);
      });
      await irA(m.user, "Inicio");
      await m.user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      expect(await d.findByText(/No pudimos cargar el catálogo/)).toBeInTheDocument();
      m.get.mockImplementation(original);
      await m.user.click(d.getByRole("button", { name: "Reintentar" }));
      expect(await d.findByRole("checkbox", { name: /Gloss Cristal/ })).toBeInTheDocument();
    });

    it("manual sin productos no valida", async () => {
      const { user } = await irAInicio(guardada({ sections: [] }));
      const form = await agregar(user, "Productos");
      await user.type(form.getByRole("textbox", { name: /^Título/ }), "Mis elegidos");
      await user.click(form.getByRole("radio", { name: "Elegidos a mano" }));
      await user.click(form.getByRole("button", { name: "Agregar sección" }));
      expect(await form.findByText("Elegí entre 1 y 8 productos.")).toBeInTheDocument();
    });

    it("volver a un modo automático descarta los elegidos", async () => {
      const { put, user } = await irAInicio(guardada({ sections: [manual(["cmprod0001"])] }));
      await user.click(screen.getByRole("button", { name: "Editar Productos 1" }));
      const d = within(await screen.findByRole("dialog"));
      await user.click(d.getByRole("radio", { name: "Más vendidos" }));
      await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
      await user.click(guardar());
      await waitFor(() => expect(put).toHaveBeenCalled());
      const s = enviado(put).sections[0]!;
      if (s.type !== "products") throw new Error("tipo");
      expect(s.data).toMatchObject({ mode: "best_sellers", product_ids: [] });
    });
  });
});

describe("Imágenes", () => {
  async function abrirSelector(user: User) {
    await irA(user, "Inicio");
  }

  const subir = (user: User, nombre = "foto.png", tipo = "image/png") =>
    user.upload(screen.getByLabelText("Foto del banner: elegir archivo"), new File(["x"], nombre, { type: tipo }));

  it("subir una imagen llama a POST /store/image y usa la URL", async () => {
    const { post, put, user } = montar();
    await abrirSelector(user);
    await subir(user);
    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    expect(post.mock.calls[0]![0]).toBe("/store/image");
    expect(post.mock.calls[0]![1]).toBeInstanceOf(FormData);
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner.image).toBe("https://cdn/x.png");
  });

  it("muestra el progreso mientras sube", async () => {
    const { post, user } = montar();
    let terminar: (v: unknown) => void = () => {};
    post.mockImplementation((_u, _b, cfg) => {
      (cfg as { onUploadProgress?: (e: { loaded: number; total: number }) => void }).onUploadProgress?.({ loaded: 50, total: 100 });
      return new Promise((resolve) => {
        terminar = resolve;
      });
    });
    await abrirSelector(user);
    await subir(user);
    expect(await screen.findByRole("progressbar", { name: "Progreso de la subida" })).toHaveAttribute("aria-valuenow", "50");
    await act(async () => terminar({ data: { success: true, url: "https://cdn/y.png" } }));
    await waitFor(() => expect(screen.queryByRole("progressbar")).not.toBeInTheDocument());
  });

  it("si la subida falla avisa, deja la imagen anterior y permite reintentar", async () => {
    const { post, put, user } = montar();
    post.mockRejectedValueOnce(new Error("sin red"));
    await abrirSelector(user);
    await subir(user);
    expect(await screen.findByText(/No se pudo subir foto\.png/)).toBeInTheDocument();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    await waitFor(() => expect(post).toHaveBeenCalledTimes(2));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner.image).toBe("https://cdn/x.png");
  });

  it("una respuesta sin url cuenta como error", async () => {
    const { post, user } = montar();
    post.mockResolvedValue({ data: { success: true } });
    await abrirSelector(user);
    await subir(user);
    expect(await screen.findByText(/No se pudo subir foto\.png/)).toBeInTheDocument();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("un archivo que no es imagen no se sube", async () => {
    const { post, user } = montar();
    await abrirSelector(user);
    fireEvent.change(screen.getByLabelText("Foto del banner: elegir archivo"), {
      target: { files: [new File(["x"], "doc.pdf", { type: "application/pdf" })] },
    });
    expect(await screen.findByText(/No se pudo subir doc\.pdf/)).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("arrastrar una imagen sobre el recuadro la sube", async () => {
    const { post, user } = montar();
    await abrirSelector(user);
    const zona = screen.getByText(/O arrastrá una imagen acá/).parentElement as HTMLElement;
    const archivo = new File(["x"], "arrastrada.png", { type: "image/png" });
    fireEvent.dragOver(zona);
    fireEvent.dragLeave(zona);
    fireEvent.drop(zona, { dataTransfer: { files: [archivo] } });
    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
  });

  it("el banner no ofrece ilustraciones", async () => {
    const { user } = montar();
    await irA(user, "Inicio");
    expect(screen.queryByRole("group", { name: /ilustraciones/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Crema" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cambiar" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Subir una foto" })).toBeInTheDocument();
  });

  it("las secciones siguen ofreciendo las 12 ilustradas", async () => {
    const { user } = montar();
    await irA(user, "Inicio");
    await user.click(screen.getByRole("button", { name: "Agregar sección" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: /^Imagen con texto/ }));
    await user.click(await screen.findByRole("button", { name: "Cambiar" }));
    const grupo = within(screen.getByRole("group", { name: "Imagen: ilustraciones" }));
    expect(grupo.getAllByRole("button")).toHaveLength(12);
  });

  it("con una foto subida la muestra como tal", async () => {
    const { user } = montar(guardada({ banner: { ...DEFAULT_STORE.banner, image: "https://cdn/foto.png" } }));
    await irA(user, "Inicio");
    expect(screen.getByText("Imagen subida")).toBeInTheDocument();
  });

  it("quitar la foto deja el banner solo con texto", async () => {
    const { put, user } = montar(guardada({ banner: { ...DEFAULT_STORE.banner, image: "https://cdn/foto.png" } }));
    await irA(user, "Inicio");
    await user.click(screen.getByRole("button", { name: "Quitar foto" }));
    expect(screen.getByText("Sin foto")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Quitar foto" })).not.toBeInTheDocument();
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner.image).toBe("");
  });

  it("sin foto el banner se guarda igual", async () => {
    const { put, user } = montar(guardada({ banner: { ...DEFAULT_STORE.banner, image: "" } }));
    await irA(user, "Inicio");
    expect(screen.getByText("Sin foto")).toBeInTheDocument();
    await user.type(screen.getByRole("textbox", { name: /^Texto chico/ }), " X");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner.image).toBe("");
  });
});

describe("Vista previa", () => {
  it("en escritorio está siempre a la vista, apunta a /vista-previa y recibe el borrador al avisar que está lista", async () => {
    ancho = true;
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    const marco = screen.getByTitle("Vista previa de la tienda");
    expect(marco).toHaveAttribute("src", "/vista-previa");
    const { enviar, avisar } = vistaPrevia();
    avisar();
    await waitFor(() => expect(enviar).toHaveBeenCalled());
    const [mensaje, origen] = enviar.mock.calls.at(-1)!;
    expect(mensaje.type).toBe("cinnamon:vista-previa");
    expect(mensaje.store.palette).toBe("dorado");
    expect(origen).toBe(window.location.origin);
  });

  it("cada cambio del borrador se vuelve a mandar", async () => {
    ancho = true;
    const { user } = montar();
    await screen.findByRole("radio", { name: /Rosa/ });
    const { enviar, avisar } = vistaPrevia();
    avisar();
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    await user.click(screen.getByRole("radio", { name: /Bordó/ }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(2));
    expect(enviar.mock.calls[1]![0].store.palette).toBe("bordo");
  });

  it("ignora mensajes de otro origen", async () => {
    ancho = true;
    montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    const { enviar, avisar } = vistaPrevia();
    avisar("https://otro.example");
    expect(enviar).not.toHaveBeenCalled();
  });

  it("ignora mensajes de otra ventana y otros tipos", async () => {
    ancho = true;
    montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    const { enviar } = vistaPrevia();
    act(() => {
      window.dispatchEvent(
        new MessageEvent("message", { data: { type: "cinnamon:vista-previa-lista" }, origin: window.location.origin }),
      );
      window.dispatchEvent(
        new MessageEvent("message", { data: { type: "otra-cosa" }, origin: window.location.origin, source: window }),
      );
    });
    expect(enviar).not.toHaveBeenCalled();
  });

  it("alterna escritorio y celular", async () => {
    ancho = true;
    const { user } = montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    const grupo = within(screen.getByRole("group", { name: "Dispositivo" }));
    expect(grupo.getByRole("button", { name: "Escritorio" })).toHaveAttribute("aria-pressed", "true");
    await user.click(grupo.getByRole("button", { name: "Celular" }));
    expect(grupo.getByRole("button", { name: "Celular" })).toHaveAttribute("aria-pressed", "true");
    expect(grupo.getByRole("button", { name: "Escritorio" })).toHaveAttribute("aria-pressed", "false");
  });

  it("en celular está detrás de un botón Vista previa y se cierra", async () => {
    const { user } = montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    expect(screen.queryByTitle("Vista previa de la tienda")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Vista previa" }));
    expect(await screen.findByTitle("Vista previa de la tienda")).toBeInTheDocument();
    const grupo = within(screen.getByRole("group", { name: "Dispositivo" }));
    expect(grupo.getByRole("button", { name: "Celular" })).toHaveAttribute("aria-pressed", "true");
    await user.click(screen.getByRole("button", { name: "Cerrar vista previa" }));
    await waitFor(() => expect(screen.queryByTitle("Vista previa de la tienda")).not.toBeInTheDocument());
  });

  it("con la tienda apagada ofrece Cartel (por defecto) y Tienda; Tienda manda visible true sin tocar lo guardado", async () => {
    ancho = true;
    const { put, user } = montar(guardada({ visible: false }));
    await screen.findByRole("tab", { name: "Apariencia" });
    const grupo = within(screen.getByRole("group", { name: "Qué mostrar" }));
    expect(grupo.getByRole("button", { name: "Cartel" })).toHaveAttribute("aria-pressed", "true");
    const { enviar, avisar } = vistaPrevia();
    avisar();
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(1));
    expect(enviar.mock.calls[0]![0].store.visible).toBe(false);
    await user.click(grupo.getByRole("button", { name: "Tienda" }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(2));
    expect(enviar.mock.calls[1]![0].store.visible).toBe(true);
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(guardar()).toBeDisabled();
    expect(put).not.toHaveBeenCalled();
    await user.click(grupo.getByRole("button", { name: "Cartel" }));
    await waitFor(() => expect(enviar).toHaveBeenCalledTimes(3));
    expect(enviar.mock.calls[2]![0].store.visible).toBe(false);
  });

  it("con la tienda prendida no ofrece Qué mostrar", async () => {
    ancho = true;
    montar();
    await screen.findByRole("tab", { name: "Apariencia" });
    expect(screen.queryByRole("group", { name: "Qué mostrar" })).not.toBeInTheDocument();
  });
});

describe("Casos de borde del editor", () => {
  it("apagar la barra de anuncio se guarda y deja de exigir texto", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("switch", { name: "Mostrar la barra de anuncio" }));
    await user.clear(screen.getByRole("textbox", { name: /^Texto/ }));
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).announcement).toMatchObject({ enabled: false, text: "" });
  });

  it("vaciar el enlace del anuncio lo deja en null", async () => {
    const { user } = montar(guardada({ announcement: { enabled: true, text: "Hola", link: "/categoria" } }));
    const enlace = await screen.findByRole("textbox", { name: /^Enlace/ });
    await user.clear(enlace);
    expect(screen.getByText("Cambios sin guardar")).toBeInTheDocument();
    await user.type(enlace, "/categoria");
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("Escape cierra el formulario de entrega y el de sección sin cambiar nada", async () => {
    const { user } = montar();
    await irA(user, "Entregas");
    await user.click(screen.getByRole("button", { name: "Editar Envío en la zona" }));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(pestana("Inicio"));
    await user.click(screen.getByRole("button", { name: "Editar Texto 1" }));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it("el error del servidor de una entrega aparece en su formulario", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockRejectedValue(errorApi([{ path: "delivery_options.1.price", message: "Precio inválido" }]));
    await user.click(guardar());
    await user.click(await screen.findByRole("button", { name: "Editar Envío en la zona" }));
    const d = within(await screen.findByRole("dialog"));
    expect(await d.findByText("Precio inválido")).toBeInTheDocument();
  });

  it("con varios errores en una sección la fila cuenta los demás", async () => {
    const { put, user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    put.mockRejectedValue(
      errorApi([
        { path: "sections.0.data.title", message: "Uno" },
        { path: "sections.0.data.body", message: "Dos" },
      ]),
    );
    await user.click(guardar());
    expect(await screen.findByText(/Uno \(y 1 más\)/)).toBeInTheDocument();
  });

  it("arrastrar sin haber empezado, o soltar sobre la misma fila, no reordena", async () => {
    const { user } = montar();
    await irA(user, "Inicio");
    const filas = screen.getAllByRole("listitem");
    fireEvent.dragOver(filas[1]!);
    fireEvent.dragStart(filas[0]!);
    fireEvent.drop(filas[0]!);
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
  });

  it.each([
    ["con Ctrl", { ctrlKey: true }, "/admin"],
    ["con el botón derecho", { button: 2 }, "/admin"],
    ["hacia la misma página", {}, "/"],
  ])("un clic en un enlace %s no pregunta", async (_n, init, href) => {
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    const enlace = document.createElement("a");
    enlace.href = href;
    enlace.textContent = "prueba";
    enlace.addEventListener("click", (e) => e.preventDefault());
    document.body.appendChild(enlace);
    fireEvent.click(enlace, init);
    enlace.remove();
    expect(screen.queryByText("¿Salir sin guardar?")).not.toBeInTheDocument();
  });

  it.each([
    ["que abre otra pestaña", (a: HTMLAnchorElement) => { a.target = "_blank"; a.href = "/admin"; }],
    ["a otro sitio", (a: HTMLAnchorElement) => { a.href = "https://otro.example/x"; }],
  ])("un enlace %s no pregunta", async (_n, preparar) => {
    const { user } = montar();
    await user.click(await screen.findByRole("radio", { name: /Dorado/ }));
    const enlace = document.createElement("a");
    preparar(enlace);
    enlace.textContent = "prueba";
    enlace.addEventListener("click", (e) => e.preventDefault());
    document.body.appendChild(enlace);
    fireEvent.click(enlace);
    enlace.remove();
    expect(screen.queryByText("¿Salir sin guardar?")).not.toBeInTheDocument();
  });

  it("Gratis desde sin completar en una opción con precio fijo queda en null", async () => {
    const { put, user } = montar(guardada({ delivery_options: [{ ...envio, free_from: null }] }));
    await irA(user, "Entregas");
    expect(screen.queryByText(/gratis desde/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Editar Envío en la zona" }));
    const d = within(await screen.findByRole("dialog"));
    await user.click(d.getByRole("button", { name: "Aplicar cambios" }));
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
  });

  const escribir = (el: HTMLElement, valor: string) => fireEvent.change(el, { target: { value: valor } });

  async function alta(tipo: string) {
    const m = montar(guardada({ sections: [] }));
    await irA(m.user, "Inicio");
    await m.user.click(screen.getByRole("button", { name: "Agregar la primera sección" }));
    await m.user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: new RegExp(`^${tipo}`) }));
    const f = within(await screen.findByRole("dialog"));
    const cerrar = async () => {
      await m.user.click(f.getByRole("button", { name: "Agregar sección" }));
      await m.user.click(guardar());
      await waitFor(() => expect(m.put).toHaveBeenCalled());
      return enviado(m.put);
    };
    return { ...m, f, cerrar };
  }

  it("los campos opcionales del banner llegan al PUT", async () => {
    const { put, user } = montar();
    await irA(user, "Inicio");
    escribir(screen.getByRole("textbox", { name: /^Texto del botón/ }), "Ver más");
    escribir(screen.getByRole("textbox", { name: /^Título, segunda parte/ }), "otra");
    escribir(screen.getByRole("textbox", { name: /^Bajada/ }), "una bajada larga");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalled());
    expect(enviado(put).banner).toMatchObject({ cta_label: "Ver más", title_accent: "otra", subtitle: "una bajada larga" });
  });

  it.each([
    [
      "Texto",
      async (f: ReturnType<typeof within>) => {
        escribir(f.getByRole("textbox", { name: /^Título/ }), "T");
        escribir(f.getByRole("textbox", { name: /^Texto$/ }), "cuerpo");
        escribir(f.getByRole("textbox", { name: /^Texto del botón/ }), "Ver");
        escribir(f.getByRole("textbox", { name: /^Enlace del botón/ }), "/categoria");
      },
      { title: "T", body: "cuerpo", cta_label: "Ver", cta_href: "/categoria" },
    ],
    [
      "Categorías",
      async (f: ReturnType<typeof within>) => {
        escribir(f.getByRole("textbox", { name: /^Título/ }), "Rubros");
      },
      { title: "Rubros" },
    ],
  ])("los campos de la sección %s llegan al PUT", async (tipo, llenar, esperado) => {
    const { f, cerrar } = await alta(tipo);
    await llenar(f);
    const st = await cerrar();
    expect(st.sections[0]!.data).toEqual(expect.objectContaining(esperado));
  });

  it("los campos de Imagen con texto llegan al PUT", async () => {
    const { f, user, cerrar } = await alta("Imagen con texto");
    escribir(f.getByRole("textbox", { name: /^Título/ }), "P");
    escribir(f.getByRole("textbox", { name: /^Texto$/ }), "cuerpo");
    escribir(f.getByRole("textbox", { name: /^Texto del botón/ }), "Ver");
    escribir(f.getByRole("textbox", { name: /^Enlace del botón/ }), "/categoria");
    await user.click(f.getByRole("button", { name: "Cambiar" }));
    await user.click(f.getByRole("button", { name: "Gloss" }));
    const s = (await cerrar()).sections[0]!;
    if (s.type !== "image_text") throw new Error("tipo");
    expect(s.data.panels[0]).toMatchObject({ title: "P", body: "cuerpo", cta_label: "Ver", cta_href: "/categoria", image: "scene:gloss-grande" });
  });

  it("los campos de Beneficios llegan al PUT", async () => {
    const { f, cerrar } = await alta("Beneficios");
    escribir(f.getByRole("textbox", { name: /^Título/ }), "B");
    escribir(f.getByRole("textbox", { name: /^Línea de detalle/ }), "detalle");
    const s = (await cerrar()).sections[0]!;
    if (s.type !== "benefits") throw new Error("tipo");
    expect(s.data.items[0]).toMatchObject({ title: "B", detail: "detalle" });
  });

  it("los campos de Grilla de imágenes llegan al PUT", async () => {
    const { f, user, cerrar } = await alta("Grilla de imágenes");
    const titulos = f.getAllByRole("textbox", { name: /^Título/ });
    escribir(titulos[0]!, "G");
    escribir(f.getByRole("textbox", { name: /^Texto del enlace/ }), "Más");
    const enlaces = f.getAllByRole("textbox", { name: /^Enlace/ });
    escribir(enlaces[0]!, "/categoria");
    escribir(titulos[1]!, "a");
    escribir(titulos[2]!, "b");
    escribir(enlaces[1]!, "/categoria/labios");
    await user.click(f.getAllByRole("button", { name: "Cambiar" })[0]!);
    await user.click(f.getByRole("button", { name: "Brocha" }));
    const s = (await cerrar()).sections[0]!;
    if (s.type !== "image_grid") throw new Error("tipo");
    expect(s.data).toMatchObject({ title: "G", link_label: "Más", link_href: "/categoria" });
    expect(s.data.items[0]).toMatchObject({ title: "a", href: "/categoria/labios", image: "scene:brocha-grande" });
  });
});
