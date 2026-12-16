import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AxiosError } from "axios";
import { api } from "@/lib/api";
import { formatARS } from "@/lib/utils";
import { renderConProviders } from "@/test/render-form";
import { useAuthStore } from "@/stores/auth.store";
import { useCartStore } from "@/stores/cart.store";
import { DEFAULT_STORE, type DeliveryOption, type Store } from "@/lib/shop/store-config";
import { CART_CHANGED_NOTICE } from "@/lib/shop/use-cart-sync";
import CheckoutPage from "./page";

const push = vi.fn();
const refresh = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ push, refresh, replace: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const CUENTA = {
  id: "a",
  bank_name: "Banco A",
  account_holder: "Titular A",
  account_number: "111",
  alias: "alias.a",
  cbu: "0000000000000000000001",
};

const entrega = (parcial: Partial<DeliveryOption>): DeliveryOption => ({
  id: "d",
  name: "Entrega",
  detail: null,
  kind: "pickup",
  pricing: "free",
  price: null,
  free_from: null,
  active: true,
  ...parcial,
});

const RETIRO = entrega({ id: "ret", name: "Retiro en Candelaria", kind: "pickup", pricing: "free" });
const MOTO = entrega({ id: "mot", name: "Moto", kind: "shipping", pricing: "fixed", price: 1500, free_from: 10000 });
const PAIS = entrega({ id: "pais", name: "Todo el país", kind: "shipping", pricing: "arrange" });

const tienda = (parcial: Partial<Store> = {}): Store => ({
  ...DEFAULT_STORE,
  delivery_options: [RETIRO, MOTO, PAIS],
  ...parcial,
});

let productos: unknown[] | undefined;
const pedidosDeSeleccion: string[] = [];

function backend(store: Store | Error, cuentas = [CUENTA]) {
  const get = vi.spyOn(api, "get").mockImplementation(async (url, _config) => {
    if (url === "/store") {
      if (store instanceof Error) throw store;
      return { data: { store } };
    }
    if (url === "/bank-accounts") return { data: { accounts: cuentas } };
    if (url === "/products/public/selection") {
      pedidosDeSeleccion.push(String((_config as { params?: { ids?: string } } | undefined)?.params?.ids));
      if (!productos) throw new Error("sin red");
      return { data: { products: productos } };
    }
    return { data: {} };
  });
  return get;
}

const llamadasA = (spy: { mock: { calls: unknown[][] } }, url: string) =>
  spy.mock.calls.filter((c) => c[0] === url).length;

const conTotal = (n: number) => (nombre: string) =>
  nombre.replace(/[\s$]/g, "").includes(formatARS(n).replace(/[\s$]/g, ""));

const errorApi = (status: number, error: string, message: string, details?: unknown) =>
  new AxiosError("x", "ERR", undefined, undefined, {
    status,
    data: { ok: false, error, message, details },
    statusText: "",
    headers: {},
    config: {} as never,
  });

function carrito(price: number, quantity = 1) {
  useCartStore.setState({ items: [{ product_id: "p1", title: "Labial", price, quantity }] } as never);
}

beforeEach(() => {
  push.mockReset();
  refresh.mockReset();
  productos = undefined;
  pedidosDeSeleccion.length = 0;
  useAuthStore.setState({ token: null, user: null } as never);
  carrito(100);
});

async function abrir(store: Store | Error = tienda()) {
  const get = backend(store);
  const { container } = renderConProviders(<CheckoutPage />);
  const user = userEvent.setup();
  await screen.findByText("alias.a");
  return { user, container, get, form: container.querySelector("form")! };
}

async function datos(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByLabelText("Nombre completo"), "Ana Paz");
  await user.type(screen.getByLabelText("Email"), "ana@cliente.test");
}

async function direccion(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByLabelText(/Dirección|Calle/), "Calle 123");
  await user.type(screen.getByLabelText("Ciudad"), "Candelaria");
  await user.type(screen.getByLabelText("Código postal"), "3308");
}

const entregas = () => within(screen.getByRole("radiogroup", { name: "Opciones de entrega" }));
const medios = () => within(screen.getByRole("radiogroup", { name: "Método de pago" }));
const efectivo = () => medios().getByRole("radio", { name: /Efectivo/ });

const elegir = (user: ReturnType<typeof userEvent.setup>, nombre: RegExp) =>
  user.click(entregas().getByRole("radio", { name: nombre }));

const pagar = (user: ReturnType<typeof userEvent.setup>) =>
  user.click(screen.getByRole("button", { name: /Pagar/ }));

