import "fake-indexeddb/auto";
import { IDBFactory } from "fake-indexeddb";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MAX_FILE_BYTES, MAX_ROWS, type UploadRow } from "@/lib/product-upload/rows";
import { appendFiles, clearRows, loadRows, saveRows } from "@/lib/product-upload/storage";

function foto(nombre: string, type = "image/jpeg", size?: number) {
  const f = new File(["x"], nombre, { type });
  if (size !== undefined) Object.defineProperty(f, "size", { value: size });
  return f;
}

function fila(id: string, over: Partial<UploadRow> = {}): UploadRow {
  return {
    id,
    photos: [{ id: `${id}-p`, file: foto(`${id}.jpg`) }],
    title: `T ${id}`,
    categoryId: "k",
    price: "10",
    stock: "2",
    status: "idle",
    ...over,
  };
}

function abrir(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("cinnamon-product-upload", 2);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function pedir<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function claves(store: "photos" | "rows") {
  const db = await abrir();
  const r = (await pedir(db.transaction(store).objectStore(store).getAllKeys())).map(String);
  db.close();
  return r.sort();
}

async function escribirCrudo(store: "photos" | "rows", valor: unknown, clave: string) {
  const db = await abrir();
  const tx = db.transaction(store, "readwrite");
  tx.objectStore(store).put(valor, clave);
  await new Promise((res) => {
    tx.oncomplete = res;
  });
  db.close();
}

let uuid = 0;

beforeEach(() => {
  globalThis.indexedDB = new IDBFactory();
  uuid = 0;
  vi.stubGlobal("crypto", { ...globalThis.crypto, randomUUID: () => `uuid-${++uuid}` });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("loadRows / saveRows / clearRows", () => {
  it("sin nada guardado devuelve []", async () => {
    expect(await loadRows()).toEqual([]);
  });

  it("guarda y recupera filas con sus datos y fotos", async () => {
    await saveRows([fila("a"), fila("b", { title: "Otro" })]);
    const r = await loadRows();
    expect(r.map((x) => x.id)).toEqual(["a", "b"]);
    expect(r[1]).toMatchObject({ title: "Otro", categoryId: "k", price: "10", stock: "2", status: "idle" });
    expect(r[0]!.photos).toHaveLength(1);
    expect(r[0]!.photos[0]!.id).toBe("a-p");
    expect(r[0]!.photos[0]!.file).toBeDefined();
  });

  it("saveRows reemplaza todo lo guardado", async () => {
    await saveRows([fila("a"), fila("b")]);
    await saveRows([fila("c")]);
    expect((await loadRows()).map((x) => x.id)).toEqual(["c"]);
  });

  it("guarda con status idle y sin error", async () => {
    await saveRows([fila("a", { status: "error", error: "mal" }), fila("b", { status: "uploading" })]);
    const r = await loadRows();
    expect(r.map((x) => x.status)).toEqual(["idle", "idle"]);
    expect(r.every((x) => x.error === undefined)).toBe(true);
  });

  it("saveRows([]) vacía lo guardado", async () => {
    await saveRows([fila("a")]);
    await saveRows([]);
    expect(await loadRows()).toEqual([]);
  });

  it("clearRows vacía lo guardado", async () => {
    await saveRows([fila("a")]);
    await clearRows();
    expect(await loadRows()).toEqual([]);
  });

  it("clearRows sin nada no falla", async () => {
    await expect(clearRows()).resolves.toBeUndefined();
  });

  it("loadRows devuelve [] si IndexedDB no existe", async () => {
    vi.stubGlobal("indexedDB", undefined);
    expect(await loadRows()).toEqual([]);
  });

  it("loadRows devuelve [] si abrir falla", async () => {
    vi.stubGlobal("indexedDB", {
      open: () => {
        throw new Error("boom");
      },
    });
    expect(await loadRows()).toEqual([]);
  });
});

describe("almacenamiento v2 con stores photos y rows", () => {
  it("guardar dos veces las mismas filas y cargar devuelve lo mismo", async () => {
    const filas = [fila("a"), fila("b", { title: "Otro" })];
    await saveRows(filas);
    const primera = await loadRows();
    await saveRows(filas);
    const segunda = await loadRows();
    expect(segunda.map((r) => [r.id, r.title, r.price, r.photos.map((p) => p.id)])).toEqual(
      primera.map((r) => [r.id, r.title, r.price, r.photos.map((p) => p.id)]),
    );
    expect(segunda.map((r) => r.id)).toEqual(["a", "b"]);
    expect(await claves("photos")).toEqual(["a-p", "b-p"]);
  });

  it("una foto ya guardada no se vuelve a escribir", async () => {
    await saveRows([fila("a")]);
    await escribirCrudo("photos", "marca", "a-p");
    await saveRows([fila("a", { title: "Cambiado" })]);
    const db = await abrir();
    const valor = await pedir(db.transaction("photos").objectStore("photos").get("a-p"));
    db.close();
    expect(valor).toBe("marca");
  });

  it("sacar una fila borra sus fotos", async () => {
    await saveRows([fila("a"), fila("b")]);
    expect(await claves("photos")).toEqual(["a-p", "b-p"]);
    await saveRows([fila("a")]);
    expect(await claves("photos")).toEqual(["a-p"]);
    expect((await loadRows()).map((r) => r.id)).toEqual(["a"]);
  });

  it("sacar una foto de una fila borra solo esa foto", async () => {
    const dos = fila("a");
    dos.photos.push({ id: "a-p2", file: foto("a2.jpg") });
    await saveRows([dos]);
    expect(await claves("photos")).toEqual(["a-p", "a-p2"]);
    await saveRows([{ ...dos, photos: [dos.photos[1]!] }]);
    expect(await claves("photos")).toEqual(["a-p2"]);
  });

  it("saveRows([]) deja ambos stores vacíos", async () => {
    await saveRows([fila("a"), fila("b")]);
    await saveRows([]);
    expect(await claves("photos")).toEqual([]);
    expect(await claves("rows")).toEqual([]);
  });

  it("clearRows deja ambos stores vacíos", async () => {
    await saveRows([fila("a")]);
    await clearRows();
    expect(await claves("photos")).toEqual([]);
    expect(await claves("rows")).toEqual([]);
  });

  it("al cargar descarta la foto sin File y la fila que se queda sin fotos", async () => {
    await saveRows([fila("a"), fila("b")]);
    const db = await abrir();
    const tx = db.transaction("photos", "readwrite");
    tx.objectStore("photos").delete("b-p");
    await new Promise((res) => {
      tx.oncomplete = res;
    });
    db.close();
    expect((await loadRows()).map((r) => r.id)).toEqual(["a"]);
  });

  it("al cargar descarta solo la foto faltante y conserva la fila", async () => {
    const dos = fila("a");
    dos.photos.push({ id: "a-p2", file: foto("a2.jpg") });
    await saveRows([dos]);
    const db = await abrir();
    const tx = db.transaction("photos", "readwrite");
    tx.objectStore("photos").delete("a-p");
    await new Promise((res) => {
      tx.oncomplete = res;
    });
    db.close();
    const r = await loadRows();
    expect(r[0]!.photos.map((p) => p.id)).toEqual(["a-p2"]);
  });

  it("si lo guardado en rows no es una lista devuelve []", async () => {
    await saveRows([fila("a")]);
    await escribirCrudo("rows", "basura", "all");
    expect(await loadRows()).toEqual([]);
  });

  it("appendFiles escribe las fotos nuevas una vez y conserva las anteriores", async () => {
    await saveRows([fila("a")]);
    await appendFiles([foto("nueva.jpg")]);
    expect((await claves("photos")).length).toBe(2);
    expect((await loadRows()).map((r) => r.title)).toEqual(["T a", "Nueva"]);
  });
});

describe("fallas de IndexedDB", () => {
  beforeEach(() => {
    vi.stubGlobal("indexedDB", {
      open: () => {
        throw new Error("boom");
      },
    });
  });

  it("saveRows no tira", async () => {
    await expect(saveRows([fila("a")])).resolves.toBeUndefined();
  });

  it("clearRows no tira", async () => {
    await expect(clearRows()).resolves.toBeUndefined();
  });

  it("appendFiles cuenta todo como descartado", async () => {
    expect(await appendFiles([foto("a.jpg"), foto("b.jpg")])).toEqual({ added: 0, skipped: 2 });
  });
});

describe("appendFiles", () => {
  it("crea una fila por imagen con ids nuevos y título del archivo", async () => {
    const r = await appendFiles([foto("labial-rojo.jpg"), foto("IMG_1.jpg")]);
    expect(r).toEqual({ added: 2, skipped: 0 });
    const filas = await loadRows();
    expect(filas.map((x) => x.title)).toEqual(["Labial rojo", ""]);
    expect(filas.map((x) => x.stock)).toEqual(["1", "1"]);
    expect(new Set([...filas.map((x) => x.id), ...filas.map((x) => x.photos[0]!.id)]).size).toBe(4);
  });

  it("las agrega al final de lo guardado", async () => {
    await saveRows([fila("a")]);
    await appendFiles([foto("nueva.jpg")]);
    expect((await loadRows()).map((x) => x.title)).toEqual(["T a", "Nueva"]);
  });

  it("descarta lo que no es imagen", async () => {
    const r = await appendFiles([foto("a.pdf", "application/pdf"), foto("b.jpg"), foto("c.txt", "")]);
    expect(r).toEqual({ added: 1, skipped: 2 });
    expect(await loadRows()).toHaveLength(1);
  });

  it("acepta justo el tamaño máximo y descarta lo que lo pasa", async () => {
    const r = await appendFiles([foto("justo.jpg", "image/jpeg", MAX_FILE_BYTES), foto("pesado.jpg", "image/jpeg", MAX_FILE_BYTES + 1)]);
    expect(r).toEqual({ added: 1, skipped: 1 });
    expect((await loadRows())[0]!.title).toBe("Justo");
  });

  it("no pasa de MAX_ROWS y cuenta lo cortado como skipped", async () => {
    await saveRows(Array.from({ length: MAX_ROWS - 2 }, (_, i) => fila(`f${i}`)));
    const r = await appendFiles([foto("a.jpg"), foto("b.jpg"), foto("c.jpg"), foto("d.jpg")]);
    expect(r).toEqual({ added: 2, skipped: 2 });
    expect(await loadRows()).toHaveLength(MAX_ROWS);
  });

  it("con el tope lleno no agrega nada", async () => {
    await saveRows(Array.from({ length: MAX_ROWS }, (_, i) => fila(`f${i}`)));
    expect(await appendFiles([foto("a.jpg")])).toEqual({ added: 0, skipped: 1 });
  });

  it("sin archivos no cambia nada", async () => {
    expect(await appendFiles([])).toEqual({ added: 0, skipped: 0 });
    expect(await loadRows()).toEqual([]);
  });
});
