import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { toast } from "sonner";
import { clearRows, loadRows, saveRows } from "@/lib/product-upload/storage";
import { MAX_FILE_BYTES, MAX_ROWS, type UploadRow } from "@/lib/product-upload/rows";
import { ProductUpload } from "@/components/admin/product-upload";

const router = vi.hoisted(() => ({ push: vi.fn(), refresh: vi.fn(), back: vi.fn() }));
const busqueda = vi.hoisted(() => ({ valor: "" }));

vi.mock("next/navigation", () => ({
  useRouter: () => router,
  useSearchParams: () => new URLSearchParams(busqueda.valor),
}));
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn(), message: vi.fn() } }));
vi.mock("@/lib/api", () => ({
  api: { get: vi.fn(), post: vi.fn() },
  unwrapError: vi.fn((e: { message?: string }) => e?.message ?? "Error desconocido"),
}));
vi.mock("@/lib/product-upload/storage", () => ({
  loadRows: vi.fn(),
  saveRows: vi.fn(),
  clearRows: vi.fn(),
  appendFiles: vi.fn(),
}));

const CATEGORIAS = [
  { id: "c1", title: "Labiales" },
  { id: "c2", title: "Rostro" },
];

type Respuesta = ReturnType<typeof todasOk>;

let client: QueryClient;
let guardadas: UploadRow[][];
let contador: number;

function foto(nombre: string, type = "image/jpeg", size?: number) {
  const f = new File(["x"], nombre, { type });
  if (size !== undefined) Object.defineProperty(f, "size", { value: size });
  return f;
}

function fila(n: number, over: Partial<UploadRow> = {}, archivos?: string[]): UploadRow {
  const nombres = archivos ?? [`p${n}.jpg`];
  return {
    id: `r${n}`,
    photos: nombres.map((nombre, i) => ({ id: `r${n}-f${i}`, file: foto(nombre) })),
    title: `Producto ${n}`,
    categoryId: "",
    price: "100",
    stock: "1",
    status: "idle",
    ...over,
  };
}

function filas(cantidad: number, over: Partial<UploadRow> = {}) {
  return Array.from({ length: cantidad }, (_, i) => fila(i + 1, over));
}

function montar(guardado: UploadRow[] = [], query = "") {
  busqueda.valor = query;
  vi.mocked(loadRows).mockResolvedValue(guardado);
  render(
    <QueryClientProvider client={client}>
      <ProductUpload />
    </QueryClientProvider>,
  );
  return userEvent.setup();
}

async function montarConFilas(cantidad: number, over: Partial<UploadRow> = {}) {
  const u = montar(filas(cantidad, over), "continuar=1");
  await screen.findByRole("group", { name: "Fila 1" });
  return u;
}

async function montarFilas(guardado: UploadRow[]) {
  const u = montar(guardado, "continuar=1");
  await screen.findByRole("group", { name: `Fila ${guardado.length}` });
  return u;
}

function fi(n: number) {
  return screen.getByRole("group", { name: `Fila ${n}`, hidden: true });
}

function campo(n: number, nombre: string) {
  return within(fi(n)).getByLabelText(nombre) as HTMLInputElement;
}

function escribir(n: number, nombre: string, valor: string) {
  fireEvent.change(campo(n, nombre), { target: { value: valor } });
}

function elegirArchivos(archivos: File[]) {
  fireEvent.change(screen.getAllByLabelText("Elegir fotos")[0]!, { target: { files: archivos } });
}

function respuesta(resultados: Array<{ status: "ok" | "error"; message?: string }>) {
  const results = resultados.map((r, index) => ({ index, ...r, ...(r.status === "ok" ? { productId: `p${index}` } : {}) }));
  const created = results.filter((r) => r.status === "ok").length;
  return { data: { created, failed: results.length - created, results } };
}

function todasOk(n: number) {
  return respuesta(Array.from({ length: n }, () => ({ status: "ok" as const })));
}

function pendiente<T>() {
  let resolver!: (v: T) => void;
  const promesa = new Promise<T>((res) => {
    resolver = res;
  });
  return { promesa, resolver };
}

function dt(archivos: File[] = []) {
  return { files: archivos, types: archivos.length ? ["Files"] : [], items: [], setData: vi.fn(), getData: vi.fn(), effectAllowed: "", dropEffect: "" };
}

function miniatura(n: number) {
  return within(fi(n)).getByRole("button", { name: `Fotos de la fila ${n}` });
}

function arrastrable(n: number) {
  const el = fi(n).querySelector('[draggable="true"]') as HTMLElement | null;
  expect(el).not.toBeNull();
  return el!;
}

function ultimoGuardado() {
  return guardadas[guardadas.length - 1]!;
}