describe("Checkout: datos para transferencia", () => {
  it("muestra las cuentas guardadas en la base", async () => {
    backend(tienda());
    renderConProviders(<CheckoutPage />);
    expect(await screen.findByText("alias.a")).toBeInTheDocument();
    expect(screen.getByText("0000000000000000000001")).toBeInTheDocument();
    expect(screen.getByText("CBU/Alias disponibles")).toBeInTheDocument();
  });

  it("mientras cargan no dice que falten", () => {
    vi.spyOn(api, "get").mockReturnValue(new Promise(() => undefined));
    renderConProviders(<CheckoutPage />);
    expect(screen.getByText("Cargando datos para transferencia…")).toBeInTheDocument();
    expect(screen.queryByText(/aún no cargó datos bancarios/)).not.toBeInTheDocument();
  });

  it("sin cuentas cargadas lo avisa", async () => {
    backend(tienda(), []);
    renderConProviders(<CheckoutPage />);
    expect(await screen.findByText(/aún no cargó datos bancarios/)).toBeInTheDocument();
    expect(screen.getByText("No disponible")).toBeInTheDocument();
  });
});

describe("Checkout: entregas y total", () => {
  it("lista solo las entregas activas, en tres pasos", async () => {
    await abrir(tienda({ delivery_options: [RETIRO, entrega({ id: "x", name: "Inactiva", active: false }), PAIS] }));
    expect(entregas().getAllByRole("radio")).toHaveLength(2);
    expect(entregas().queryByRole("radio", { name: /Inactiva/ })).not.toBeInTheDocument();
    expect(screen.getByText(/Datos de contacto/)).toBeInTheDocument();
    expect(screen.getByText(/Método de pago/)).toBeInTheDocument();
  });

  it.each([
    ["retiro gratis", 8000, /Retiro/, 8000],
    ["moto bajo el gratis", 9999, /Moto/, 11499],
    ["moto en el límite exacto", 10000, /Moto/, 10000],
    ["moto sobre el límite", 10001, /Moto/, 10001],
    ["a coordinar", 8000, /Todo el país/, 8000],
  ])("%s: el botón lleva el total y la API recibe el mismo", async (_caso, subtotal, opcion, total) => {
    carrito(subtotal);
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { order_id: "o1" } });
    const { user } = await abrir();
    await datos(user);
    await elegir(user, opcion);
    if (opcion.source !== "Retiro") await direccion(user);
    await user.click(efectivo());
    expect(screen.getByRole("button", { name: conTotal(total) })).toBeInTheDocument();
    await pagar(user);
    await screen.findByText("¡Gracias por tu compra!");
    const body = post.mock.calls[0]![1] as Record<string, unknown>;
    expect(body.expected_total).toBe(total);
    expect(body.delivery_option_id).toBe(opcion.source === "Retiro" ? "ret" : opcion.source === "Moto" ? "mot" : "pais");
  });

  it("con envío a coordinar avisa que el costo se suma después", async () => {
    const { user } = await abrir();
    await elegir(user, /Todo el país/);
    expect(screen.getByText(/\+ envío a coordinar/)).toBeInTheDocument();
  });

  it("con retiro no pide calle, ciudad ni código postal; con envío sí", async () => {
    const { user } = await abrir();
    await elegir(user, /Retiro/);
    expect(screen.queryByLabelText("Ciudad")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Código postal")).not.toBeInTheDocument();
    await elegir(user, /Moto/);
    expect(screen.getByLabelText("Ciudad")).toBeInTheDocument();
    expect(screen.getByLabelText("Código postal")).toBeInTheDocument();
  });

  it("con envío exige la dirección", async () => {
    const post = vi.spyOn(api, "post");
    const { user, form } = await abrir();
    await datos(user);
    await elegir(user, /Moto/);
    await user.click(efectivo());
    fireEvent.submit(form);
    expect(await screen.findAllByText("Requerido")).not.toHaveLength(0);
    expect(post).not.toHaveBeenCalled();
  });

  it("sin elegir entrega marca el error y no envía", async () => {
    const post = vi.spyOn(api, "post");
    const { user, form } = await abrir();
    await datos(user);
    await user.click(efectivo());
    fireEvent.submit(form);
    expect(await screen.findByText(/Elegí.*entrega/i)).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it.each([
    ["retiro", /Retiro/, /Pagás al retirar/],
    ["envío", /Moto/, /Pagás al recibir/],
  ])("efectivo con %s dice cuándo se paga", async (_caso, opcion, texto) => {
    const { user } = await abrir();
    await elegir(user, opcion);
    await user.click(efectivo());
    expect(medios().getByText(texto)).toBeInTheDocument();
  });

  it("efectivo sin entrega elegida dice que se paga al retirar o al recibir", async () => {
    const { user } = await abrir();
    await user.click(efectivo());
    expect(medios().getByText("Pagás al retirar o al recibir")).toBeInTheDocument();
  });

  it("el efectivo con envío no está deshabilitado", async () => {
    const { user } = await abrir();
    await elegir(user, /Moto/);
    expect(efectivo()).toBeEnabled();
    await user.click(efectivo());
    expect(efectivo()).toBeChecked();
  });
});

describe("Checkout: sin entregas activas", () => {
  const sinEntregas = () => tienda({ delivery_options: [] });

  it("muestra Entrega a coordinar y pide la dirección", async () => {
    await abrir(sinEntregas());
    expect(screen.getByText(/Entrega a coordinar/)).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: "Opciones de entrega" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("Ciudad")).toBeInTheDocument();
  });

  it("sin dirección no envía; con dirección envía sin pedir entrega", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { order_id: "o1" } });
    const { user, form } = await abrir(sinEntregas());
    await datos(user);
    await user.click(efectivo());
    fireEvent.submit(form);
    expect(await screen.findAllByText("Requerido")).not.toHaveLength(0);
    expect(post).not.toHaveBeenCalled();
    await direccion(user);
    await pagar(user);
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(post).toHaveBeenCalledTimes(1);
  });
});

