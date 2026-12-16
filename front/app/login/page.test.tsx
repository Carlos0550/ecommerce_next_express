import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import { useAuthStore } from "@/stores/auth.store";
import { useCartStore } from "@/stores/cart.store";
import LoginPage from "./page";

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});
beforeEach(() => {
  push.mockReset();
  useAuthStore.setState({ token: null, user: null } as never);
  useCartStore.setState({ items: [] } as never);
});

async function ingresar() {
  renderConProviders(<LoginPage />);
  const user = userEvent.setup();
  await user.type(screen.getByLabelText("Email"), "ana@cliente.test");
  await user.type(screen.getByLabelText("Contraseña"), "Secreta123");
  await user.click(screen.getByRole("button", { name: /Ingresar/ }));
}

describe("Ingreso de clientas", () => {
  it("muestra los enlaces a registro, recupero y tienda", () => {
    renderConProviders(<LoginPage />);
    expect(screen.getByRole("link", { name: "Registrate" })).toHaveAttribute("href", "/register");
    expect(screen.getByRole("link", { name: "¿Olvidaste tu contraseña?" })).toHaveAttribute("href", "/recuperar");
    expect(screen.getByRole("link", { name: /Ir a la tienda/ })).toHaveAttribute("href", "/");
  });

  it("pide los datos antes de enviar", async () => {
    const post = vi.spyOn(api, "post");
    renderConProviders(<LoginPage />);
    await userEvent.setup().click(screen.getByRole("button", { name: /Ingresar/ }));
    expect(await screen.findByText("Email inválido")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("el botón Ver muestra la contraseña", async () => {
    renderConProviders(<LoginPage />);
    const user = userEvent.setup();
    expect(screen.getByLabelText("Contraseña")).toHaveAttribute("type", "password");
    await user.click(screen.getByRole("button", { name: "Ver" }));
    expect(screen.getByLabelText("Contraseña")).toHaveAttribute("type", "text");
  });

  it("al ingresar pasa el carrito sin los productos no disponibles y lo vacía", async () => {
    useCartStore.setState({
      items: [
        { product_id: 1, title: "A", price: 1, quantity: 2 },
        { product_id: 2, title: "B", price: 1, quantity: 1, unavailable: true },
      ],
    } as never);
    const post = vi.spyOn(api, "post").mockImplementation(async (url) =>
      url === "/shop/login" ? { data: { token: "t", user: { name: "Ana", role: "CUSTOMER" } } } : { data: {} },
    );
    await ingresar();
    await waitFor(() => expect(push).toHaveBeenCalledWith("/account"));
    expect(post).toHaveBeenCalledWith("/cart/merge", { items: [{ product_id: 1, quantity: 2 }] });
    expect(useCartStore.getState().items).toEqual([]);
    expect(useAuthStore.getState().token).toBe("t");
  });

  it("si solo hay productos no disponibles no llama a /cart/merge", async () => {
    useCartStore.setState({ items: [{ product_id: 2, title: "B", price: 1, quantity: 1, unavailable: true }] } as never);
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { token: "t", user: { name: "Ana" } } });
    await ingresar();
    await waitFor(() => expect(push).toHaveBeenCalled());
    expect(post).toHaveBeenCalledTimes(1);
  });

  it("si falla el merge igual ingresa y conserva el carrito", async () => {
    useCartStore.setState({ items: [{ product_id: 1, title: "A", price: 1, quantity: 1 }] } as never);
    vi.spyOn(api, "post").mockImplementation(async (url) => {
      if (url === "/shop/login") return { data: { token: "t", user: { name: "Ana" } } };
      throw new Error("merge");
    });
    await ingresar();
    await waitFor(() => expect(push).toHaveBeenCalledWith("/account"));
    expect(useCartStore.getState().items).toHaveLength(1);
  });

  it("con credenciales malas avisa y no ingresa", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("Credenciales inválidas"));
    await ingresar();
    expect(await screen.findByText("Credenciales inválidas")).toBeInTheDocument();
    expect(push).not.toHaveBeenCalled();
  });
});
