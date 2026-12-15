import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import CuentasBancariasPage from "./page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/cuentas-bancarias",
  useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const A = {
  id: "a",
  bank_name: "Banco A",
  account_holder: "Titular A",
  account_number: "111",
  alias: "alias.a",
  cbu: "0000000000000000000001",
};
const B = {
  id: "b",
  bank_name: "Banco B",
  account_holder: "Titular B",
  account_number: "222",
  alias: null,
  cbu: null,
};
const sinId = ({ id: _id, ...resto }: typeof A | typeof B) => resto;

function montar(accounts: unknown[]) {
  const get = vi.spyOn(api, "get").mockResolvedValue({ data: { accounts } });
  const put = vi
    .spyOn(api, "put")
    .mockImplementation(async (_url, body) => ({
      data: {
        accounts: (body as { accounts: object[] }).accounts.map((c, i) => ({ id: `n${i}`, ...c })),
      },
    }));
  renderConProviders(<CuentasBancariasPage />);
  return { get, put, user: userEvent.setup() };
}

async function completar(user: ReturnType<typeof userEvent.setup>, banco: string) {
  const dialogo = within(await screen.findByRole("dialog"));
  await user.type(dialogo.getByLabelText("Banco"), banco);
  await user.type(dialogo.getByLabelText("Titular"), "Titular Nuevo");
  await user.type(dialogo.getByLabelText("Nº cuenta"), "333");
  return dialogo;
}

describe("Cuentas bancarias", () => {
  it("lista las cuentas guardadas", async () => {
    const { get } = montar([A, B]);
    expect(await screen.findByText("Banco A")).toBeInTheDocument();
    expect(screen.getByText("Titular B")).toBeInTheDocument();
    expect(screen.getByText("alias.a")).toBeInTheDocument();
    expect(screen.getByText("CBU 0000000000000000000001")).toBeInTheDocument();
    expect(screen.getByText("Cta 222")).toBeInTheDocument();
    expect(get).toHaveBeenCalledWith("/bank-accounts");
  });

  it("agrega una cuenta al final y la guarda en el momento", async () => {
    const { put, user } = montar([A]);
    await screen.findByText("Banco A");
    await user.click(screen.getByRole("button", { name: "Agregar cuenta" }));
    const dialogo = await completar(user, "Banco C");
    await user.click(dialogo.getByRole("button", { name: "Agregar" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/bank-accounts", {
      accounts: [
        sinId(A),
        {
          bank_name: "Banco C",
          account_holder: "Titular Nuevo",
          account_number: "333",
          alias: null,
          cbu: null,
        },
      ],
    });
    expect(await screen.findByText("Banco C")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("ofrece cargar la primera cuenta si no hay ninguna", async () => {
    const { put, user } = montar([]);
    await user.click(await screen.findByRole("button", { name: "Agregar primera cuenta" }));
    const dialogo = await completar(user, "Banco C");
    await user.click(dialogo.getByRole("button", { name: "Agregar" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
  });

  it("no guarda una cuenta sin los datos obligatorios", async () => {
    const { put, user } = montar([]);
    await user.click(await screen.findByRole("button", { name: "Agregar primera cuenta" }));
    const dialogo = within(await screen.findByRole("dialog"));
    await user.click(dialogo.getByRole("button", { name: "Agregar" }));
    expect(await dialogo.findAllByText("Requerido")).toHaveLength(3);
    expect(put).not.toHaveBeenCalled();
  });

  it("edita solo la cuenta elegida", async () => {
    const { put, user } = montar([A, B]);
    await user.click(await screen.findByRole("button", { name: "Editar Banco A" }));
    const dialogo = within(await screen.findByRole("dialog"));
    const alias = dialogo.getByLabelText("Alias");
    expect(alias).toHaveValue("alias.a");
    await user.clear(alias);
    await user.type(alias, "alias.nuevo");
    await user.click(dialogo.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/bank-accounts", {
      accounts: [{ ...sinId(A), alias: "alias.nuevo" }, sinId(B)],
    });
  });

  it("pide confirmación antes de eliminar", async () => {
    const { put, user } = montar([A, B]);
    await user.click(await screen.findByRole("button", { name: "Eliminar Banco A" }));
    expect(put).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Cancelar" }));
    expect(put).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Eliminar Banco A" }));
    await user.click(await screen.findByRole("button", { name: "Eliminar" }));
    await waitFor(() => expect(put).toHaveBeenCalledWith("/bank-accounts", { accounts: [sinId(B)] }));
    await waitFor(() => expect(screen.queryByText("Titular A")).not.toBeInTheDocument());
  });

  it("si falla el guardado avisa, deja el formulario abierto y la lista como estaba", async () => {
    const { put, user } = montar([A]);
    put.mockRejectedValue(new Error("sin red"));
    await user.click(await screen.findByRole("button", { name: "Agregar cuenta" }));
    const dialogo = await completar(user, "Banco C");
    await user.click(dialogo.getByRole("button", { name: "Agregar" }));
    expect(await screen.findByText("sin red")).toBeInTheDocument();
    expect(dialogo.getByLabelText("Banco")).toHaveValue("Banco C");
    expect(screen.getByText("Banco A")).toBeInTheDocument();
  });

  it("si no se pudieron leer las cuentas no deja agregar, para no pisarlas", async () => {
    const get = vi.spyOn(api, "get").mockRejectedValue(new Error("caída"));
    renderConProviders(<CuentasBancariasPage />);
    expect(await screen.findByText("No pudimos cargar las cuentas.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Agregar/ })).not.toBeInTheDocument();
    get.mockResolvedValue({ data: { accounts: [A] } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByText("Banco A")).toBeInTheDocument();
  });
});