describe("Checkout: envío de la orden", () => {
  it("por transferencia crea la orden y sube el comprobante", async () => {
    const post = vi
      .spyOn(api, "post")
      .mockResolvedValueOnce({ data: { order_id: "o1" } })
      .mockResolvedValueOnce({ data: {} });
    const { user, container, form } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    const comprobante = new File(["x"], "pago.png", { type: "image/png" });
    await user.upload(container.querySelector<HTMLInputElement>('input[type="file"]')!, comprobante);
    expect(screen.getByText("Archivo: pago.png")).toBeInTheDocument();
    fireEvent.submit(form);
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(screen.getByText("Un administrador se va a poner en contacto para concretar tu orden.")).toBeInTheDocument();
    expect(
      screen.getByText("Te invitamos a revisar tu correo electrónico para ver el resumen de tu compra."),
    ).toBeInTheDocument();
    expect(post.mock.calls[0]![0]).toBe("/orders/create");
    expect(post.mock.calls[0]![1]).toMatchObject({
      payment_method: "TRANSFERENCIA",
      delivery_option_id: "ret",
      expected_total: 100,
      items: [{ product_id: "p1", quantity: 1 }],
      customer: { name: "Ana Paz", email: "ana@cliente.test" },
    });
    expect(post.mock.calls[1]![0]).toBe("/orders/o1/receipt");
    expect((post.mock.calls[1]![1] as FormData).get("file")).toBe(comprobante);
    expect(useCartStore.getState().items).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Volver a la tienda" }));
    expect(push).toHaveBeenCalledWith("/");
  });

  it("por transferencia sin comprobante no crea la orden", async () => {
    const post = vi.spyOn(api, "post");
    const { user, form } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    fireEvent.submit(form);
    expect(await screen.findByText("Tenés que adjuntar el comprobante de transferencia")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("en efectivo no pide comprobante ni muestra cuentas", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { order_id: "o1" } });
    const { user } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    await user.click(efectivo());
    expect(screen.queryByText("alias.a")).not.toBeInTheDocument();
    await pagar(user);
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(post).toHaveBeenCalledTimes(1);
    expect(post.mock.calls[0]![1]).toMatchObject({ payment_method: "EFECTIVO" });
  });

  it("si la API falla avisa y conserva el carrito", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("sin stock"));
    const { user } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    await user.click(efectivo());
    await pagar(user);
    expect(await screen.findByText("sin stock")).toBeInTheDocument();
    expect(useCartStore.getState().items).toHaveLength(1);
  });

  it("marca los datos obligatorios que faltan", async () => {
    const { form } = await abrir();
    fireEvent.submit(form);
    expect(await screen.findAllByText("Requerido")).not.toHaveLength(0);
    expect(screen.getByText("Email inválido")).toBeInTheDocument();
  });

  it("con sesión iniciada completa los datos del cliente", async () => {
    useAuthStore.setState({ token: "t", user: { name: "Vieja" } } as never);
    vi.spyOn(api, "get").mockImplementation(async (url) => {
      if (url === "/store") return { data: { store: tienda() } };
      if (url === "/profile/me") {
        return {
          data: {
            user: {
              name: "Ana Paz",
              email: "ana@cliente.test",
              phone: "123",
              shipping_street: "Calle 123",
              shipping_city: "Candelaria",
              shipping_postal_code: "3308",
            },
          },
        };
      }
      return { data: { accounts: [] } };
    });
    renderConProviders(<CheckoutPage />);
    await waitFor(() => expect(screen.getByLabelText("Nombre completo")).toHaveValue("Ana Paz"));
    expect(screen.getByLabelText("Teléfono")).toHaveValue("123");
  });

  it("con el carrito vacío ofrece volver a los productos", () => {
    backend(tienda());
    useCartStore.setState({ items: [] } as never);
    renderConProviders(<CheckoutPage />);
    expect(screen.getByRole("link", { name: "Ver productos" })).toHaveAttribute("href", "/");
  });
});