beforeEach(() => {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  guardadas = [];
  contador = 0;
  busqueda.valor = "";
  localStorage.clear();
  vi.mocked(api.get).mockResolvedValue({ data: { data: CATEGORIAS } });
  vi.mocked(api.post).mockReset();
  vi.mocked(saveRows).mockImplementation(async (r) => {
    guardadas.push(r);
  });
  vi.mocked(clearRows).mockClear();
  vi.mocked(clearRows).mockResolvedValue(undefined);
  vi.mocked(toast.error).mockClear();
  router.push.mockClear();
  vi.stubGlobal("URL", Object.assign(URL, {
    createObjectURL: vi.fn(() => `blob:p${++contador}`),
    revokeObjectURL: vi.fn(),
  }));
  vi.stubGlobal("crypto", { ...globalThis.crypto, randomUUID: () => `u-${++contador}` });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("P1 recuperación al montar", () => {
  it("con filas guardadas y continuar=1 las carga directo sin banner", async () => {
    montar(filas(2), "continuar=1");
    expect(await screen.findByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(screen.queryByText(/sin publicar de la última vez/)).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 1");
  });

  it("con filas guardadas sin el parámetro muestra el banner con la cantidad", async () => {
    montar(filas(3));
    expect(await screen.findByText("Tenés 3 productos sin publicar de la última vez")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Fila 1" })).not.toBeInTheDocument();
  });

  it("Continuar carga las filas y saca el banner", async () => {
    const user = montar(filas(2));
    await user.click(await screen.findByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(screen.queryByText(/sin publicar de la última vez/)).not.toBeInTheDocument();
  });

  it("Descartar borra lo guardado y saca el banner", async () => {
    const user = montar(filas(2));
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(clearRows).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/sin publicar de la última vez/)).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Fila 1" })).not.toBeInTheDocument();
  });

  it("sin filas guardadas no hay banner ni filas", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    expect(screen.queryByText(/sin publicar de la última vez/)).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Fila 1" })).not.toBeInTheDocument();
  });

  it("sin filas el input acepta varias imágenes y se muestran los pasos", async () => {
    montar([]);
    const input = await screen.findByLabelText("Elegir fotos");
    expect(input).toHaveAttribute("type", "file");
    expect(input).toHaveAttribute("multiple");
    expect(input).toHaveAttribute("accept", "image/*");
    expect(screen.getByText(/1\. Fotos/)).toBeInTheDocument();
    expect(screen.getByText(/2\. Completar/)).toBeInTheDocument();
    expect(screen.getByText(/3\. Publicar/)).toBeInTheDocument();
  });
});

describe("P3 agregar archivos", () => {
  it("crea una fila por imagen con título del nombre del archivo", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    elegirArchivos([foto("labial-rojo.jpg"), foto("IMG_2024.jpg")]);
    expect(await screen.findByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Labial rojo");
    expect(campo(2, "Nombre").value).toBe("");
    expect(within(fi(2)).getByText("Falta nombre")).toBeInTheDocument();
    expect(campo(1, "Stock").value).toBe("1");
    expect(campo(1, "Precio").value).toBe("");
  });

  it("avisa de los archivos que no son fotos o pesan de más y agrega el resto", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    elegirArchivos([foto("a.jpg"), foto("b.pdf", "application/pdf"), foto("c.jpg", "image/jpeg", MAX_FILE_BYTES + 1), foto("d.jpg", "image/jpeg", MAX_FILE_BYTES)]);
    expect(await screen.findByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Fila 3" })).not.toBeInTheDocument();
    expect(toast.error).toHaveBeenCalledWith("2 archivos no son fotos o pesan más de 30 MB");
  });

  it("sin descartes no avisa", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    elegirArchivos([foto("a.jpg")]);
    await screen.findByRole("group", { name: "Fila 1" });
    expect(toast.error).not.toHaveBeenCalled();
  });

  it("no pasa del máximo de filas y avisa", async () => {
    montar(filas(MAX_ROWS), "continuar=1");
    await screen.findByRole("group", { name: `Fila ${MAX_ROWS}` });
    elegirArchivos([foto("extra.jpg")]);
    await waitFor(() => expect(toast.error).toHaveBeenCalledWith("Máximo 100 productos por carga"));
    expect(screen.queryByRole("group", { name: `Fila ${MAX_ROWS + 1}` })).not.toBeInTheDocument();
  });

  it("con banner pendiente carga primero las guardadas y suma las nuevas al final", async () => {
    montar(filas(2));
    await screen.findByText(/sin publicar de la última vez/);
    elegirArchivos([foto("nuevo.jpg")]);
    expect(await screen.findByRole("group", { name: "Fila 3" })).toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 1");
    expect(campo(3, "Nombre").value).toBe("Nuevo");
    expect(screen.queryByText(/sin publicar de la última vez/)).not.toBeInTheDocument();
  });

  it("«Agregar más fotos» abre el selector y suma al final", async () => {
    const user = await montarConFilas(1);
    const clic = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
    await user.click(screen.getByRole("button", { name: "Agregar más fotos" }));
    expect(clic).toHaveBeenCalled();
    clic.mockRestore();
    elegirArchivos([foto("otra.jpg")]);
    expect(await screen.findByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(campo(2, "Nombre").value).toBe("Otra");
  });

  it("soltar fotos del disco en la zona agrega filas", async () => {
    montar([]);
    const zona = (await screen.findByText("Soltá las fotos acá")).parentElement!;
    fireEvent.drop(zona, { dataTransfer: dt([foto("zona.jpg")]) });
    expect(await screen.findByRole("group", { name: "Fila 1" })).toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Zona");
  });

  it("soltar fotos del disco sobre la planilla agrega filas y no junta", async () => {
    await montarConFilas(2);
    fireEvent.drop(fi(1), { dataTransfer: dt([foto("planilla.jpg")]) });
    expect(await screen.findByRole("group", { name: "Fila 3" })).toBeInTheDocument();
    expect(campo(3, "Nombre").value).toBe("Planilla");
    expect(screen.getByRole("group", { name: "Fila 2" })).toBeInTheDocument();
  });
});

describe("P4 persistencia con debounce", () => {
  async function avanzar(ms: number) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  }

  async function montarFalso(guardado: UploadRow[]) {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    montar(guardado, "continuar=1");
    await avanzar(0);
    await avanzar(400);
    vi.mocked(saveRows).mockClear();
    guardadas.length = 0;
  }

  afterEach(() => {
    vi.useRealTimers();
  });

  it("guarda recién a los 400 ms del último cambio", async () => {
    await montarFalso(filas(2));
    escribir(1, "Precio", "555");
    await avanzar(399);
    expect(saveRows).not.toHaveBeenCalled();
    await avanzar(1);
    expect(saveRows).toHaveBeenCalledTimes(1);
    expect(ultimoGuardado().find((r) => r.id === "r1")?.price).toBe("555");
  });

  it("varios cambios seguidos terminan en un solo guardado con el último estado", async () => {
    await montarFalso(filas(2));
    escribir(1, "Precio", "1");
    await avanzar(300);
    escribir(1, "Precio", "12");
    await avanzar(300);
    escribir(2, "Nombre", "Final");
    await avanzar(300);
    expect(saveRows).not.toHaveBeenCalled();
    await avanzar(100);
    expect(saveRows).toHaveBeenCalledTimes(1);
    expect(ultimoGuardado().map((r) => [r.price, r.title])).toEqual([["12", "Producto 1"], ["100", "Final"]]);
  });

  it("al desmontar con un cambio pendiente lo guarda", async () => {
    await montarFalso(filas(2));
    escribir(1, "Precio", "777");
    expect(saveRows).not.toHaveBeenCalled();
    cleanup();
    expect(saveRows).toHaveBeenCalledTimes(1);
    expect(ultimoGuardado().find((r) => r.id === "r1")?.price).toBe("777");
  });

  it("al desmontar sin cambios pendientes no guarda de nuevo", async () => {
    await montarFalso(filas(1));
    cleanup();
    expect(saveRows).not.toHaveBeenCalled();
  });

  it("al quitar la última fila guarda vacío", async () => {
    await montarFalso(filas(1));
    fireEvent.click(screen.getByRole("button", { name: "Quitar fila 1" }));
    await avanzar(400);
    expect(ultimoGuardado()).toEqual([]);
  });

  it("no guarda mientras el banner de recuperación está pendiente", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    montar(filas(2));
    await avanzar(0);
    await avanzar(800);
    expect(saveRows).not.toHaveBeenCalled();
  });
});

