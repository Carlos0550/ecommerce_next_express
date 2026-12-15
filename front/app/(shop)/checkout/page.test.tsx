import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import { useAuthStore } from "@/stores/auth.store";
import { useCartStore } from "@/stores/cart.store";
import CheckoutPage from "./page";

const push = vi.fn();
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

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

beforeEach(() => {
  push.mockReset();
  useAuthStore.setState({ token: null, user: null } as never);
  useCartStore.setState({
    items: [{ product_id: "p1", title: "Labial", price: 100, quantity: 1 }],
  } as never);
});

describe("Checkout: datos para transferencia", () => {
  it("muestra las cuentas guardadas en la base", async () => {
    const get = vi.spyOn(api, "get").mockResolvedValue({ data: { accounts: [CUENTA] } });
    renderConProviders(<CheckoutPage />);
    expect(await screen.findByText("alias.a")).toBeInTheDocument();
    expect(screen.getByText("0000000000000000000001")).toBeInTheDocument();
    expect(screen.getByText("CBU/Alias disponibles")).toBeInTheDocument();
    expect(get).toHaveBeenCalledWith("/bank-accounts");
  });

  it("mientras cargan no dice que falten", () => {
    vi.spyOn(api, "get").mockReturnValue(new Promise(() => undefined));
    renderConProviders(<CheckoutPage />);
    expect(screen.getByText("Cargando datos para transferencia…")).toBeInTheDocument();
    expect(screen.queryByText(/aún no cargó datos bancarios/)).not.toBeInTheDocument();
    expect(screen.queryByText("No disponible")).not.toBeInTheDocument();
  });

  it("sin cuentas cargadas lo avisa", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: { accounts: [] } });
    renderConProviders(<CheckoutPage />);
    expect(await screen.findByText(/aún no cargó datos bancarios/)).toBeInTheDocument();
    expect(screen.getByText("No disponible")).toBeInTheDocument();
  });

  it("si falla la carga permite reintentar", async () => {
    const get = vi.spyOn(api, "get").mockRejectedValueOnce(new Error("caída"));
    get.mockResolvedValue({ data: { accounts: [CUENTA] } });
    renderConProviders(<CheckoutPage />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Reintentar" }));
    await waitFor(() => expect(screen.getByText("alias.a")).toBeInTheDocument());
  });
});

describe("Checkout: envío de la orden", () => {
  const ORDEN = {
    items: [{ product_id: "p1", quantity: 1 }],
    customer: {
      name: "Ana Paz",
      phone: "",
      street: "Calle 123",
      city: "Candelaria",
      postal_code: "3308",
      email: "ana@cliente.test",
    },
  };

  async function completar() {
    vi.spyOn(api, "get").mockResolvedValue({ data: { accounts: [CUENTA] } });
    const { container } = renderConProviders(<CheckoutPage />);
    const user = userEvent.setup();
    await screen.findByText("alias.a");
    await user.type(screen.getByLabelText("Nombre completo"), ORDEN.customer.name);
    await user.type(screen.getByLabelText(/Dirección|Calle/), ORDEN.customer.street);
    await user.type(screen.getByLabelText("Ciudad"), ORDEN.customer.city);
    await user.type(screen.getByLabelText("Código postal"), ORDEN.customer.postal_code);
    await user.type(screen.getByLabelText("Email"), ORDEN.customer.email);
    const archivo = container.querySelector<HTMLInputElement>('input[type="file"]')!;
    return { user, archivo, form: container.querySelector("form")! };
  }

  it("por transferencia crea la orden y sube el comprobante", async () => {
    const post = vi
      .spyOn(api, "post")
      .mockResolvedValueOnce({ data: { order_id: "o1" } })
      .mockResolvedValueOnce({ data: {} });
    const { user, archivo, form } = await completar();
    const comprobante = new File(["x"], "pago.png", { type: "image/png" });
    await user.upload(archivo, comprobante);
    expect(screen.getByText("Archivo: pago.png")).toBeInTheDocument();
    fireEvent.submit(form);
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(post.mock.calls[0]).toEqual([
      "/orders/create",
      { ...ORDEN, payment_method: "TRANSFERENCIA" },
    ]);
    expect(post.mock.calls[1]![0]).toBe("/orders/o1/receipt");
    expect((post.mock.calls[1]![1] as FormData).get("file")).toBe(comprobante);
    expect(useCartStore.getState().items).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Volver a la tienda" }));
    expect(push).toHaveBeenCalledWith("/");
  });

  it("por transferencia sin comprobante no crea la orden", async () => {
    const post = vi.spyOn(api, "post");
    const { form } = await completar();
    fireEvent.submit(form);
    expect(
      await screen.findByText("Tenés que adjuntar el comprobante de transferencia"),
    ).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("en efectivo no pide comprobante ni muestra cuentas", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { order_id: "o1" } });
    const { user } = await completar();
    await user.click(screen.getByRole("button", { name: /Efectivo/ }));
    expect(screen.queryByText("alias.a")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Pagar/ }));
    expect(await screen.findByText("¡Gracias por tu compra!")).toBeInTheDocument();
    expect(post).toHaveBeenCalledTimes(1);
    expect(post).toHaveBeenCalledWith("/orders/create", { ...ORDEN, payment_method: "EFECTIVO" });
  });

  it("si la API falla avisa y conserva el carrito", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("sin stock"));
    const { user } = await completar();
    await user.click(screen.getByRole("button", { name: /Efectivo/ }));
    await user.click(screen.getByRole("button", { name: /Pagar/ }));
    expect(await screen.findByText("sin stock")).toBeInTheDocument();
    expect(useCartStore.getState().items).toHaveLength(1);
  });

  it("marca los datos obligatorios que faltan", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: { accounts: [] } });
    const { container } = renderConProviders(<CheckoutPage />);
    fireEvent.submit(container.querySelector("form")!);
    expect(await screen.findAllByText("Requerido")).toHaveLength(4);
    expect(screen.getByText("Email inválido")).toBeInTheDocument();
  });

  it("con sesión iniciada completa los datos del cliente", async () => {
    useAuthStore.setState({ token: "t", user: { name: "Vieja" } } as never);
    vi.spyOn(api, "get").mockImplementation(async (url) =>
      url === "/profile/me"
        ? {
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
          }
        : { data: { accounts: [] } },
    );
    renderConProviders(<CheckoutPage />);
    await waitFor(() => expect(screen.getByLabelText("Ciudad")).toHaveValue("Candelaria"));
    expect(screen.getByLabelText("Nombre completo")).toHaveValue("Ana Paz");
    expect(screen.getByLabelText("Teléfono")).toHaveValue("123");
  });

  it("con el carrito vacío ofrece volver a los productos", () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: { accounts: [] } });
    useCartStore.setState({ items: [] } as never);
    renderConProviders(<CheckoutPage />);
    expect(screen.getByRole("link", { name: "Ver productos" })).toHaveAttribute("href", "/");
  });
});