describe("Checkout: errores de la API", () => {
  async function conError(error: AxiosError) {
    const post = vi.spyOn(api, "post").mockRejectedValueOnce(error).mockResolvedValue({ data: { order_id: "o1" } });
    const ctx = await abrir();
    await datos(ctx.user);
    await elegir(ctx.user, /Moto/);
    await direccion(ctx.user);
    await ctx.user.click(efectivo());
    await pagar(ctx.user);
    return { ...ctx, post };
  }

  it.each([
    ["total_changed", 409, "El total cambió. Revisá tu pedido antes de confirmar."],
    ["delivery_unavailable", 409, "Esa forma de entrega ya no está disponible. Elegí otra."],
  ])("%s avisa, vuelve a pedir los datos y deja confirmar de nuevo sin perder nada", async (codigo, status, mensaje) => {
    const { user, get, post } = await conError(errorApi(status, codigo, mensaje));
    expect((await screen.findAllByText(mensaje)).length).toBeGreaterThan(0);
    await waitFor(() => expect(llamadasA(get, "/store")).toBeGreaterThanOrEqual(2));
    expect(screen.queryByText("¡Gracias por tu compra!")).not.toBeInTheDocument();
    expect(useCartStore.getState().items).toHaveLength(1);
    expect(screen.getByLabelText("Nombre completo")).toHaveValue("Ana Paz");
    expect(screen.getByLabelText("Ciudad")).toHaveValue("Candelaria");
    await elegir(user, /Moto/);
    await pagar(user);
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(post).toHaveBeenCalledTimes(2);
  });

  it("store_closed avisa y conserva el carrito", async () => {
    await conError(errorApi(409, "store_closed", "Tienda por el momento no disponible"));
    expect((await screen.findAllByText("Tienda por el momento no disponible")).length).toBeGreaterThan(0);
    expect(useCartStore.getState().items).toHaveLength(1);
    expect(screen.queryByText("¡Gracias por tu compra!")).not.toBeInTheDocument();
  });
});

describe("Checkout: tienda apagada y fallo de /store", () => {
  it("con la tienda apagada muestra solo el cartel y conserva el carrito", async () => {
    backend(tienda({ visible: false }));
    renderConProviders(<CheckoutPage />);
    expect(await screen.findByText("Tienda por el momento no disponible")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver mis pedidos" })).toHaveAttribute("href", "/orders");
    expect(screen.queryByLabelText("Nombre completo")).not.toBeInTheDocument();
    expect(useCartStore.getState().items).toHaveLength(1);
  });

  it("si /store falla avisa, no deja confirmar y permite reintentar", async () => {
    const post = vi.spyOn(api, "post");
    const get = backend(new Error("caída"));
    const { container } = renderConProviders(<CheckoutPage />);
    const user = userEvent.setup();
    expect(await screen.findByText(/no pudimos cargar.*entrega/i)).toBeInTheDocument();
    const pagarBtn = screen.queryByRole("button", { name: /Pagar/ });
    if (pagarBtn) expect(pagarBtn).toBeDisabled();
    fireEvent.submit(container.querySelector("form")!);
    expect(post).not.toHaveBeenCalled();
    get.mockImplementation(async (url) =>
      url === "/store" ? { data: { store: tienda() } } : { data: { accounts: [CUENTA] } },
    );
    await user.click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByRole("radio", { name: /Retiro/ })).toBeInTheDocument();
  });
});