describe("P5 estado de cada fila", () => {
  it.each<[string, Partial<UploadRow>, string]>([
    ["lista", {}, "Lista"],
    ["precio 0 es válido", { price: "0" }, "Lista"],
    ["precio con puntos de miles", { price: "8.900" }, "Lista"],
    ["sin nombre", { title: "" }, "Falta nombre"],
    ["sin precio", { price: "" }, "Falta precio"],
    ["precio inválido", { price: "abc" }, "Falta precio"],
    ["stock decimal", { stock: "1.5" }, "Stock inválido"],
    ["stock negativo", { stock: "-1" }, "Stock inválido"],
    ["subiendo", { status: "uploading" }, "Subiendo…"],
    ["con error", { status: "error", error: "Sin stock" }, "Error: Sin stock"],
  ])("%s", async (_n, over, texto) => {
    await montarFilas([fila(1, over)]);
    expect(within(fi(1)).getByText(texto)).toBeInTheDocument();
  });

  it("sin fotos dice «Falta foto»", async () => {
    await montarFilas([fila(1, { photos: [] })]);
    expect(within(fi(1)).getByText("Falta foto")).toBeInTheDocument();
  });

  it("muestra solo el primer problema", async () => {
    await montarFilas([fila(1, { title: "", price: "", stock: "x" })]);
    expect(within(fi(1)).getByText("Falta nombre")).toBeInTheDocument();
    expect(within(fi(1)).queryByText("Falta precio")).not.toBeInTheDocument();
  });

  it("la fila con error ofrece Reintentar", async () => {
    await montarFilas([fila(1, { status: "error", error: "x" }), fila(2)]);
    expect(within(fi(1)).getByRole("button", { name: "Reintentar" })).toBeInTheDocument();
    expect(within(fi(2)).queryByRole("button", { name: "Reintentar" })).not.toBeInTheDocument();
  });

  it("marca el campo con problema recién al salir de él", async () => {
    await montarFilas([fila(1, { price: "" })]);
    expect(campo(1, "Precio")).not.toHaveAttribute("aria-invalid", "true");
    fireEvent.focus(campo(1, "Precio"));
    expect(campo(1, "Precio")).not.toHaveAttribute("aria-invalid", "true");
    fireEvent.blur(campo(1, "Precio"));
    expect(campo(1, "Precio")).toHaveAttribute("aria-invalid", "true");
    expect(campo(1, "Nombre")).not.toHaveAttribute("aria-invalid", "true");
  });

  it("un campo sin problema no se marca al salir", async () => {
    await montarConFilas(1);
    fireEvent.blur(campo(1, "Precio"));
    expect(campo(1, "Precio")).not.toHaveAttribute("aria-invalid", "true");
  });

  it("después de intentar publicar marca todos los campos con problema", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarFilas([fila(1), fila(2, { price: "", title: "" })]);
    expect(campo(2, "Precio")).not.toHaveAttribute("aria-invalid", "true");
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    await screen.findByText(/productos? publicados?/);
    expect(campo(1, "Precio")).toHaveAttribute("aria-invalid", "true");
    expect(campo(1, "Nombre")).toHaveAttribute("aria-invalid", "true");
  });
});

describe("P6 teclado", () => {
  it.each(["Nombre", "Precio", "Stock"])("Enter en %s lleva el foco al mismo campo de la fila siguiente", async (nombre) => {
    await montarConFilas(3);
    const enviar = vi.fn();
    document.addEventListener("submit", enviar);
    campo(1, nombre).focus();
    fireEvent.keyDown(campo(1, nombre), { key: "Enter", code: "Enter" });
    expect(campo(2, nombre)).toHaveFocus();
    fireEvent.keyDown(campo(2, nombre), { key: "Enter", code: "Enter" });
    expect(campo(3, nombre)).toHaveFocus();
    document.removeEventListener("submit", enviar);
    expect(enviar).not.toHaveBeenCalled();
    expect(api.post).not.toHaveBeenCalled();
  });

  it("Enter en la última fila se queda", async () => {
    await montarConFilas(2);
    campo(2, "Precio").focus();
    fireEvent.keyDown(campo(2, "Precio"), { key: "Enter", code: "Enter" });
    expect(campo(2, "Precio")).toHaveFocus();
  });

  it("pegar varias líneas rellena la columna hacia abajo y cancela el pegado normal", async () => {
    await montarConFilas(3, { price: "" });
    const seguir = fireEvent.paste(campo(2, "Precio"), { clipboardData: { getData: () => "10\n20\n30" } });
    expect(seguir).toBe(false);
    await waitFor(() => expect(campo(3, "Precio").value).toBe("20"));
    expect(campo(1, "Precio").value).toBe("");
    expect(campo(2, "Precio").value).toBe("10");
  });

  it("pegar nombres con \\r\\n los reparte", async () => {
    await montarConFilas(2);
    fireEvent.paste(campo(1, "Nombre"), { clipboardData: { getData: () => "Uno\r\nDos\r\n" } });
    await waitFor(() => expect(campo(2, "Nombre").value).toBe("Dos"));
    expect(campo(1, "Nombre").value).toBe("Uno");
  });

  it("pegar una sola línea es normal", async () => {
    await montarConFilas(2);
    const seguir = fireEvent.paste(campo(1, "Precio"), { clipboardData: { getData: () => "999" } });
    expect(seguir).toBe(true);
    expect(campo(2, "Precio").value).toBe("100");
  });
});

