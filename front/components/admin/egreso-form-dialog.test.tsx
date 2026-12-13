import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { EgresoFormDialog } from "@/components/admin/egreso-form-dialog";
import { renderConProviders } from "@/test/render-form";
import type { Egreso, EgresoCategory } from "@/lib/types";

const categorias: EgresoCategory[] = [
  { id: "c1", title: "Servicios", is_active: true },
  { id: "c2", title: "Sueldos", is_active: true },
];

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function montar(props: Partial<React.ComponentProps<typeof EgresoFormDialog>> = {}) {
  const onClose = vi.fn();
  const { container } = renderConProviders(
    <EgresoFormDialog open onClose={onClose} categories={categorias} {...props} />
  );
  return { onClose, container, user: userEvent.setup() };
}

const campo = {
  titulo: () => screen.getByPlaceholderText("Pago de alquiler, Sueldo Ana, etc."),
  monto: () => screen.getByPlaceholderText("0.00"),
  fecha: () => document.querySelector<HTMLInputElement>("input[type=date]")!,
  categoria: () => screen.getAllByRole("combobox")[0]!,
  metodo: () => screen.getAllByRole("combobox")[1]!,
  descripcion: () => screen.getByPlaceholderText("Notas adicionales"),
};

describe("EgresoFormDialog con zodResolver", () => {
  it("muestra los mensajes del schema y no llama a la red al enviar vacío", async () => {
    const post = vi.spyOn(api, "post");
    const { user } = montar();
    await user.click(screen.getByRole("button", { name: "Crear" }));

    expect(await screen.findByText("Requerido")).toBeInTheDocument();
    expect(screen.getByText("Monto debe ser mayor a 0")).toBeInTheDocument();
    expect(screen.getByText("Elegí una categoría")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("muestra 'Fecha inválida' cuando la fecha queda vacía", async () => {
    const post = vi.spyOn(api, "post");
    const { user } = montar();
    fireEvent.change(campo.fecha(), { target: { value: "" } });
    await user.click(screen.getByRole("button", { name: "Crear" }));

    expect(await screen.findByText("Fecha inválida")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("envía al borde los valores transformados y muestra el toast de creación", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const { user, onClose } = montar();
    await user.type(campo.titulo(), "Alquiler");
    fireEvent.change(campo.monto(), { target: { value: "1500.5" } });
    fireEvent.change(campo.fecha(), { target: { value: "2026-03-09" } });
    await user.selectOptions(campo.categoria(), "c2");
    await user.selectOptions(campo.metodo(), "TRANSFERENCIA");
    await user.type(campo.descripcion(), "  marzo  ");
    await user.click(screen.getByRole("button", { name: "Crear" }));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    expect(post).toHaveBeenCalledWith("/egresos/save", {
      title: "Alquiler",
      description: "marzo",
      amount: 1500.5,
      payment_method: "TRANSFERENCIA",
      category_id: "c2",
      egreso_date: "2026-03-09",
    });
    expect(await screen.findByText("Egreso creado")).toBeInTheDocument();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("omite la descripción cuando son solo espacios", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: {} });
    const { user } = montar();
    await user.type(campo.titulo(), "Luz");
    fireEvent.change(campo.monto(), { target: { value: "10" } });
    fireEvent.change(campo.fecha(), { target: { value: "2026-01-02" } });
    await user.selectOptions(campo.categoria(), "c1");
    await user.type(campo.descripcion(), "   ");
    await user.click(screen.getByRole("button", { name: "Crear" }));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    expect(post.mock.calls[0]![1]).toEqual({
      title: "Luz",
      description: undefined,
      amount: 10,
      payment_method: "EFECTIVO",
      category_id: "c1",
      egreso_date: "2026-01-02",
    });
  });

  it("al editar precarga los valores, usa PUT y muestra el toast de actualización", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: {} });
    const egreso: Egreso = {
      id: "e9",
      title: "Internet",
      description: null,
      amount: "2500.75",
      payment_method: "QR",
      categoryId: "c1",
      egreso_date: "2026-02-20T00:00:00.000Z",
      created_at: "2026-02-20T00:00:00.000Z",
    };
    const { user } = montar({ egreso });
    expect(campo.titulo()).toHaveValue("Internet");
    expect(campo.monto()).toHaveValue(2500.75);
    expect(campo.fecha()).toHaveValue("2026-02-20");
    await user.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/egresos/e9", {
      title: "Internet",
      description: undefined,
      amount: 2500.75,
      payment_method: "QR",
      category_id: "c1",
      egreso_date: "2026-02-20",
    });
    expect(await screen.findByText("Egreso actualizado")).toBeInTheDocument();
  });
});
