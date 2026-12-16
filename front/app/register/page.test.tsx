import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import { useAuthStore } from "@/stores/auth.store";
import RegisterPage from "./page";

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});
beforeEach(() => {
  push.mockReset();
  useAuthStore.setState({ token: null, user: null } as never);
});

describe("Registro de clientas", () => {
  it("crea la cuenta y lleva a Mi cuenta", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { token: "t", user: { name: "Ana" } } });
    renderConProviders(<RegisterPage />);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Nombre"), "Ana Paz");
    await user.type(screen.getByLabelText("Email"), "ana@cliente.test");
    await user.type(screen.getByLabelText("Contraseña"), "Secreta123");
    await user.click(screen.getByRole("button", { name: /Crear cuenta/ }));
    await waitFor(() => expect(push).toHaveBeenCalledWith("/account"));
    expect(post).toHaveBeenCalledWith("/shop/register", { name: "Ana Paz", email: "ana@cliente.test", password: "Secreta123" });
    expect(useAuthStore.getState().token).toBe("t");
  });

  it("valida antes de enviar", async () => {
    const post = vi.spyOn(api, "post");
    renderConProviders(<RegisterPage />);
    await userEvent.setup().click(screen.getByRole("button", { name: /Crear cuenta/ }));
    expect(await screen.findByText("Email inválido")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("si la API falla avisa", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("Email ya registrado"));
    renderConProviders(<RegisterPage />);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Nombre"), "Ana Paz");
    await user.type(screen.getByLabelText("Email"), "ana@cliente.test");
    await user.type(screen.getByLabelText("Contraseña"), "Secreta123");
    await user.click(screen.getByRole("button", { name: /Crear cuenta/ }));
    expect(await screen.findByText("Email ya registrado")).toBeInTheDocument();
    expect(push).not.toHaveBeenCalled();
  });

  it("enlaza a ingreso y a la tienda", () => {
    renderConProviders(<RegisterPage />);
    expect(screen.getByRole("link", { name: "Ingresá" })).toHaveAttribute("href", "/login");
    expect(screen.getByRole("link", { name: /Ir a la tienda/ })).toHaveAttribute("href", "/");
  });
});

describe("Registro: envío en curso", () => {
  it("mientras crea la cuenta lo dice y bloquea el botón", async () => {
    vi.spyOn(api, "post").mockReturnValue(new Promise(() => undefined));
    renderConProviders(<RegisterPage />);
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Nombre"), "Ana Paz");
    await user.type(screen.getByLabelText("Email"), "ana@cliente.test");
    await user.type(screen.getByLabelText("Contraseña"), "Secreta123");
    await user.click(screen.getByRole("button", { name: /Crear cuenta/ }));
    expect(await screen.findByRole("button", { name: /Creando cuenta/ })).toBeDisabled();
  });
});