describe("P7 aplicar a varias", () => {
  it("sin selección dice «Aplicar a todas» y está deshabilitado sin nada que aplicar", async () => {
    await montarConFilas(3);
    expect(screen.getByText("Aplicar a todas")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aplicar a 3" })).toBeDisabled();
  });

  it("aplica precio y stock a todas y vacía los campos de la barra", async () => {
    const user = await montarConFilas(3);
    fireEvent.change(screen.getByLabelText("Precio para aplicar"), { target: { value: "777" } });
    fireEvent.change(screen.getByLabelText("Stock para aplicar"), { target: { value: "9" } });
    await user.click(screen.getByRole("button", { name: "Aplicar a 3" }));
    for (const n of [1, 2, 3]) {
      expect(campo(n, "Precio").value).toBe("777");
      expect(campo(n, "Stock").value).toBe("9");
    }
    expect((screen.getByLabelText("Precio para aplicar") as HTMLInputElement).value).toBe("");
    expect((screen.getByLabelText("Stock para aplicar") as HTMLInputElement).value).toBe("");
    expect(screen.getByRole("button", { name: "Aplicar a 3" })).toBeDisabled();
  });

  it("con selección dice «Aplicar a seleccionadas» y aplica solo a esas", async () => {
    const user = await montarConFilas(3);
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 2" }));
    expect(screen.getByText("Aplicar a seleccionadas")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Precio para aplicar"), { target: { value: "50" } });
    await user.click(screen.getByRole("button", { name: "Aplicar a 1" }));
    expect(campo(1, "Precio").value).toBe("100");
    expect(campo(2, "Precio").value).toBe("50");
    expect(campo(3, "Precio").value).toBe("100");
  });

  it("«Seleccionar todas» tilda todas las filas", async () => {
    const user = await montarConFilas(3);
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar todas" }));
    for (const n of [1, 2, 3]) {
      expect(screen.getByRole("checkbox", { name: `Seleccionar fila ${n}` })).toBeChecked();
    }
    expect(screen.getByRole("button", { name: "Aplicar a 3" })).toBeInTheDocument();
  });

  it("la categoría ofrece «Categoría…», «Sin categoría» y las categorías", async () => {
    await montarConFilas(1);
    await screen.findAllByRole("option", { name: "Labiales" });
    const sel = screen.getByLabelText("Categoría para aplicar") as HTMLSelectElement;
    expect(Array.from(sel.options).map((o) => o.text)).toEqual(["Categoría…", "Sin categoría", "Labiales", "Rostro"]);
    expect(Array.from(sel.options).map((o) => o.value).slice(0, 2)).toEqual(["", "__none"]);
    expect(sel.value).toBe("");
  });

  it("elegir una categoría la aplica", async () => {
    const user = await montarConFilas(2);
    await screen.findAllByRole("option", { name: "Rostro" });
    fireEvent.change(screen.getByLabelText("Categoría para aplicar"), { target: { value: "c2" } });
    await user.click(screen.getByRole("button", { name: "Aplicar a 2" }));
    expect(campo(1, "Categoría").value).toBe("c2");
    expect(campo(2, "Categoría").value).toBe("c2");
    expect((screen.getByLabelText("Categoría para aplicar") as HTMLSelectElement).value).toBe("");
  });

  it("«Sin categoría» quita la categoría", async () => {
    const user = await montarFilas([fila(1, { categoryId: "c1" }), fila(2, { categoryId: "c1" })]);
    await screen.findAllByRole("option", { name: "Labiales" });
    expect(campo(1, "Categoría").value).toBe("c1");
    fireEvent.change(screen.getByLabelText("Categoría para aplicar"), { target: { value: "__none" } });
    await user.click(screen.getByRole("button", { name: "Aplicar a 2" }));
    expect(campo(1, "Categoría").value).toBe("");
    expect(campo(2, "Categoría").value).toBe("");
  });

  it("«Categoría…» no cambia la categoría", async () => {
    const user = await montarFilas([fila(1, { categoryId: "c1" })]);
    await screen.findAllByRole("option", { name: "Labiales" });
    fireEvent.change(screen.getByLabelText("Precio para aplicar"), { target: { value: "5" } });
    await user.click(screen.getByRole("button", { name: "Aplicar a 1" }));
    expect(campo(1, "Categoría").value).toBe("c1");
    expect(campo(1, "Precio").value).toBe("5");
  });

  it("con cero categorías sigue funcionando", async () => {
    vi.mocked(api.get).mockResolvedValue({ data: { data: [] } });
    await montarConFilas(1);
    const sel = screen.getByLabelText("Categoría para aplicar") as HTMLSelectElement;
    expect(Array.from(sel.options).map((o) => o.text)).toEqual(["Categoría…", "Sin categoría"]);
  });

  it("lee las categorías también de data.categories", async () => {
    vi.mocked(api.get).mockResolvedValue({ data: { categories: CATEGORIAS } });
    await montarConFilas(1);
    expect((await screen.findAllByRole("option", { name: "Rostro" })).length).toBeGreaterThan(0);
    expect(api.get).toHaveBeenCalledWith("/products/categories");
  });
});

describe("P8 juntar con selección", () => {
  it("está deshabilitado con menos de 2 y muestra la ayuda", async () => {
    const user = await montarConFilas(3);
    expect(screen.getByRole("button", { name: "Juntar en un producto" })).toBeDisabled();
    expect(screen.getByText("Tildá 2 o más filas")).toBeVisible();
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 1" }));
    expect(screen.getByRole("button", { name: "Juntar en un producto" })).toBeDisabled();
  });

  it("junta en la primera seleccionada según el orden de la planilla y limpia la selección", async () => {
    const user = await montarConFilas(4);
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 4" }));
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 2" }));
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 3" }));
    expect(screen.getByRole("button", { name: "Juntar en un producto" })).toBeEnabled();
    expect(screen.getByText("Tildá 2 o más filas")).not.toBeVisible();
    await user.click(screen.getByRole("button", { name: "Juntar en un producto" }));
    expect(screen.queryByRole("group", { name: "Fila 4" })).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 1");
    expect(campo(2, "Nombre").value).toBe("Producto 2");
    expect(within(fi(2)).getByText("+2")).toBeInTheDocument();
    for (const n of [1, 2]) {
      expect(screen.getByRole("checkbox", { name: `Seleccionar fila ${n}` })).not.toBeChecked();
    }
    expect(screen.getByRole("button", { name: "Juntar en un producto" })).toBeDisabled();
  });

  it("si pasaría de 10 fotos avisa y no cambia nada", async () => {
    const llena = fila(1, {}, Array.from({ length: 8 }, (_, i) => `a${i}.jpg`));
    const otra = fila(2, {}, ["b1.jpg", "b2.jpg", "b3.jpg"]);
    const user = await montarFilas([llena, otra]);
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 1" }));
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 2" }));
    await user.click(screen.getByRole("button", { name: "Juntar en un producto" }));
    expect(toast.error).toHaveBeenCalledWith("Un producto puede tener hasta 10 fotos");
    expect(screen.getByRole("group", { name: "Fila 2" })).toBeInTheDocument();
  });
});

describe("P9 arrastrar para juntar", () => {
  it("la miniatura es arrastrable y tiene el título de ayuda", async () => {
    await montarConFilas(2);
    const el = arrastrable(1);
    expect(el).toHaveAttribute("draggable", "true");
    const titulo = el.getAttribute("title") ?? el.querySelector("[title]")?.getAttribute("title") ?? el.closest("[title]")?.getAttribute("title");
    expect(titulo).toBe("Arrastrá sobre otra fila para juntar");
  });

  it("al pasar sobre otra fila muestra dónde soltar", async () => {
    await montarConFilas(2);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.dragOver(fi(2), { dataTransfer: dt() });
    expect(within(fi(2)).getByText("Soltá para juntar con «Producto 2»")).toBeInTheDocument();
  });

  it("si el destino no tiene título dice «esta fila»", async () => {
    await montarFilas([fila(1), fila(2, { title: "" })]);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.dragOver(fi(2), { dataTransfer: dt() });
    expect(within(fi(2)).getByText("Soltá para juntar con esta fila")).toBeInTheDocument();
  });

  it("soltar sobre otra fila junta el origen en el destino", async () => {
    await montarConFilas(3);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.dragOver(fi(3), { dataTransfer: dt() });
    fireEvent.drop(fi(3), { dataTransfer: dt() });
    expect(screen.queryByRole("group", { name: "Fila 3" })).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 2");
    expect(campo(2, "Nombre").value).toBe("Producto 3");
    expect(within(fi(2)).getByText("+1")).toBeInTheDocument();
  });

  it("soltar sobre la misma fila no hace nada", async () => {
    await montarConFilas(2);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.drop(fi(1), { dataTransfer: dt() });
    expect(screen.getByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(within(fi(1)).queryByText(/^\+\d/)).not.toBeInTheDocument();
  });

  it("si pasa de 10 fotos avisa y no junta", async () => {
    await montarFilas([fila(1, {}, Array.from({ length: 8 }, (_, i) => `a${i}.jpg`)), fila(2, {}, ["x.jpg", "y.jpg", "z.jpg"])]);
    fireEvent.dragStart(arrastrable(2), { dataTransfer: dt() });
    fireEvent.drop(fi(1), { dataTransfer: dt() });
    expect(toast.error).toHaveBeenCalledWith("Un producto puede tener hasta 10 fotos");
    expect(screen.getByRole("group", { name: "Fila 2" })).toBeInTheDocument();
  });

  it("al terminar de arrastrar se va el aviso de soltar", async () => {
    await montarConFilas(2);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.dragOver(fi(2), { dataTransfer: dt() });
    fireEvent.dragEnd(arrastrable(1), { dataTransfer: dt() });
    expect(screen.queryByText(/Soltá para juntar/)).not.toBeInTheDocument();
  });
});

describe("P10 cartel de ayuda", () => {
  it("se muestra con su título y texto", async () => {
    await montarConFilas(1);
    expect(screen.getByText("¿Varias fotos del mismo producto? Juntalas")).toBeInTheDocument();
    expect(screen.getByText(/Arrastrá una foto sobre otra fila, o tildá las filas y tocá Juntar en un producto/)).toBeInTheDocument();
  });

  it("«Cerrar ayuda» lo oculta y lo recuerda", async () => {
    const user = await montarConFilas(1);
    await user.click(screen.getByRole("button", { name: "Cerrar ayuda" }));
    expect(screen.queryByText("¿Varias fotos del mismo producto? Juntalas")).not.toBeInTheDocument();
    expect(localStorage.getItem("cinnamon-pista-juntar")).toBe("1");
  });

  it("si ya se cerró no se muestra", async () => {
    localStorage.setItem("cinnamon-pista-juntar", "1");
    await montarConFilas(1);
    expect(screen.queryByText("¿Varias fotos del mismo producto? Juntalas")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cerrar ayuda" })).not.toBeInTheDocument();
  });
});

describe("P11 sugerencias", () => {
  const parecidas = () => [
    fila(1, { title: "Labial rojo" }, ["labial-rojo-1.jpg"]),
    fila(2, {}, ["labial-rojo-2.jpg"]),
    fila(3, {}, ["rubor.jpg"]),
  ];

  it("avisa de las fotos que parecen del mismo producto", async () => {
    await montarFilas(parecidas());
    const aviso = await screen.findByText(/Estas 2 fotos parecen del mismo producto:/);
    expect(aviso).toHaveTextContent("Estas 2 fotos parecen del mismo producto: Labial rojo");
  });

  it("sin parecidas no avisa", async () => {
    await montarConFilas(3);
    expect(screen.queryByText(/parecen del mismo producto/)).not.toBeInTheDocument();
  });

  it("«Juntar» junta el grupo en la primera fila", async () => {
    const user = await montarFilas(parecidas());
    await screen.findByText(/parecen del mismo producto/);
    await user.click(screen.getByRole("button", { name: "Juntar" }));
    expect(screen.queryByRole("group", { name: "Fila 3" })).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Labial rojo");
    expect(within(fi(1)).getByText("+1")).toBeInTheDocument();
    expect(screen.queryByText(/parecen del mismo producto/)).not.toBeInTheDocument();
  });

  it("«No» descarta ese aviso y deja las filas", async () => {
    const user = await montarFilas(parecidas());
    await screen.findByText(/parecen del mismo producto/);
    await user.click(screen.getByRole("button", { name: "No" }));
    expect(screen.queryByText(/parecen del mismo producto/)).not.toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Fila 3" })).toBeInTheDocument();
  });
});

describe("P12 miniatura y diálogo de fotos", () => {
  const conTres = () => [fila(1, {}, ["a.jpg", "b.jpg", "c.jpg"]), fila(2)];

  it("muestra +K cuando hay más fotos", async () => {
    await montarFilas(conTres());
    expect(within(fi(1)).getByText("+2")).toBeInTheDocument();
    expect(within(fi(2)).queryByText(/^\+\d/)).not.toBeInTheDocument();
  });

  it("el diálogo lista las fotos, marca la principal y no ofrece «Hacer principal» en ella", async () => {
    const user = await montarFilas(conTres());
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    expect(within(dialogo).getAllByText("Principal")).toHaveLength(1);
    expect(within(dialogo).getAllByRole("button", { name: "Hacer principal" })).toHaveLength(2);
    expect(within(dialogo).getAllByRole("button", { name: "Separar" })).toHaveLength(3);
    expect(within(dialogo).getAllByRole("button", { name: "Quitar foto" })).toHaveLength(3);
  });

  it("«Hacer principal» cambia la foto principal", async () => {
    const user = await montarFilas(conTres());
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getAllByRole("button", { name: "Hacer principal" })[1]!);
    cleanup();
    expect(ultimoGuardado().find((r) => r.id === "r1")?.photos.map((p) => p.file.name)).toEqual(["c.jpg", "a.jpg", "b.jpg"]);
  });

  it("«Separar» crea una fila nueva debajo con el nombre de esa foto", async () => {
    const user = await montarFilas([fila(1, {}, ["a.jpg", "labial-rojo.jpg"]), fila(2)]);
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getAllByRole("button", { name: "Separar" })[1]!);
    await waitFor(() => expect(fi(3)).toBeInTheDocument());
    expect(campo(2, "Nombre").value).toBe("Labial rojo");
    expect(campo(3, "Nombre").value).toBe("Producto 2");
    expect(within(fi(1)).queryByText(/^\+\d/)).not.toBeInTheDocument();
  });

  it("«Separar» no aparece con una sola foto", async () => {
    const user = await montarConFilas(1);
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    expect(within(dialogo).queryByRole("button", { name: "Separar" })).not.toBeInTheDocument();
  });

  it("«Quitar foto» saca una foto y deja la fila", async () => {
    const user = await montarFilas(conTres());
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getAllByRole("button", { name: "Quitar foto" })[0]!);
    await waitFor(() => expect(within(fi(1)).getByText("+1")).toBeInTheDocument());
  });

  it("«Quitar foto» de la única foto saca la fila y cierra el diálogo", async () => {
    const user = await montarConFilas(2);
    await user.click(miniatura(1));
    const dialogo = await screen.findByRole("dialog");
    await user.click(within(dialogo).getByRole("button", { name: "Quitar foto" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("group", { name: "Fila 2" })).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 2");
  });

  it("libera las vistas previas al desmontar", async () => {
    await montarConFilas(2);
    const creadas = vi.mocked(URL.createObjectURL).mock.results.map((r) => r.value as string);
    expect(creadas.length).toBeGreaterThanOrEqual(2);
    cleanup();
    for (const url of creadas) expect(URL.revokeObjectURL).toHaveBeenCalledWith(url);
  });

  it("libera la vista previa de una foto que deja de mostrarse", async () => {
    const user = await montarConFilas(2);
    expect(vi.mocked(URL.createObjectURL).mock.results.length).toBeGreaterThanOrEqual(2);
    await user.click(screen.getByRole("button", { name: "Quitar fila 1" }));
    await waitFor(() => expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:p1"));
  });
});

describe("P13 y P14 quitar y pie fijo", () => {
  it("«Quitar fila N» saca la fila", async () => {
    const user = await montarConFilas(3);
    await user.click(screen.getByRole("button", { name: "Quitar fila 2" }));
    expect(screen.queryByRole("group", { name: "Fila 3" })).not.toBeInTheDocument();
    expect(campo(2, "Nombre").value).toBe("Producto 3");
  });

  it("cuenta listos y con datos faltantes", async () => {
    await montarFilas([fila(1), fila(2, { price: "" }), fila(3, { title: "" }), fila(4, { status: "uploading" })]);
    expect(screen.getByText("1 listo")).toBeInTheDocument();
    expect(screen.getByText("3 con datos faltantes")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publicar 1 producto" })).toBeEnabled();
    expect(screen.getByText("Lo que no publiques queda guardado en este navegador.")).toBeInTheDocument();
  });

  it("con cero listas no deja publicar", async () => {
    await montarFilas([fila(1, { price: "" })]);
    expect(screen.getByRole("button", { name: "Publicar 0 productos" })).toBeDisabled();
  });

  it("completar una fila actualiza los contadores", async () => {
    await montarFilas([fila(1, { price: "" })]);
    escribir(1, "Precio", "0");
    expect(screen.getByText("1 listo")).toBeInTheDocument();
    expect(screen.getByText("0 con datos faltantes")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publicar 1 producto" })).toBeEnabled();
  });

  it("«Cancelar» vuelve al listado sin borrar lo guardado", async () => {
    const user = await montarConFilas(2);
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/admin/products");
    expect(clearRows).not.toHaveBeenCalled();
  });

  it("con error y datos completos cuenta como lista", async () => {
    await montarFilas([fila(1, { status: "error", error: "x" })]);
    expect(screen.getByRole("button", { name: "Publicar 1 producto" })).toBeEnabled();
  });
});

describe("P15 publicar en tandas", () => {
  it("manda las filas listas como formulario multipart a /products/bulk", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(2));
    const user = await montarFilas([fila(1, { price: "1.500,50", categoryId: "c1" }), fila(2, { price: "0" }), fila(3, { price: "" })]);
    await user.click(screen.getByRole("button", { name: "Publicar 2 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    const [url, form, config] = vi.mocked(api.post).mock.calls[0]!;
    expect(url).toBe("/products/bulk");
    expect(config).toEqual({ headers: { "Content-Type": "multipart/form-data" } });
    expect(JSON.parse(String((form as FormData).get("slots")))).toEqual([
      { title: "Producto 1", price: 1500.5, stock: 1, category_id: "c1", images: 1 },
      { title: "Producto 2", price: 0, stock: 1, images: 1 },
    ]);
    expect((form as FormData).getAll("productImages")).toHaveLength(2);
  });

  it("25 filas listas van en 3 tandas de 10, 10 y 5 de a una y en orden", async () => {
    const tandas = [pendiente<Respuesta>(), pendiente<Respuesta>(), pendiente<Respuesta>()];
    const tamanos: number[] = [];
    let n = 0;
    vi.mocked(api.post).mockImplementation((_u, form) => {
      tamanos.push(JSON.parse(String((form as FormData).get("slots"))).length);
      return tandas[n++]!.promesa as never;
    });
    const user = await montarConFilas(25);
    await user.click(screen.getByRole("button", { name: "Publicar 25 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    expect(screen.getByText("Publicando 0 de 25…")).toBeInTheDocument();
    expect(screen.getByText("No cierres esta pantalla mientras se publica.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Publicar/ })).toBeDisabled();
    expect(within(fi(1)).getByText("Subiendo…")).toBeInTheDocument();
    expect(within(fi(11)).queryByText("Subiendo…")).not.toBeInTheDocument();
    expect(api.post).toHaveBeenCalledTimes(1);

    await act(async () => tandas[0]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2));
    expect(screen.getByText("Publicando 10 de 25…")).toBeInTheDocument();
    await act(async () => tandas[1]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(3));
    await act(async () => tandas[2]!.resolver(todasOk(5)));
    expect(await screen.findByText("25 productos publicados · 0 quedan por completar")).toBeInTheDocument();
    expect(tamanos).toEqual([10, 10, 5]);
  });

  it("respuesta parcial: las ok salen y las que fallaron quedan con el mensaje", async () => {
    vi.mocked(api.post).mockResolvedValue(respuesta([{ status: "ok" }, { status: "error", message: "Precio inválido" }, { status: "ok" }, { status: "error" }]));
    const user = await montarConFilas(4);
    await user.click(screen.getByRole("button", { name: "Publicar 4 productos" }));
    expect(await screen.findByText("2 productos publicados · 2 quedan por completar")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Fila 3" })).not.toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 2");
    expect(within(fi(1)).getByText("Error: Precio inválido")).toBeInTheDocument();
    expect(campo(2, "Nombre").value).toBe("Producto 4");
    expect(within(fi(2)).getByText("Error: No se pudo crear el producto")).toBeInTheDocument();
    expect(within(fi(1)).getByRole("button", { name: "Reintentar" })).toBeInTheDocument();
  });

  it("una tanda que tira deja sus filas en error y sigue con la siguiente", async () => {
    vi.mocked(api.post).mockRejectedValueOnce(new Error("Sin conexión")).mockResolvedValueOnce(todasOk(5));
    const user = await montarConFilas(15);
    await user.click(screen.getByRole("button", { name: "Publicar 15 productos" }));
    expect(await screen.findByText("5 productos publicados · 10 quedan por completar")).toBeInTheDocument();
    expect(api.post).toHaveBeenCalledTimes(2);
    expect(screen.getAllByText("Error: Sin conexión")).toHaveLength(10);
    expect(screen.queryByRole("group", { name: "Fila 11" })).not.toBeInTheDocument();
  });

  it("las filas incompletas no se publican ni se borran", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarFilas([fila(1), fila(2, { price: "" })]);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    expect(await screen.findByText("1 producto publicado · 1 queda por completar")).toBeInTheDocument();
    expect(campo(1, "Nombre").value).toBe("Producto 2");
  });
});

describe("P15 versiones actuales por tanda", () => {
  it("una fila de la segunda tanda editada con la primera en vuelo se publica con el valor nuevo", async () => {
    const tandas = [pendiente<Respuesta>(), pendiente<Respuesta>()];
    let n = 0;
    vi.mocked(api.post).mockImplementation(() => tandas[n++]!.promesa as never);
    const user = await montarConFilas(12);
    await user.click(screen.getByRole("button", { name: "Publicar 12 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    escribir(12, "Nombre", "Editado en vuelo");
    await act(async () => tandas[0]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2));
    const form = vi.mocked(api.post).mock.calls[1]![1] as FormData;
    const slots = JSON.parse(String(form.get("slots")));
    expect(slots.map((x: { title: string }) => x.title)).toEqual(["Producto 11", "Editado en vuelo"]);
    await act(async () => tandas[1]!.resolver(todasOk(2)));
    await screen.findByText("12 productos publicados · 0 quedan por completar");
  });

  it("una fila de una tanda posterior que deja de estar lista no se manda y baja el total", async () => {
    const tandas = [pendiente<Respuesta>(), pendiente<Respuesta>()];
    let n = 0;
    vi.mocked(api.post).mockImplementation(() => tandas[n++]!.promesa as never);
    const user = await montarConFilas(12);
    await user.click(screen.getByRole("button", { name: "Publicar 12 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    escribir(12, "Precio", "");
    await act(async () => tandas[0]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2));
    const slots = JSON.parse(String((vi.mocked(api.post).mock.calls[1]![1] as FormData).get("slots")));
    expect(slots.map((x: { title: string }) => x.title)).toEqual(["Producto 11"]);
    await act(async () => tandas[1]!.resolver(todasOk(1)));
    expect(await screen.findByText("11 productos publicados · 1 queda por completar")).toBeInTheDocument();
  });

  it("una fila de una tanda posterior que se quita no se manda y baja el total", async () => {
    const tandas = [pendiente<Respuesta>(), pendiente<Respuesta>()];
    let n = 0;
    vi.mocked(api.post).mockImplementation(() => tandas[n++]!.promesa as never);
    const user = await montarConFilas(12);
    await user.click(screen.getByRole("button", { name: "Publicar 12 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("button", { name: "Quitar fila 12" }));
    await act(async () => tandas[0]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2));
    const slots = JSON.parse(String((vi.mocked(api.post).mock.calls[1]![1] as FormData).get("slots")));
    expect(slots).toHaveLength(1);
    await act(async () => tandas[1]!.resolver(todasOk(1)));
    await screen.findByText("11 productos publicados · 0 quedan por completar");
  });

  it("el texto de progreso baja el total apenas se arma la tanda siguiente", async () => {
    const tandas = [pendiente<Respuesta>(), pendiente<Respuesta>()];
    let n = 0;
    vi.mocked(api.post).mockImplementation(() => tandas[n++]!.promesa as never);
    const user = await montarConFilas(12);
    await user.click(screen.getByRole("button", { name: "Publicar 12 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("button", { name: "Quitar fila 12" }));
    await act(async () => tandas[0]!.resolver(todasOk(10)));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(2));
    expect(screen.getByText("Publicando 10 de 11…")).toBeInTheDocument();
    await act(async () => tandas[1]!.resolver(todasOk(1)));
  });

  it("si toda una tanda posterior desaparece no hace el pedido", async () => {
    const t = pendiente<Respuesta>();
    vi.mocked(api.post).mockImplementation(() => t.promesa as never);
    const user = await montarConFilas(12);
    await user.click(screen.getByRole("button", { name: "Publicar 12 productos" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("button", { name: "Quitar fila 12" }));
    fireEvent.click(screen.getByRole("button", { name: "Quitar fila 11" }));
    await act(async () => t.resolver(todasOk(10)));
    await screen.findByText("10 productos publicados · 0 quedan por completar");
    expect(api.post).toHaveBeenCalledTimes(1);
  });
});

describe("P16 resumen", () => {
  it("invalida el listado si se creó alguno", async () => {
    const invalidar = vi.spyOn(client, "invalidateQueries");
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarConFilas(1);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    await screen.findByText("1 producto publicado · 0 quedan por completar");
    expect(invalidar).toHaveBeenCalledWith({ queryKey: ["products"] });
  });

  it("si no se creó ninguno no invalida y lo dice", async () => {
    const invalidar = vi.spyOn(client, "invalidateQueries");
    vi.mocked(api.post).mockResolvedValue(respuesta([{ status: "error", message: "mal" }]));
    const user = await montarConFilas(1);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    expect(await screen.findByText("No se publicó ningún producto")).toBeInTheDocument();
    expect(invalidar).not.toHaveBeenCalledWith({ queryKey: ["products"] });
    expect(campo(1, "Nombre").value).toBe("Producto 1");
  });

  it("«Ver en el listado» navega", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarConFilas(1);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    await user.click(await screen.findByRole("button", { name: "Ver en el listado" }));
    expect(router.push).toHaveBeenCalledWith("/admin/products");
  });

  it("«Seguir cargando» cierra el resumen", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarConFilas(1);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    await user.click(await screen.findByRole("button", { name: "Seguir cargando" }));
    expect(screen.queryByText(/productos? publicados?/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ver en el listado" })).not.toBeInTheDocument();
  });

  it("guarda lo que queda sin las publicadas", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarFilas([fila(1), fila(2, { price: "" })]);
    await user.click(screen.getByRole("button", { name: "Publicar 1 producto" }));
    await screen.findByText(/productos? publicados?/);
    cleanup();
    expect(ultimoGuardado().map((r) => r.id)).toEqual(["r2"]);
  });
});

describe("P17 reintentar", () => {
  it("publica solo esa fila", async () => {
    vi.mocked(api.post).mockResolvedValue(todasOk(1));
    const user = await montarFilas([fila(1, { status: "error", error: "x" }), fila(2, { status: "error", error: "y" })]);
    await user.click(within(fi(2)).getByRole("button", { name: "Reintentar" }));
    await waitFor(() => expect(api.post).toHaveBeenCalledTimes(1));
    const form = vi.mocked(api.post).mock.calls[0]![1] as FormData;
    expect(JSON.parse(String(form.get("slots")))).toEqual([{ title: "Producto 2", price: 100, stock: 1, images: 1 }]);
    await waitFor(() => expect(screen.queryByRole("group", { name: "Fila 2" })).not.toBeInTheDocument());
    expect(campo(1, "Nombre").value).toBe("Producto 1");
    expect(within(fi(1)).getByText("Error: x")).toBeInTheDocument();
  });

  it("si vuelve a fallar queda con el nuevo error", async () => {
    vi.mocked(api.post).mockRejectedValue(new Error("Otra vez"));
    const user = await montarFilas([fila(1, { status: "error", error: "x" })]);
    await user.click(within(fi(1)).getByRole("button", { name: "Reintentar" }));
    expect(await within(fi(1)).findByText("Error: Otra vez")).toBeInTheDocument();
  });
});

describe("bordes de la pantalla", () => {
  it("elegir cero archivos no cambia nada", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    elegirArchivos([]);
    expect(screen.queryByRole("group", { name: "Fila 1" })).not.toBeInTheDocument();
    expect(toast.error).not.toHaveBeenCalled();
  });

  it("sin categorías en la respuesta usa una lista vacía", async () => {
    vi.mocked(api.get).mockResolvedValue({ data: {} });
    await montarConFilas(1);
    await waitFor(() => expect(api.get).toHaveBeenCalled());
    const sel = screen.getByLabelText("Categoría para aplicar") as HTMLSelectElement;
    expect(Array.from(sel.options)).toHaveLength(2);
  });

  it("si se desmonta antes de cargar lo guardado no pasa nada", async () => {
    const guardado = pendiente<UploadRow[]>();
    vi.mocked(loadRows).mockReturnValue(guardado.promesa);
    render(
      <QueryClientProvider client={client}>
        <ProductUpload />
      </QueryClientProvider>,
    );
    cleanup();
    await act(async () => guardado.resolver(filas(2)));
    expect(saveRows).not.toHaveBeenCalled();
  });

  it("Reintentar en una fila con datos incompletos no publica", async () => {
    const user = await montarFilas([fila(1, { status: "error", error: "x", price: "" })]);
    await user.click(within(fi(1)).getByRole("button", { name: "Reintentar" }));
    expect(api.post).not.toHaveBeenCalled();
  });

  it("una respuesta sin resultados deja las filas con el error genérico", async () => {
    vi.mocked(api.post).mockResolvedValue({ data: {} });
    const user = await montarConFilas(2);
    await user.click(screen.getByRole("button", { name: "Publicar 2 productos" }));
    expect(await screen.findByText("No se publicó ningún producto")).toBeInTheDocument();
    expect(screen.getAllByText("Error: No se pudo crear el producto")).toHaveLength(2);
  });

  it("«Aplicar a varias» no rompe la barra", async () => {
    const user = await montarConFilas(2);
    await user.click(screen.getByRole("button", { name: "Aplicar a varias" }));
    await user.click(screen.getByRole("button", { name: "Aplicar a varias" }));
    expect(screen.getByLabelText("Precio para aplicar")).toBeInTheDocument();
  });

  it("destildar una fila y «Seleccionar todas» saca la selección", async () => {
    const user = await montarConFilas(2);
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 1" }));
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar fila 1" }));
    expect(screen.getByText("Aplicar a todas")).toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar todas" }));
    await user.click(screen.getByRole("checkbox", { name: "Seleccionar todas" }));
    expect(screen.getByRole("checkbox", { name: "Seleccionar fila 2" })).not.toBeChecked();
    expect(screen.getByText("Aplicar a todas")).toBeInTheDocument();
  });

  it("soltar algo que no son archivos sobre la zona vacía se ignora", async () => {
    montar([]);
    const zona = (await screen.findByText("Soltá las fotos acá")).parentElement!;
    fireEvent.dragOver(zona, { dataTransfer: dt([foto("z.jpg")]) });
    fireEvent.dragLeave(zona);
    fireEvent.dragOver(zona, { dataTransfer: dt() });
    fireEvent.drop(zona, { dataTransfer: dt() });
    expect(screen.queryByRole("group", { name: "Fila 1" })).not.toBeInTheDocument();
  });

  it("soltar algo que no son archivos sobre la planilla se ignora", async () => {
    await montarConFilas(1);
    fireEvent.dragOver(fi(1), { dataTransfer: dt([foto("z.jpg")]) });
    fireEvent.drop(fi(1), { dataTransfer: dt() });
    expect(screen.queryByRole("group", { name: "Fila 2" })).not.toBeInTheDocument();
  });

  it("arrastrar sobre la misma fila no muestra aviso y salir de otra lo saca", async () => {
    await montarConFilas(2);
    fireEvent.dragStart(arrastrable(1), { dataTransfer: dt() });
    fireEvent.dragOver(fi(1), { dataTransfer: dt() });
    expect(screen.queryByText(/Soltá para juntar/)).not.toBeInTheDocument();
    fireEvent.dragOver(fi(2), { dataTransfer: dt() });
    fireEvent.dragOver(fi(2), { dataTransfer: dt() });
    expect(screen.getByText(/Soltá para juntar/)).toBeInTheDocument();
    fireEvent.dragLeave(fi(2));
    expect(screen.queryByText(/Soltá para juntar/)).not.toBeInTheDocument();
  });

  it("soltar sobre una fila sin haber arrastrado una miniatura no junta", async () => {
    await montarConFilas(2);
    fireEvent.drop(fi(2), { dataTransfer: dt() });
    expect(screen.getByRole("group", { name: "Fila 2" })).toBeInTheDocument();
    expect(within(fi(2)).queryByText(/^\+\d/)).not.toBeInTheDocument();
  });

  it("cerrar el diálogo de fotos con Escape", async () => {
    const user = await montarConFilas(1);
    await user.click(miniatura(1));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("sin createObjectURL en el navegador la fila se muestra igual", async () => {
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: undefined, revokeObjectURL: undefined }));
    await montarConFilas(1);
    expect(campo(1, "Nombre").value).toBe("Producto 1");
    expect(within(fi(1)).queryByRole("img")).not.toBeInTheDocument();
  });

  it("sin revokeObjectURL al desmontar no falla", async () => {
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:x"), revokeObjectURL: undefined }));
    await montarConFilas(1);
    expect(() => cleanup()).not.toThrow();
  });

  it("con una sola foto descartada el aviso va en singular", async () => {
    montar([]);
    await screen.findByLabelText("Elegir fotos");
    elegirArchivos([foto("a.jpg"), foto("b.pdf", "application/pdf")]);
    await screen.findByRole("group", { name: "Fila 1" });
    expect(toast.error).toHaveBeenCalledWith("1 archivo no es una foto o pesa más de 30 MB");
  });

  it("con un solo producto sin publicar el banner va en singular", async () => {
    montar(filas(1));
    expect(await screen.findByText("Tenés 1 producto sin publicar de la última vez")).toBeInTheDocument();
  });
});
