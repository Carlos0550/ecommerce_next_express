import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import FaqPage from "./page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/faq",
  useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const F1 = { id: "f1", question: "¿Hacen envíos?", answer: "Sí.", position: 1, is_active: true };
const F2 = { id: "f2", question: "¿Hay mínimo?", answer: "No.", position: 2, is_active: false };

function montar(items: unknown[]) {
  const get = vi.spyOn(api, "get").mockResolvedValue({ data: { items } });
  renderConProviders(<FaqPage />);
  return { get, user: userEvent.setup() };
}

describe("Preguntas frecuentes", () => {
  it("lista las visibles y las ocultas", async () => {
    const { get } = montar([F1, F2]);
    expect(await screen.findByText("¿Hacen envíos?")).toBeInTheDocument();
    expect(screen.getByText("Visible")).toBeInTheDocument();
    expect(screen.getByText("Oculta")).toBeInTheDocument();
    expect(screen.getByText("2 preguntas frecuentes")).toBeInTheDocument();
    expect(get).toHaveBeenCalledWith("/faq/admin?page=1&limit=100");
  });

  it("valida y crea la primera pregunta", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: {} });
    const { user } = montar([]);
    await user.click(await screen.findByRole("button", { name: "Crear primera pregunta" }));
    const dialogo = within(await screen.findByRole("dialog"));
    await user.click(dialogo.getByRole("button", { name: "Crear" }));
    expect(await dialogo.findAllByText("Requerido")).toHaveLength(2);
    expect(post).not.toHaveBeenCalled();
    await user.type(dialogo.getByLabelText(/^Pregunta/), "¿Aceptan efectivo?");
    await user.type(dialogo.getByLabelText(/^Respuesta/), "Sí");
    await user.click(dialogo.getByRole("button", { name: "Crear" }));
    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    expect(post).toHaveBeenCalledWith("/faq", {
      question: "¿Aceptan efectivo?",
      answer: "Sí",
      position: 0,
      is_active: true,
    });
    expect(await screen.findByText("FAQ creada")).toBeInTheDocument();
  });

  it("edita la pregunta elegida", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: {} });
    const { user } = montar([F1]);
    await user.click(await screen.findByTitle("Editar"));
    const dialogo = within(await screen.findByRole("dialog"));
    await user.click(dialogo.getByLabelText("Visible en el shop"));
    await user.click(dialogo.getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/faq/f1", {
      question: F1.question,
      answer: F1.answer,
      position: 1,
      is_active: false,
    });
  });

  it("elimina recién después de confirmar, y avisa si falla", async () => {
    const borrar = vi
      .spyOn(api, "delete")
      .mockRejectedValueOnce(new Error("sin red"))
      .mockResolvedValueOnce({ data: {} });
    const { user } = montar([F1]);
    for (const mensaje of ["sin red", "FAQ eliminada"]) {
      await user.click(await screen.findByTitle("Eliminar"));
      const confirmacion = within(await screen.findByRole("dialog"));
      await user.click(confirmacion.getByRole("button", { name: "Eliminar" }));
      expect(await screen.findByText(mensaje)).toBeInTheDocument();
    }
    expect(borrar).toHaveBeenCalledWith("/faq/f1");
  });

  it("si falla el guardado avisa y conserva el formulario; cancelar lo cierra", async () => {
    vi.spyOn(api, "put").mockRejectedValue(new Error("no se pudo guardar"));
    const { user } = montar([F1]);
    await user.click(await screen.findByTitle("Editar"));
    const dialogo = within(await screen.findByRole("dialog"));
    await user.click(dialogo.getByRole("button", { name: "Guardar" }));
    expect(await screen.findByText("no se pudo guardar")).toBeInTheDocument();
    expect(dialogo.getByLabelText(/^Pregunta/)).toHaveValue(F1.question);
    await user.click(dialogo.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("«Nueva pregunta» abre el formulario vacío aunque antes se haya editado otra", async () => {
    const { user } = montar([F1]);
    await user.click(await screen.findByTitle("Editar"));
    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: "Nueva pregunta" }));
    const dialogo = within(await screen.findByRole("dialog"));
    expect(dialogo.getByLabelText(/^Pregunta/)).toHaveValue("");
    expect(dialogo.getByLabelText("Posición")).toHaveValue(0);
  });

  it("cancelar la eliminación no borra nada", async () => {
    const borrar = vi.spyOn(api, "delete");
    const { user } = montar([F1]);
    await user.click(await screen.findByTitle("Eliminar"));
    await user.click(await screen.findByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(borrar).not.toHaveBeenCalled();
  });
});
