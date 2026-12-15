import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AdminShell } from "@/components/admin/admin-shell";
import { useAuthStore } from "@/stores/auth.store";

const replace = vi.fn();
vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/banner",
  useRouter: () => ({ replace }),
}));

afterEach(() => {
  cleanup();
  replace.mockReset();
  document.body.style.overflow = "";
});

describe("AdminShell", () => {
  it("ofrece banner, cuentas bancarias y preguntas frecuentes en vez de Negocio", () => {
    render(<AdminShell title="Banner">contenido</AdminShell>);
    expect(screen.getByRole("link", { name: "Banner" })).toHaveAttribute("href", "/admin/banner");
    expect(screen.getByRole("link", { name: "Cuentas bancarias" })).toHaveAttribute(
      "href",
      "/admin/cuentas-bancarias",
    );
    expect(screen.getByRole("link", { name: "Preguntas frecuentes" })).toHaveAttribute(
      "href",
      "/admin/faq",
    );
    expect(screen.queryByRole("link", { name: "Negocio" })).not.toBeInTheDocument();
  });

  it("marca solo la sección actual", () => {
    render(<AdminShell title="Banner">contenido</AdminShell>);
    const activos = screen
      .getAllByRole("link")
      .filter((link) => link.className.includes("font-semibold"));
    expect(activos.map((link) => link.textContent)).toEqual(["Banner"]);
  });

  it("abre y cierra el menú en el celular", async () => {
    const user = userEvent.setup();
    render(
      <AdminShell title="Banner" subtitle="Detalle" actions={<button>Acción</button>}>
        contenido
      </AdminShell>,
    );
    expect(screen.getByText("Detalle")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Acción" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Abrir menú" }));
    expect(screen.getAllByRole("link", { name: "Banner" })).toHaveLength(2);
    expect(document.body.style.overflow).toBe("hidden");
    await user.click(screen.getAllByRole("button", { name: "Cerrar menú" })[1]!);
    expect(screen.getAllByRole("link", { name: "Banner" })).toHaveLength(1);
    expect(document.body.style.overflow).toBe("");
  });

  it("al salir cierra la sesión y va al login", async () => {
    const logout = vi.fn();
    const previo = useAuthStore.getState();
    useAuthStore.setState({ logout, user: { name: "Ana Paz" } as never });
    render(<AdminShell title="Banner">contenido</AdminShell>);
    expect(screen.getByText("AP")).toBeInTheDocument();
    await userEvent.setup().click(screen.getByTitle("Salir"));
    expect(logout).toHaveBeenCalledTimes(1);
    expect(replace).toHaveBeenCalledWith("/admin/login");
    useAuthStore.setState(previo, true);
  });
});
