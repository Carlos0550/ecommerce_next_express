import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Suspense } from "react";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import RecuperarPage from "./page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

async function pintar(search: Record<string, string | string[]> = {}) {
  const promesa = Promise.resolve(search);
  await act(async () => {
    renderConProviders(
      <Suspense fallback={null}>
        <RecuperarPage searchParams={promesa} />
      </Suspense>,
    );
    await promesa;
  });
}

describe("Recuperar acceso", () => {
  it("una clienta pide el link y ve la confirmación", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: {} });
    await pintar();
    const user = userEvent.setup();
    expect(screen.getAllByRole("link", { name: /Volver/ })[0]).toHaveAttribute("href", "/login");
    await user.type(screen.getByLabelText(/Email/), "ana@cliente.test");
    await user.click(screen.getByRole("button", { name: /Enviar/ }));
    expect(post).toHaveBeenCalledWith("/shop/password/reset", { email: "ana@cliente.test" });
    expect(await screen.findByText(/Revisá tu correo|enviamos/i)).toBeInTheDocument();
  });

  it("una admin usa el recupero del panel", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: {} });
    await pintar({ cuenta: "admin" });
    const user = userEvent.setup();
    expect(screen.getAllByRole("link", { name: /Volver/ })[0]).toHaveAttribute("href", "/admin/login");
    await user.type(screen.getByLabelText(/Email/), "admin@cinnamon.test");
    await user.click(screen.getByRole("button", { name: /Enviar/ }));
    expect(post).toHaveBeenCalledWith("/admin/password/reset", { email: "admin@cinnamon.test" });
  });

  it("se puede cambiar de tipo de cuenta", async () => {
    await pintar();
    await userEvent.setup().click(screen.getByRole("button", { name: "Soy admin" }));
    expect(screen.getAllByRole("link", { name: /Volver/ })[0]).toHaveAttribute("href", "/admin/login");
  });

  it("si falla avisa", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("No pudimos enviar"));
    await pintar();
    const user = userEvent.setup();
    await user.type(screen.getByLabelText(/Email/), "ana@cliente.test");
    await user.click(screen.getByRole("button", { name: /Enviar/ }));
    expect(await screen.findByText("No pudimos enviar")).toBeInTheDocument();
  });

  it("con un token muestra el formulario de contraseña nueva", async () => {
    await pintar({ token: ["abc"] });
    expect(screen.queryByText("¿Olvidaste tu contraseña?")).not.toBeInTheDocument();
    expect(screen.getAllByLabelText(/contraseña/i).length).toBeGreaterThan(0);
  });
});

describe("Recuperar acceso: estados", () => {
  it("con un email inválido lo marca y no envía", async () => {
    const post = vi.spyOn(api, "post");
    await pintar();
    const user = userEvent.setup();
    await user.type(screen.getByLabelText(/Email/), "mal");
    fireEvent.submit(screen.getByLabelText(/Email/).closest("form")!);
    expect(await screen.findByText("Email inválido")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("mientras envía lo dice y bloquea el botón", async () => {
    vi.spyOn(api, "post").mockReturnValue(new Promise(() => undefined));
    await pintar();
    const user = userEvent.setup();
    await user.type(screen.getByLabelText(/Email/), "ana@cliente.test");
    await user.click(screen.getByRole("button", { name: /Enviar/ }));
    expect(await screen.findByRole("button", { name: /Enviando/ })).toBeDisabled();
  });
});
