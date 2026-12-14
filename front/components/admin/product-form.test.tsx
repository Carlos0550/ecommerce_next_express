import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { ProductForm, type ProductDraftSeed } from "@/components/admin/product-form";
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
      <ProductForm mode="create" categories={categorias} {...props} />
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

async function completar(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByPlaceholderText("Labial Matte Velvet"), "Labial nuevo");
  await user.type(screen.getByPlaceholderText("8900"), "2500");
  await user.type(screen.getByPlaceholderText("24"), "4");
}

describe("ProductForm al crear", () => {
  it("invalida la lista de productos antes de volver a ella", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    const file = elegirImagen();
    await completar(user);
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin/products"));
    expect(post).toHaveBeenCalledTimes(1);
    const [url, form] = post.mock.calls[0]!;
    expect(url).toBe("/products/save-product");
    expect((form as FormData).get("title")).toBe("Labial nuevo");
    expect((form as FormData).get("price")).toBe("2500");
    expect((form as FormData).get("stock")).toBe("4");
    expect((form as FormData).get("productImages")).toBe(file);
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
    expect(invalidar.mock.invocationCallOrder[0]!).toBeLessThan(
      router.push.mock.invocationCallOrder[0]!,
    );
    expect(screen.getByText("1 archivo(s) nuevo(s) listo(s) para subir")).toBeInTheDocument();
  });

  it("manda categoría y SKU cuando se completan", async () => {
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const user = montar();
    elegirImagen();
    await completar(user);
    await user.selectOptions(screen.getByRole("combobox"), "c1");
    await user.type(screen.getByPlaceholderText("LMV-013"), "SKU-9");
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    await waitFor(() => expect(post).toHaveBeenCalledTimes(1));
    const form = post.mock.calls[0]![1] as FormData;
    expect(form.get("category_id")).toBe("c1");
    expect(form.get("sku")).toBe("SKU-9");
  });

  it("sin imagen no llama a la red ni invalida", async () => {
    const post = vi.spyOn(api, "post");
    const user = montar();
    await completar(user);
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    expect(
      await screen.findByText("Subí al menos una imagen para crear el producto"),
    ).toBeInTheDocument();
    expect(post).not.toHaveBeenCalled();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("si el guardado falla muestra el mensaje y no invalida ni navega", async () => {
    vi.spyOn(api, "post").mockRejectedValue({ response: { data: { message: "Categoría no encontrada" } } });
    const user = montar();
    elegirImagen();
    await completar(user);
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    expect(await screen.findByText("Categoría no encontrada")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(window.scrollTo).toHaveBeenCalled();
  });

  it("si el error no trae mensaje usa el genérico", async () => {
    vi.spyOn(api, "post").mockRejectedValue(new Error("red"));
    const user = montar();
    elegirImagen();
    await completar(user);
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    expect(await screen.findByText("No se pudo guardar el producto")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("Cancelar vuelve atrás", async () => {
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.back).toHaveBeenCalledTimes(1);
  });

  it("muestra los errores de validación sin llamar a la red", async () => {
    const post = vi.spyOn(api, "post");
    const user = montar();
    await user.click(screen.getByRole("button", { name: "Crear producto" }));
    await waitFor(() => expect(document.querySelectorAll(".text-\\[var\\(--color-danger\\)\\]").length).toBeGreaterThan(0));
    expect(post).not.toHaveBeenCalled();
  });
});

describe("ProductForm al editar", () => {
  it("invalida la lista y el producto editado", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ mode: "edit", product: productoExistente });
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin/products"));
    expect(put.mock.calls[0]![0]).toBe("/products/p1");
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["product", "p1"] });
  });

  it("manda las imágenes que quedan y las que se quitaron", async () => {
    const put = vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ mode: "edit", product: productoExistente });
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

  it("sin ninguna imagen no guarda ni invalida", async () => {
    const put = vi.spyOn(api, "put");
    const user = montar({
      mode: "edit",
      product: { ...productoExistente, images: [{ url: "https://s3.example.com/images/a.png" }] } as unknown as Product,
    });
    fireEvent.click(screen.getByTitle("Quitar"));
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));

    expect(await screen.findByText("Subí al menos una imagen")).toBeInTheDocument();
    expect(put).not.toHaveBeenCalled();
    expect(invalidar).not.toHaveBeenCalled();
  });

  it("acepta un producto sin precio, stock, SKU ni imágenes cargadas", () => {
    montar({
      mode: "edit",
      product: { id: "p2", title: "Sin datos" } as unknown as Product,
    });
    expect(screen.getByPlaceholderText("Labial Matte Velvet")).toHaveValue("Sin datos");
    expect(screen.getByText("Subí una nueva imagen")).toBeInTheDocument();
  });

  it("usa la redirección indicada", async () => {
    vi.spyOn(api, "put").mockResolvedValue({ data: { ok: true } });
    const user = montar({ mode: "edit", product: productoExistente, onSuccessRedirect: "/admin" });
    await user.click(screen.getByRole("button", { name: "Guardar cambios" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin"));
  });
});

describe("ProductForm desde un borrador", () => {
  const borrador: ProductDraftSeed = {
    tempId: "tmp1",
    title: "Del borrador",
    price: 900,
    stock: 2,
    category_id: "c1",
    sku: "B-1",
    imageUrl: "/products/draft/tmp1/image",
  };

  it("crea sin pedir imagen, borra el borrador e invalida la lista", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: new Blob(["x"]) });
    const post = vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    const del = vi.spyOn(api, "delete").mockResolvedValue({ data: { ok: true } });
    const user = montar({ initialDraft: borrador });

    expect(
      await screen.findByText("Estas recuperando un borrador. La imagen expira en 30 min."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin/products"));
    expect((post.mock.calls[0]![1] as FormData).get("title")).toBe("Del borrador");
    expect(del).toHaveBeenCalledWith("/products/draft/tmp1");
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it("si no se puede bajar la imagen del borrador no muestra la vista previa", async () => {
    vi.spyOn(api, "get").mockRejectedValue(new Error("expiró"));
    montar({ initialDraft: { ...borrador, price: undefined as never, stock: undefined as never, category_id: undefined, sku: undefined } });
    await waitFor(() => expect(api.get).toHaveBeenCalled());
    expect(
      screen.queryByText("Estas recuperando un borrador. La imagen expira en 30 min."),
    ).not.toBeInTheDocument();
  });

  it("aunque falle borrar el borrador, invalida y vuelve a la lista", async () => {
    vi.spyOn(api, "get").mockResolvedValue({ data: new Blob(["x"]) });
    vi.spyOn(api, "post").mockResolvedValue({ data: { ok: true } });
    vi.spyOn(api, "delete").mockRejectedValue(new Error("ya no existe"));
    const user = montar({ initialDraft: borrador });
    await user.click(screen.getByRole("button", { name: "Crear producto" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/admin/products"));
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });
});
