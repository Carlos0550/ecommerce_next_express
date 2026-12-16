import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderConProviders } from "@/test/render-form";
import { BankDataDisplay } from "@/components/shop/bank-data-display";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const cuenta = { id: "a", bank_name: "Banco A", account_holder: "Titular A", account_number: "111", alias: "alias.a", cbu: "0001" };

describe("BankDataDisplay", () => {
  it.each([[null], [undefined], [[]], [[{ bank_name: "", account_holder: "", account_number: "", alias: "", cbu: "" }]]])(
    "sin cuentas útiles (%j) lo avisa",
    (accounts) => {
      renderConProviders(<BankDataDisplay accounts={accounts as never} />);
      expect(screen.getByText(/aún no cargó datos bancarios/)).toBeInTheDocument();
    },
  );

  it("muestra todos los datos de la cuenta", () => {
    renderConProviders(<BankDataDisplay accounts={[cuenta]} />);
    for (const t of ["Banco A", "Titular A", "0001", "alias.a", "111"]) expect(screen.getByText(t)).toBeInTheDocument();
  });

  it("solo con el alias muestra Banco por defecto y no los demás datos", () => {
    renderConProviders(<BankDataDisplay accounts={[{ alias: "solo.alias" } as never]} />);
    expect(screen.getByText("Banco", { selector: "b" })).toBeInTheDocument();
    expect(screen.queryByText("Titular")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copiar CBU" })).not.toBeInTheDocument();
  });

  it("copia al portapapeles y lo confirma", async () => {
    const user = userEvent.setup();
    const copiar = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
    renderConProviders(<BankDataDisplay accounts={[cuenta]} />);
    await user.click(screen.getByRole("button", { name: "Copiar Alias" }));
    expect(copiar).toHaveBeenCalledWith("alias.a");
    expect(await screen.findByText("Alias copiado")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar Alias" })).toHaveTextContent("Copiado");
  });

  it("si no puede copiar avisa", async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("denegado"));
    renderConProviders(<BankDataDisplay accounts={[cuenta]} />);
    await user.click(screen.getByRole("button", { name: "Copiar CBU" }));
    expect(await screen.findByText("No pudimos copiar al portapapeles")).toBeInTheDocument();
  });
});
