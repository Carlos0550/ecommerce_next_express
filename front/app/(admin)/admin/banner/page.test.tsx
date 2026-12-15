import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api } from "@/lib/api";
import { renderConProviders } from "@/test/render-form";
import BannerPage from "./page";

vi.mock("next/navigation", () => ({
  usePathname: () => "/admin/banner",
  useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const GUARDADO = {
  cta_href: "/categoria",
  cta_label: "Ver novedades",
  custom_images: [],
  eyebrow: "Ingresos",
  image_source: "auto-products",
  product_ids: [],
  subtitle: "Subtítulo",
  title_accent: "acento",
  title_main: "Título",
  variant: "centered",
};

const PRODUCTOS = [
  { id: "p1", title: "Labial", images: [] },
  { id: "p2", title: "Base", images: [] },
];

function montar(banner: unknown) {
  const get = vi.spyOn(api, "get").mockImplementation(async (url) =>
    String(url).startsWith("/products")
      ? { data: { data: { products: PRODUCTOS } } }
      : { data: { banner } },
  );
  const put = vi
    .spyOn(api, "put")
    .mockImplementation(async (_url, body) => ({ data: body }));
  renderConProviders(<BannerPage />);
  return { get, put, user: userEvent.setup() };
}

const guardar = () => screen.getByRole("button", { name: /Guardar/ });

describe("Banner", () => {
  it("muestra lo guardado, sin cambios pendientes", async () => {
    const { get } = montar(GUARDADO);
    expect(await screen.findByLabelText("Título (línea 1)")).toHaveValue("Título");
    expect(get).toHaveBeenCalledWith("/banner");
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(guardar()).toBeDisabled();
  });

  it("guarda los cambios y vuelve a quedar sin pendientes", async () => {
    const { put, user } = montar(GUARDADO);
    const titulo = await screen.findByLabelText("Título (línea 1)");
    await user.clear(titulo);
    await user.type(titulo, "Nuevo");
    expect(screen.getByText("Tenés cambios sin guardar")).toBeInTheDocument();
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/banner", { banner: { ...GUARDADO, title_main: "Nuevo" } });
    expect(await screen.findByText("Banner guardado")).toBeInTheDocument();
    expect(screen.getByText("Todo guardado")).toBeInTheDocument();
    expect(screen.getByLabelText("Título (línea 1)")).toHaveValue("Nuevo");
  });

  it("deshacer a mano el cambio lo deja sin pendientes", async () => {
    const { user } = montar(GUARDADO);
    const titulo = await screen.findByLabelText("Título (línea 1)");
    await user.type(titulo, "x");
    expect(guardar()).toBeEnabled();
    await user.type(titulo, "{Backspace}");
    expect(guardar()).toBeDisabled();
  });

  it("si nunca se guardó arranca con el banner que muestra la tienda", async () => {
    montar(null);
    expect(await screen.findByLabelText("Título (línea 1)")).toHaveValue("Glow noir,");
    expect(guardar()).toBeDisabled();
  });

  it("si falla el guardado avisa y conserva lo escrito", async () => {
    const { put, user } = montar(GUARDADO);
    put.mockRejectedValue(new Error("sin red"));
    const titulo = await screen.findByLabelText("Título (línea 1)");
    await user.type(titulo, " 2");
    await user.click(guardar());
    expect(await screen.findByText("sin red")).toBeInTheDocument();
    expect(titulo).toHaveValue("Título 2");
    expect(guardar()).toBeEnabled();
  });

  it("si no se pudo leer no muestra el editor, para no pisar lo guardado", async () => {
    const get = vi.spyOn(api, "get").mockRejectedValue(new Error("caída"));
    renderConProviders(<BannerPage />);
    expect(await screen.findByText("No pudimos cargar el banner.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Guardar/ })).not.toBeInTheDocument();
    get.mockResolvedValue({ data: { banner: GUARDADO } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Reintentar" }));
    expect(await screen.findByLabelText("Título (línea 1)")).toHaveValue("Título");
  });

  it("cada campo de texto se guarda en su lugar", async () => {
    const { put, user } = montar({
      ...GUARDADO,
      eyebrow: "",
      title_accent: "",
      subtitle: "",
      cta_label: "",
      cta_href: "",
    });
    await user.type(await screen.findByLabelText("Pre-título (eyebrow)"), "a");
    await user.type(screen.getByLabelText("Label del CTA"), "b");
    await user.type(screen.getByLabelText("Título (línea 2, en cursiva)"), "c");
    await user.type(screen.getByLabelText("Subtítulo / descripción"), "d");
    await user.type(screen.getByLabelText("Link del CTA (relativo o absoluto)"), "/e");
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put).toHaveBeenCalledWith("/banner", {
      banner: {
        ...GUARDADO,
        eyebrow: "a",
        cta_label: "b",
        title_accent: "c",
        subtitle: "d",
        cta_href: "/e",
      },
    });
  });

  it("oculta los textos cuando el banner se apaga", async () => {
    const { user } = montar(GUARDADO);
    await user.click(await screen.findByRole("button", { name: /Ninguno/ }));
    expect(screen.getByText(/El banner está oculto en la home/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Título (línea 1)")).not.toBeInTheDocument();
  });

  it("deja elegir, ordenar y quitar productos hasta el máximo de la variante", async () => {
    const { put, user } = montar({ ...GUARDADO, variant: "split-grid" });
    await user.click(await screen.findByRole("button", { name: /^Productos/ }));
    await user.click(await screen.findByRole("button", { name: /Labial/ }));
    await user.click(screen.getByRole("button", { name: /Base/ }));
    await user.click(screen.getAllByRole("button", { name: "Subir" })[1]!);
    await user.click(screen.getAllByRole("button", { name: "Bajar" })[0]!);
    await user.click(screen.getAllByRole("button", { name: "Subir" })[1]!);
    await user.click(guardar());
    await waitFor(() => expect(put).toHaveBeenCalledTimes(1));
    expect(put.mock.calls[0]![1]).toMatchObject({
      banner: { image_source: "products", product_ids: ["p2", "p1"] },
    });
    await user.click(screen.getAllByRole("button", { name: "Quitar" })[0]!);
    expect(screen.getAllByRole("button", { name: "Quitar" })).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: /Split \+ imagen/ }));
    await user.click(screen.getByRole("button", { name: /Base/ }));
    expect(await screen.findByText("Solo podés elegir 1 producto")).toBeInTheDocument();
  });

  describe("imágenes propias", () => {
    let elegir: (archivo: File) => void;

    beforeEach(() => {
      const crear = document.createElement.bind(document);
      vi.spyOn(document, "createElement").mockImplementation(((tag: string, opts?: never) => {
        const elemento = crear(tag, opts);
        if (tag === "input") {
          const input = elemento as HTMLInputElement;
          input.click = () => {
            elegir = (archivo) => {
              Object.defineProperty(input, "files", { value: [archivo] });
              input.onchange?.(new Event("change"));
            };
          };
        }
        return elemento;
      }) as typeof document.createElement);
    });

    it("sube la imagen, la muestra y permite quitarla", async () => {
      const post = vi
        .spyOn(api, "post")
        .mockResolvedValue({ data: { success: true, url: "https://cdn.test/a.png" } });
      const { user } = montar({ ...GUARDADO, variant: "overlay", image_source: "custom" });
      await user.click(await screen.findByRole("button", { name: "Subir imagen" }));
      const archivo = new File(["x"], "a.png", { type: "image/png" });
      elegir(archivo);
      expect(await screen.findByAltText("Banner 1")).toBeInTheDocument();
      expect(post.mock.calls[0]![0]).toBe("/banner/image");
      expect((post.mock.calls[0]![1] as FormData).get("file")).toBe(archivo);
      expect(screen.queryByRole("button", { name: "Subir imagen" })).not.toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "Eliminar" }));
      expect(screen.queryByAltText("Banner 1")).not.toBeInTheDocument();
    });

    it("avisa si la subida falla o no devuelve la dirección", async () => {
      vi.spyOn(api, "post")
        .mockRejectedValueOnce(new Error("muy grande"))
        .mockResolvedValueOnce({ data: { success: true } });
      const { user } = montar({ ...GUARDADO, variant: "overlay", image_source: "custom" });
      const subir = await screen.findByRole("button", { name: "Subir imagen" });
      for (const mensaje of ["muy grande", "Algo salió mal. Intentá de nuevo en unos segundos."]) {
        await user.click(subir);
        elegir(new File(["x"], "a.png", { type: "image/png" }));
        expect(await screen.findByText(mensaje)).toBeInTheDocument();
      }
      expect(screen.queryByAltText("Banner 1")).not.toBeInTheDocument();
    });
  });
});
