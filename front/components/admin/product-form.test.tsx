import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { ProductForm } from "@/components/admin/product-form";
import type { Category, Product } from "@/lib/types";

const router = vi.hoisted(() => ({ push: vi.fn(), refresh: vi.fn(), back: vi.fn() }));

vi.mock("next/navigation", () => ({ useRouter: () => router }));

const categorias = [{ id: "c1", title: "Labiales" }] as unknown as Category[];

const productoExistente = {
  id: "p1",
  title: "Labial",
  price: 1500,
  stock: 3,
  category_id: "c1",
  sku: "LAB-1",
  images: ["https://s3.example.com/images/a.png", "https://s3.example.com/images/b.png"],
} as unknown as Product;

let client: QueryClient;
let invalidar: ReturnType<typeof vi.spyOn>;

beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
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
  router.push.mockReset();
  router.refresh.mockReset();
  router.back.mockReset();
});

function montar(props: Partial<React.ComponentProps<typeof ProductForm>> = {}) {
  render(
    <QueryClientProvider client={client}>
      <ProductForm product={productoExistente} categories={categorias} {...props} />
    </QueryClientProvider>,
  );
  return userEvent.setup();
}

function elegirImagen() {
  const input = document.querySelector('input[type="file"]') as HTMLInputElement;
  const file = new File(["x"], "foto.png", { type: "image/png" });
  fireEvent.change(input, { target: { files: [file] } });
  return file;
}