describe("Checkout: carrito sincronizado", () => {
  const vigente = (parcial: Record<string, unknown> = {}) => ({
    id: "p1",
    title: "Labial",
    price: 100,
    stock: 10,
    images: [],
    ...parcial,
  });

  it("al entrar actualiza el precio, avisa y calcula con el precio nuevo", async () => {
    productos = [vigente({ price: 150 })];
    await abrir();
    expect(await screen.findByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
    expect(useCartStore.getState().items[0]!.price).toBe(150);
    expect(screen.getByRole("button", { name: conTotal(150) })).toBeInTheDocument();
  });

  it("pide los productos del carrito a la selección", async () => {
    productos = [vigente()];
    await abrir();
    await waitFor(() => expect(pedidosDeSeleccion).toEqual(["p1"]));
  });

  it("si solo cambió título, foto o stock sobrante no avisa", async () => {
    productos = [vigente({ title: "Labial nuevo", stock: 50, images: [{ id: "i", url: "https://cdn.test/n.jpg" }] })];
    await abrir();
    await waitFor(() => expect(useCartStore.getState().items[0]!.title).toBe("Labial nuevo"));
    expect(screen.queryByText(CART_CHANGED_NOTICE)).not.toBeInTheDocument();
  });

  it("si la sincronización falla sigue con lo guardado y no marca nada", async () => {
    productos = undefined;
    await abrir();
    expect(useCartStore.getState().items[0]).toMatchObject({ price: 100 });
    expect(useCartStore.getState().items[0]!.unavailable).toBeUndefined();
    expect(screen.queryByText(CART_CHANGED_NOTICE)).not.toBeInTheDocument();
  });

  it("un producto que ya no viene no suma, no se envía y bloquea el pago si era el único", async () => {
    productos = [];
    const post = vi.spyOn(api, "post");
    const { user, form } = await abrir();
    await waitFor(() => expect(useCartStore.getState().items[0]!.unavailable).toBe(true));
    expect(screen.getByText(/Ya no hay productos disponibles/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Pagar/ })).toBeDisabled();
    await datos(user);
    await elegir(user, /Retiro/);
    fireEvent.submit(form);
    expect(post).not.toHaveBeenCalled();
  });

  it("con un producto disponible y otro no, envía solo el disponible", async () => {
    useCartStore.setState({
      items: [
        { product_id: "p1", title: "Labial", price: 100, quantity: 1 },
        { product_id: "p2", title: "Gloss", price: 300, quantity: 2 },
      ],
    } as never);
    productos = [vigente()];
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { order_id: "o1" } });
    const { user } = await abrir();
    await waitFor(() => expect(useCartStore.getState().items[1]!.unavailable).toBe(true));
    await datos(user);
    await elegir(user, /Retiro/);
    await user.click(efectivo());
    await pagar(user);
    await screen.findByText("¡Gracias por tu compra!");
    expect(post.mock.calls[0]![1]).toMatchObject({
      items: [{ product_id: "p1", quantity: 1 }],
      expected_total: 100,
    });
  });

  it("precio viejo, total_changed, se actualiza y el segundo intento manda el total nuevo", async () => {
    productos = [vigente({ price: 100 })];
    const post = vi
      .spyOn(api, "post")
      .mockRejectedValueOnce(errorApi(409, "total_changed", "El total cambió. Revisá tu pedido antes de confirmar."))
      .mockResolvedValue({ data: { order_id: "o1" } });
    const { user } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    await user.click(efectivo());
    productos = [vigente({ price: 130 })];
    await pagar(user);
    await waitFor(() => expect(useCartStore.getState().items[0]!.price).toBe(130));
    expect(await screen.findByText(CART_CHANGED_NOTICE)).toBeInTheDocument();
    await pagar(user);
    await screen.findByText("¡Gracias por tu compra!");
    expect(post.mock.calls[0]![1]).toMatchObject({ expected_total: 100 });
    expect(post.mock.calls[1]![1]).toMatchObject({ expected_total: 130 });
  });

  it("insufficient_stock vuelve a sincronizar y baja la cantidad", async () => {
    carrito(100, 5);
    productos = [vigente({ stock: 5 })];
    vi.spyOn(api, "post").mockRejectedValueOnce(errorApi(409, "insufficient_stock", "Sin stock suficiente"));
    const { user } = await abrir();
    await datos(user);
    await elegir(user, /Retiro/);
    await user.click(efectivo());
    productos = [vigente({ stock: 2 })];
    await pagar(user);
    await waitFor(() => expect(useCartStore.getState().items[0]!.quantity).toBe(2));
  });
});
