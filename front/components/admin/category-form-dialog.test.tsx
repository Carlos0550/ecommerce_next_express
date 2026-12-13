import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { AxiosError, AxiosHeaders } from "axios";
import { api } from "@/lib/api";
import { CategoryFormDialog } from "@/components/admin/category-form-dialog";
import { renderConProviders } from "@/test/render-form";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function montar(props: Partial<React.ComponentProps<typeof CategoryFormDialog>> = {}) {
  const onClose = vi.fn();
  renderConProviders(<CategoryFormDialog open onClose={onClose} {...props} />);
  return { onClose, user: userEvent.setup() };
}

describe("CategoryFormDialog con zodResolver", () => {
  it("muestra 'Requerido' y no llama a la red al enviar vacío", async () => {
    const post = vi.spyOn(api, "post");
    const { user } = montar();
    await user.click(screen.getByRole("button", { name: "Crear" }));
    expect(await screen.findByText("Requerido")).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
  });

  it("no valida el nombre antes de enviar", () => {
    montar();
    expect(screen.queryByText("Requerido")).not.toBeInTheDocument();
  });

  it("envía el título al borde como multipart y muestra el toast de creación", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const { user, onClose } = montar();
    await user.type(screen.getByPlaceholderText("Labiales"), "Labiales");
    await user.click(screen.getByRole("button", { name: "Crear" }));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    const [url, form, config] = post.mock.calls[0]!;
    expect(url).toBe("/products/categories");
    expect(form).toBeInstanceOf(FormData);
    expect((form as FormData).get("title")).toBe("Labiales");
    expect((form as FormData).has("slug")).toBe(false);
    expect(config).toEqual({ headers: { "Content-Type": "multipart/form-data" } });
    expect(await screen.findByText("Categoría creada")).toBeInTheDocument();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("envía el slug cuando se completa", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: {} });
    const { user } = montar();
    await user.type(screen.getByPlaceholderText("Labiales"), "Labiales");
    await user.type(screen.getByPlaceholderText("labiales"), "mis-labiales");
    await user.click(screen.getByRole("button", { name: "Crear" }));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    const form = post.mock.calls[0]![1] as FormData;
    expect(form.get("slug")).toBe("mis-labiales");
  });

  it("al editar precarga los valores, usa PUT y muestra el toast de actualización", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: {} });
    const { user } = montar({
      category: { id: 7, title: "Gloss", slug: "gloss" },
    });
    expect(screen.getByPlaceholderText("Labiales")).toHaveValue("Gloss");
    expect(screen.getByPlaceholderText("labiales")).toHaveValue("gloss");
    await user.click(screen.getByRole("button", { name: "Guardar" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put.mock.calls[0]![0]).toBe("/products/categories/7");
    expect((put.mock.calls[0]![1] as FormData).get("title")).toBe("Gloss");
    expect(await screen.findByText("Categoría actualizada")).toBeInTheDocument();
  });

  it("muestra el mensaje del servidor en un toast de error y no cierra", async () => {
    const error = new AxiosError("falló", "ERR_BAD_REQUEST", undefined, undefined, {
      status: 400,
      statusText: "Bad Request",
      headers: {},
      config: { headers: new AxiosHeaders() },
      data: { message: "Ya existe una categoría con ese nombre" },
    });
    vi.spyOn(api, "post").mockRejectedValue(error);
    const { user, onClose } = montar();
    await user.type(screen.getByPlaceholderText("Labiales"), "Labiales");
    await user.click(screen.getByRole("button", { name: "Crear" }));

    expect(
      await screen.findByText("Ya existe una categoría con ese nombre")
    ).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });
});