describe("ProductForm al editar", () => {
  it("invalida la lista y el producto editado", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin/products"));
    expect(put.mock.calls[0]![0]).toBe("/products/p1");
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["product", "p1"] });
    expect(invalidar.mock.invocationCallOrder[0]!).toBeLessThan(
      router.push.mock.invocationCallOrder[0]!,
    );
  });

  it("manda los datos editados y la categoría", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    const titulo = screen.getByPlaceholderText("Labial Matte Velvet");
    await user.clear(titulo);
    await user.type(titulo, "Labial nuevo");
    const precio = screen.getByPlaceholderText("Precio");
    await user.clear(precio);
    await user.type(precio, "2500");
    const stock = screen.getByPlaceholderText("24");
    await user.clear(stock);
    await user.type(stock, "4");
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    const form = put.mock.calls[0]![1] as FormData;
    expect(form.get("title")).toBe("Labial nuevo");
    expect(form.get("price")).toBe("2500");
    expect(form.get("stock")).toBe("4");
    expect(form.get("category_id")).toBe("c1");
  });

  it("no tiene campo SKU ni lo manda aunque el producto lo traiga", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    expect(screen.queryByPlaceholderText("LMV-013")).not.toBeInTheDocument();
    expect(screen.queryByText(/sku/i)).not.toBeInTheDocument();
    expect(screen.queryByDisplayValue("LAB-1")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect((put.mock.calls[0]![1] as FormData).has("sku")).toBe(false);
  });

  it("el placeholder del precio es Precio", () => {
    montar();
    expect(screen.getByPlaceholderText("Precio")).toBeInTheDocument();
    expect(screen.queryByPlaceholderText("8900")).not.toBeInTheDocument();
  });

  it("precio 0 es válido", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    const precio = screen.getByPlaceholderText("Precio");
    await user.clear(precio);
    await user.type(precio, "0");
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect((put.mock.calls[0]![1] as FormData).get("price")).toBe("0");
  });

  it("no ofrece crear ni recuperar borradores", () => {
    montar();
    expect(screen.queryByRole("button", { name: "Crear producto" })).not.toBeInTheDocument();
    expect(screen.queryByText(/borrador/i)).not.toBeInTheDocument();
  });

  it("manda las imágenes que quedan y las que se quitaron", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    fireEvent.click(screen.getAllByTitle("Quitar")[0]!);
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    const form = put.mock.calls[0]![1] as FormData;
    expect(JSON.parse(String(form.get("existingImageUrls")))).toEqual([
      "https://s3.example.com/images/b.png",
    ]);
    expect(JSON.parse(String(form.get("deletedImageUrls")))).toEqual([
      "https://s3.example.com/images/a.png",
    ]);
  });

  it("manda las imágenes nuevas", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    const file = elegirImagen();
    expect(screen.getByText("1 archivo(s) nuevo(s) listo(s) para subir")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect((put.mock.calls[0]![1] as FormData).get("productImages")).toBe(file);
  });

  it("sin ninguna imagen no guarda ni invalida", async () => {
    const put = vi.spyOn(api, "put");
    const user = montar({
      product: { ...productoExistente, images: [{ url: "https://s3.example.com/images/a.png" }] } as unknown as Product,
    });
    fireEvent.click(screen.getByTitle("Quitar"));
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(await screen.findByText("Subí al menos una imagen")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("con el título vacío no llama a la red", async () => {
    const put = vi.spyOn(api, "put");
    const user = montar();
    await user.clear(screen.getByPlaceholderText("Labial Matte Velvet"));
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(document.querySelectorAll(".text-\\[var\\(--color-danger\\)\\]").length).toBeGreaterThan(0));
    expect(put).not.toHaveBeenCalled();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("si el guardado falla muestra el mensaje y no invalida ni navega", async () => {
    vi.spyOn(api, "put").mockRejectedValue({ response: { data: { message: "Categoría no encontrada" } } });
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(await screen.findByText("Categoría no encontrada")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(window.scrollTo).toHaveBeenCalled();
  });

  it("si el error no trae mensaje usa el genérico", async () => {
    vi.spyOn(api, "put").mockRejectedValue(new Error("red"));
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(await screen.findByText("No se pudo guardar el producto")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("Cancelar vuelve atrás", async () => {
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.back).toHaveBeenCalledTimes(1);
  });

  it("acepta un producto sin precio, stock ni imágenes cargadas", () => {
    montar({ product: { id: "p2", title: "Sin datos" } as unknown as Product });
    expect(screen.getByPlaceholderText("Labial Matte Velvet")).toHaveValue("Sin datos");
    expect(screen.getByText("Subí una nueva imagen")).toBeInTheDocument();
  });

  it("usa la redirección indicada", async () => {
    vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ onSuccessRedirect: "/admin" });
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin"));
  });

  it("sin categoría no manda category_id", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ product: { ...productoExistente, category_id: undefined } as unknown as Product });
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect((put.mock.calls[0]![1] as FormData).has("category_id")).toBe(false);
  });

  it("elegir otra categoría la manda", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ product: { ...productoExistente, category_id: undefined } as unknown as Product });
    await user.selectOptions(screen.getByRole("combobox"), "c1");
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect((put.mock.calls[0]![1] as FormData).get("category_id")).toBe("c1");
  });

  it("acepta imágenes como objeto con url y descarta las vacías", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({
      product: { ...productoExistente, images: [{ url: "https://s3.example.com/images/a.png" }, {}] } as unknown as Product,
    });
    expect(screen.getAllByTitle("Quitar")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(JSON.parse(String((put.mock.calls[0]![1] as FormData).get("existingImageUrls")))).toEqual([
      "https://s3.example.com/images/a.png",
    ]);
  });

  it("mientras guarda deshabilita el botón y muestra Guardando", async () => {
    let fin: (v: unknown) => void = () => {};
    vi.spyOn(api, "put").mockReturnValue(new Promise((r) => { fin = r; }) as never);
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    const boton = await screen.findByRole("button", { name: "Guardando…" });
    expect(boton).toBeDisabled();
    fin({ data: { ok: true } });
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("elegir y luego vaciar la selección de archivos limpia las nuevas", () => {
    montar();
    elegirImagen();
    expect(screen.getByText("1 archivo(s) nuevo(s) listo(s) para subir")).toBeInTheDocument();
    const input = document.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, { target: { files: [] } });
    expect(screen.queryByText("1 archivo(s) nuevo(s) listo(s) para subir")).not.toBeInTheDocument();
  });
});
