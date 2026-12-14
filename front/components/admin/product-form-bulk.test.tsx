import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Toaster } from "sonner";
import { api } from "@/lib/api";
import { BulkProductForm, type BulkSubmitResult } from "@/components/admin/product-form-bulk";

const router = vi.hoisted(() => ({ push: vi.fn(), refresh: vi.fn(), back: vi.fn() }));

vi.mock("next/navigation", () => ({ useRouter: () => router }));

let client: QueryClient;
let invalidar: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  client = new QueryClient();
  invalidar = vi.spyOn(client, "invalidateQueries");
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: vi.fn(() => "blob:preview"),
    revokeObjectURL: vi.fn(),
  }));
  window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  router.back.mockReset();
});

function montar() {
  render(
    <QueryClientProvider client={client}>
      <BulkProductForm />
      <Toaster />
    </QueryClientProvider>,
  );
  return userEvent.setup();
}

function inputsDeArchivo() {
  return Array.from(document.querySelectorAll('input[type="file"]')) as HTMLInputElement[];
}

async function completarSlot(user: ReturnType<typeof userEvent.setup>, indice: number, titulo: string) {
  fireEvent.change(inputsDeArchivo()[indice]!, {
    target: { files: [new File(["x"], `${titulo}.png`, { type: "image/png" })] },
  });
  const tituloInput = screen.getAllByPlaceholderText("Título del producto")[indice]!;
  await waitFor(() => expect(tituloInput).toHaveFocus());
  await user.type(tituloInput, titulo);
  await user.type(screen.getAllByPlaceholderText("Precio")[indice]!, "1000");
}

function resultado(created: number, failed: number, message?: string): BulkSubmitResult {
  return {
    ok: failed === 0,
    created,
    failed,
    results: [
      ...Array.from({ length: created }, (_, i) => ({ index: i, status: "ok" as const, productId: `p${i}` })),
      ...Array.from({ length: failed }, (_, i) => ({ index: created + i, status: "error" as const, message })),
    ],
  };
}

describe("BulkProductForm", () => {
  it("al terminar con productos creados invalida la lista", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: resultado(1, 0) });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));

    expect(await screen.findByText("1 producto(s) creado(s)")).toBeInTheDocument();
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
    const [url, form] = post.mock.calls[0]!;
    expect(url).toBe("/products/bulk");
    expect(JSON.parse(String((form as FormData).get("slots")))).toEqual([
      { title: "Rubor", price: 1000, stock: 1 },
    ]);
  });

  it("con creados y fallidos invalida la lista y avisa", async () => {
    vi.spyOn(api, "post").mockResolvedValue({ data: resultado(1, 1, "Precio inválido") });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Agregar slot" }));
    await completarSlot(user, 1, "Base");
    await user.click(screen.getByRole("button", { name: "Subir 2 producto(s)" }));

    expect(await screen.findByText("1 creados, 1 con error")).toBeInTheDocument();
    expect(screen.getByText("Precio inválido")).toBeInTheDocument();
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it("con creados y fallidos sin mensaje usa la descripción genérica", async () => {
    vi.spyOn(api, "post").mockResolvedValue({ data: resultado(1, 1) });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));
    expect(await screen.findByText("Revisá el listado para más detalles.")).toBeInTheDocument();
  });

  it("si no se creó ninguno no invalida", async () => {
    vi.spyOn(api, "post").mockResolvedValue({ data: resultado(0, 1, "Sin imagen") });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));

    expect(await screen.findByText("No se pudo crear ningún producto")).toBeInTheDocument();
    expect(screen.getByText("Sin imagen")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("si no se creó ninguno y no hay mensaje usa la descripción genérica", async () => {
    vi.spyOn(api, "post").mockResolvedValue({ data: resultado(0, 1) });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));
    expect(await screen.findByText("Revisá los datos e intentá de nuevo.")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("si la carga falla no invalida y muestra el mensaje", async () => {
    vi.spyOn(api, "post").mockRejectedValue({ response: { data: { message: "Archivo muy grande" } } });
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));

    expect(await screen.findByText("Archivo muy grande")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("si la carga falla sin mensaje usa el genérico", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("red"));
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    await user.click(screen.getByRole("button", { name: "Subir 1 producto(s)" }));
    expect(await screen.findByText("No se pudo procesar la carga masiva")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("solo sube los slots completos y el botón espera a tener uno", async () => {
    const user = montar();
    expect(screen.getByRole("button", { name: "Subir 0 producto(s)" })).toBeDisabled();
    expect(screen.getByText("Cargá al menos un slot para continuar")).toBeInTheDocument();
    await completarSlot(user, 0, "Rubor");
    expect(screen.getByText("Se crearán 1 producto(s)")).toBeInTheDocument();
    expect(screen.getByText("Listo")).toBeInTheDocument();
  });

  it("permite quitar la imagen y eliminar un slot", async () => {
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    fireEvent.click(screen.getByTitle("Quitar imagen"));
    expect(screen.getByText("Subí una imagen")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Agregar slot" }));
    expect(screen.getByText("2 slot(s) · 0 listo(s) para subir")).toBeInTheDocument();
    fireEvent.click(screen.getAllByTitle("Eliminar slot")[1]!);
    expect(screen.getByText("1 slot(s) · 0 listo(s) para subir")).toBeInTheDocument();
  });

  it("reemplazar la imagen libera la vista previa anterior", async () => {
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    fireEvent.change(inputsDeArchivo()[0]!, {
      target: { files: [new File(["y"], "otra.png", { type: "image/png" })] },
    });
    expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:preview");
    fireEvent.change(inputsDeArchivo()[0]!, { target: { files: [] } });
    fireEvent.click(screen.getAllByTitle("Eliminar slot")[0]!);
    expect(screen.getByText("0 slot(s) · 0 listo(s) para subir")).toBeInTheDocument();
  });

  it("el botón de la imagen abre el selector de archivos", () => {
    montar();
    const input = inputsDeArchivo()[0]!;
    const click = vi.spyOn(input, "click");
    fireEvent.click(screen.getByText("Subí una imagen"));
    expect(click).toHaveBeenCalledTimes(1);
  });

  it("Cancelar vuelve atrás", async () => {
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.back).toHaveBeenCalledTimes(1);
  });

  it("editar el stock del slot actualiza si está listo", async () => {
    const user = montar();
    await completarSlot(user, 0, "Rubor");
    const stock = screen.getByLabelText("Stock");
    await user.clear(stock);
    expect(screen.queryByText("Listo")).not.toBeInTheDocument();
    await user.type(stock, "5");
    await waitFor(() => expect(screen.getByText("Listo")).toBeInTheDocument());
  });
});
