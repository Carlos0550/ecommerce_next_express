import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AxiosError, AxiosHeaders } from "axios";
import { api } from "@/lib/api";
import { ResetConfirmForm } from "@/components/auth/reset-confirm-form";
import { renderConProviders } from "@/test/render-form";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function montar(cuenta: string | null) {
  renderConProviders(<ResetConfirmForm token="tok-123" cuenta={cuenta} />);
  return userEvent.setup();
}

async function completar(user: ReturnType<typeof userEvent.setup>, a: string, b: string) {
  if (a) await user.type(screen.getByLabelText("Contraseña nueva"), a);
  if (b) await user.type(screen.getByLabelText("Repetila"), b);
  await user.click(screen.getByRole("button", { name: "Guardar contraseña" }));
}

function errorDelBack(message: string, error: string) {
  return new AxiosError("Request failed", "ERR_BAD_REQUEST", undefined, undefined, {
    status: 400,
    statusText: "Bad Request",
    headers: {},
    config: { headers: new AxiosHeaders() },
    data: { ok: false, error, message },
  });
}

describe("ResetConfirmForm", () => {
  it.each([
    ["admin", "/admin/password/reset/confirm", "/admin/login"],
    ["cliente", "/shop/password/reset/confirm", "/login"],
    [null, "/shop/password/reset/confirm", "/login"],
    ["otra", "/shop/password/reset/confirm", "/login"],
  ])("cuenta %j confirma en %s y ofrece entrar por %s", async (cuenta, url, login) => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const user = montar(cuenta);
    await completar(user, "Nueva123", "Nueva123");
    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    expect(post).toHaveBeenCalledWith(url, { token: "tok-123", new_password: "Nueva123" });
    expect(await screen.findByText("Listo, ya podés entrar")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir a iniciar sesión" })).toHaveAttribute(
      "href",
      login
    );
    expect(screen.queryByRole("button", { name: "Guardar contraseña" })).not.toBeInTheDocument();
  });

  it("no llama a la red si la contraseña es débil y muestra la regla", async () => {
    const post = vi.spyOn(api, "post");
    const user = montar("cliente");
    await completar(user, "abc", "abc");
    expect(await screen.findByText("Mínimo 6 caracteres")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("no llama a la red si no coinciden", async () => {
    const post = vi.spyOn(api, "post");
    const user = montar("cliente");
    await completar(user, "Nueva123", "Nueva999");
    expect(await screen.findByText("Las contraseñas no coinciden")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("muestra el mensaje del back y deja el formulario", async () => {
    vi.spyOn(api, "post").mockRejectedValue(
      errorDelBack("El link de recuperación no es válido o venció", "invalid_reset_token")
    );
    const user = montar("admin");
    await completar(user, "Nueva123", "Nueva123");
    expect(await screen.findByText("El link de recuperación no es válido o venció")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Guardar contraseña" })).toBeInTheDocument();
    expect(screen.queryByText("Listo, ya podés entrar")).not.toBeInTheDocument();
  });
});
