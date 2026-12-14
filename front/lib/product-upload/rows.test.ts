import { describe, expect, it } from "vitest";
import {
  BATCH_SIZE,
  MAX_FILE_BYTES,
  MAX_PHOTOS_PER_PRODUCT,
  MAX_ROWS,
  applyToRows,
  batches,
  buildBulkForm,
  isCameraName,
  isRowReady,
  mergeRows,
  pasteColumn,
  removePhoto,
  rowFromFile,
  rowProblems,
  setMainPhoto,
  similarGroups,
  splitPhoto,
  titleFromFilename,
  type UploadRow,
} from "@/lib/product-upload/rows";

function archivo(nombre: string) {
  return new File(["x"], nombre, { type: "image/jpeg" });
}

function fila(id: string, over: Partial<UploadRow> = {}, fotos: string[] = [`${id}.jpg`]): UploadRow {
  return {
    id,
    photos: fotos.map((n, i) => ({ id: `${id}-p${i}`, file: archivo(n) })),
    title: `Titulo ${id}`,
    categoryId: "",
    price: "100",
    stock: "1",
    status: "idle",
    ...over,
  };
}

function ids(rows: UploadRow[]) {
  return rows.map((r) => r.id);
}

describe("constantes", () => {
  it("valen lo del contrato", () => {
    expect(MAX_PHOTOS_PER_PRODUCT).toBe(10);
    expect(MAX_ROWS).toBe(100);
    expect(BATCH_SIZE).toBe(10);
    expect(MAX_FILE_BYTES).toBe(30 * 1024 * 1024);
  });
});

describe("isCameraName", () => {
  it.each([
    "IMG_2024.jpg",
    "DSC0001.JPG",
    "dscn1234.jpg",
    "PXL_20241201_1.jpg",
    "img-3.png",
    "MVIMG_123.jpg",
    "mvimg5.jpg",
    "WhatsApp Image 2024-12-01.jpeg",
    "whatsapp image.png",
    "20241201_123.jpg",
    "123.jpg",
    "2024-12-01.png",
    "img2.jpg",
  ])("%s es nombre de cámara", (nombre) => {
    expect(isCameraName(nombre)).toBe(true);
  });

  it.each(["imagen-rosa.jpg", "img.jpg", "labial.jpg", "img_rosa.jpg", "dsc.jpg", "base 30.jpg"])(
    "%s no es nombre de cámara",
    (nombre) => {
      expect(isCameraName(nombre)).toBe(false);
    },
  );
});

describe("titleFromFilename", () => {
  it.each([
    ["labial-rojo-pasion.jpg", "Labial rojo pasion"],
    ["base__fluida  30ml.webp", "Base fluida 30ml"],
    ["labial-rojo-pasion-2.jpg", "Labial rojo pasion 2"],
    ["rubor", "Rubor"],
    ["IMG_2024.jpg", ""],
    ["DSC0001.JPG", ""],
    ["20241201_123.jpg", ""],
    ["Rubor.Rosa.png", "Rubor.Rosa"],
    ["-sombra_-.png", "Sombra"],
    ["ÁRBOL-té.png", "ÁRBOL té"],
    ["sérum-VITAMINA-C.png", "Sérum VITAMINA C"],
  ])("%s da %j", (nombre, esperado) => {
    expect(titleFromFilename(nombre)).toBe(esperado);
  });
});

describe("rowFromFile", () => {
  it("arma la fila con los valores por defecto", () => {
    const f = archivo("labial-rojo.jpg");
    const r = rowFromFile(f, "r1", "p1");
    expect(r).toEqual({
      id: "r1",
      photos: [{ id: "p1", file: f }],
      title: "Labial rojo",
      categoryId: "",
      price: "",
      stock: "1",
      status: "idle",
    });
    expect(r.photos[0]!.file).toBe(f);
  });

  it("con nombre de cámara deja el título vacío", () => {
    expect(rowFromFile(archivo("IMG_1.jpg"), "r1", "p1").title).toBe("");
  });
});

describe("rowProblems e isRowReady", () => {
  it.each<[string, Partial<UploadRow>, string[]]>([
    ["completa", {}, []],
    ["precio 0", { price: "0" }, []],
    ["precio con formato", { price: "$ 8.900" }, []],
    ["sin título", { title: "" }, ["title"]],
    ["título de espacios", { title: "   " }, ["title"]],
    ["sin precio", { price: "" }, ["price"]],
    ["precio inválido", { price: "abc" }, ["price"]],
    ["precio negativo", { price: "-1" }, ["price"]],
    ["stock decimal", { stock: "1.5" }, ["stock"]],
    ["stock negativo", { stock: "-1" }, ["stock"]],
    ["stock vacío", { stock: "" }, ["stock"]],
    ["stock 0", { stock: "0" }, []],
    ["stock con espacios", { stock: " 3 " }, []],
    ["sin fotos", { photos: [] }, ["photo"]],
    ["todo mal en orden", { photos: [], title: "", price: "", stock: "x" }, ["photo", "title", "price", "stock"]],
    ["con error y datos completos", { status: "error", error: "x" }, []],
    ["subiendo y completa", { status: "uploading" }, []],
  ])("%s", (_n, over, esperado) => {
    const r = fila("a", over);
    expect(rowProblems(r)).toEqual(esperado);
    expect(isRowReady(r)).toBe(esperado.length === 0);
  });
});

describe("mergeRows", () => {
  it("agrega las fotos de las fuentes en orden al destino y las saca", () => {
    const rows = [fila("a", {}, ["a1.jpg"]), fila("b", {}, ["b1.jpg", "b2.jpg"]), fila("c", {}, ["c1.jpg"])];
    const r = mergeRows(rows, "a", ["c", "b"]);
    expect(r.ok).toBe(true);
    expect(ids(r.rows)).toEqual(["a"]);
    expect(r.rows[0]!.photos.map((p) => p.file.name)).toEqual(["a1.jpg", "c1.jpg", "b1.jpg", "b2.jpg"]);
    expect(r.rows[0]!.title).toBe("Titulo a");
  });

  it("el destino conserva su posición y datos", () => {
    const rows = [fila("a"), fila("b", { title: "Dest", price: "5", stock: "7", categoryId: "k" }), fila("c")];
    const r = mergeRows(rows, "b", ["a"]);
    expect(ids(r.rows)).toEqual(["b", "c"]);
    expect(r.rows[0]).toMatchObject({ title: "Dest", price: "5", stock: "7", categoryId: "k" });
  });

  it("ignora fuentes inexistentes o iguales al destino", () => {
    const rows = [fila("a"), fila("b")];
    const r = mergeRows(rows, "a", ["zzz", "a", "b"]);
    expect(r.ok).toBe(true);
    expect(ids(r.rows)).toEqual(["a"]);
    expect(r.rows[0]!.photos).toHaveLength(2);
  });

  it("permite llegar justo a 10 fotos", () => {
    const rows = [fila("a", {}, Array.from({ length: 6 }, (_, i) => `a${i}.jpg`)), fila("b", {}, Array.from({ length: 4 }, (_, i) => `b${i}.jpg`))];
    const r = mergeRows(rows, "a", ["b"]);
    expect(r.ok).toBe(true);
    expect(r.rows[0]!.photos).toHaveLength(10);
  });

  it("con más de 10 fotos no cambia nada", () => {
    const rows = [fila("a", {}, Array.from({ length: 6 }, (_, i) => `a${i}.jpg`)), fila("b", {}, Array.from({ length: 5 }, (_, i) => `b${i}.jpg`))];
    const r = mergeRows(rows, "a", ["b"]);
    expect(r.ok).toBe(false);
    expect(r.rows).toEqual(rows);
  });

  it("con destino inexistente no cambia nada", () => {
    const rows = [fila("a"), fila("b")];
    const r = mergeRows(rows, "zzz", ["a"]);
    expect(r.ok).toBe(false);
    expect(r.rows).toEqual(rows);
  });

  it("no muta lo recibido", () => {
    const rows = [fila("a"), fila("b")];
    const copia = structuredClone(rows.map((r) => ({ ...r, photos: r.photos.map((p) => p.id) })));
    mergeRows(rows, "a", ["b"]);
    expect(ids(rows)).toEqual(["a", "b"]);
    expect(rows[0]!.photos).toHaveLength(1);
    expect(copia[0]!.photos).toEqual(["a-p0"]);
  });
});

describe("splitPhoto", () => {
  it("saca la foto y crea una fila nueva justo debajo con título del archivo", () => {
    const rows = [fila("a", {}, ["a1.jpg", "labial-rojo.jpg", "a3.jpg"]), fila("b")];
    const r = splitPhoto(rows, "a", "a-p1", "nueva");
    expect(ids(r)).toEqual(["a", "nueva", "b"]);
    expect(r[0]!.photos.map((p) => p.id)).toEqual(["a-p0", "a-p2"]);
    expect(r[1]).toMatchObject({ id: "nueva", title: "Labial rojo", price: "", stock: "1", status: "idle" });
    expect(r[1]!.photos.map((p) => p.id)).toEqual(["a-p1"]);
  });

  it.each([
    ["una sola foto", "a", "a-p0"],
    ["foto inexistente", "a", "zzz"],
    ["fila inexistente", "zzz", "a-p0"],
  ])("sin cambios con %s", (_n, rowId, photoId) => {
    const rows = [fila("a"), fila("b", {}, ["x.jpg", "y.jpg"])];
    expect(splitPhoto(rows, rowId, photoId, "nueva")).toEqual(rows);
  });
});

describe("setMainPhoto", () => {
  it("mueve la foto al primer lugar y conserva el resto", () => {
    const rows = [fila("a", {}, ["1.jpg", "2.jpg", "3.jpg", "4.jpg"])];
    const r = setMainPhoto(rows, "a", "a-p2");
    expect(r[0]!.photos.map((p) => p.id)).toEqual(["a-p2", "a-p0", "a-p1", "a-p3"]);
    expect(rows[0]!.photos.map((p) => p.id)).toEqual(["a-p0", "a-p1", "a-p2", "a-p3"]);
  });

  it("no toca otras filas", () => {
    const rows = [fila("a", {}, ["1.jpg", "2.jpg"]), fila("b", {}, ["3.jpg", "4.jpg"])];
    const r = setMainPhoto(rows, "a", "a-p1");
    expect(r[1]!.photos.map((p) => p.id)).toEqual(["b-p0", "b-p1"]);
  });
});

describe("removePhoto", () => {
  it("saca la foto", () => {
    const rows = [fila("a", {}, ["1.jpg", "2.jpg"])];
    expect(removePhoto(rows, "a", "a-p0")[0]!.photos.map((p) => p.id)).toEqual(["a-p1"]);
  });

  it("si era la única saca la fila", () => {
    const rows = [fila("a"), fila("b")];
    expect(ids(removePhoto(rows, "a", "a-p0"))).toEqual(["b"]);
  });
});

describe("applyToRows", () => {
  const base = () => [fila("a", { price: "1", stock: "1", categoryId: "k0" }), fila("b", { price: "2", stock: "2", categoryId: "k0" })];

  it("ids null aplica a todas", () => {
    const r = applyToRows(base(), null, { categoryId: "k1", price: "50", stock: "9" });
    expect(r.map((x) => [x.categoryId, x.price, x.stock])).toEqual([
      ["k1", "50", "9"],
      ["k1", "50", "9"],
    ]);
  });

  it("con ids aplica solo a esas", () => {
    const r = applyToRows(base(), ["b"], { price: "50" });
    expect(r.map((x) => x.price)).toEqual(["1", "50"]);
  });

  it("price y stock vacíos no se aplican", () => {
    const r = applyToRows(base(), null, { price: "", stock: "" });
    expect(r.map((x) => [x.price, x.stock])).toEqual([["1", "1"], ["2", "2"]]);
  });

  it("categoryId vacío sí se aplica", () => {
    const r = applyToRows(base(), null, { categoryId: "" });
    expect(r.map((x) => x.categoryId)).toEqual(["", ""]);
  });

  it("undefined no se aplica", () => {
    const r = applyToRows(base(), null, { categoryId: undefined, price: undefined });
    expect(r.map((x) => [x.categoryId, x.price])).toEqual([["k0", "1"], ["k0", "2"]]);
  });

  it("no toca filas subiendo", () => {
    const rows = [fila("a", { status: "uploading", price: "1" }), fila("b", { price: "2" })];
    const r = applyToRows(rows, null, { price: "9" });
    expect(r.map((x) => x.price)).toEqual(["1", "9"]);
  });

  it("no muta lo recibido", () => {
    const rows = base();
    applyToRows(rows, null, { price: "9" });
    expect(rows.map((x) => x.price)).toEqual(["1", "2"]);
  });
});

describe("similarGroups", () => {
  const rowsDe = (...nombres: string[]) => nombres.map((n, i) => fila(`r${i}`, {}, [n]));

  it.each<[string, string[], string[][]]>([
    ["sufijo numérico", ["labial-rojo-1.jpg", "labial-rojo-2.jpg"], [["r0", "r1"]]],
    ["paréntesis", ["labial rojo (3).jpg", "Labial_Rojo.jpg"], [["r0", "r1"]]],
    ["tres variantes", ["labial-rojo-1.jpg", "labial rojo (3).jpg", "Labial_Rojo.jpg"], [["r0", "r1", "r2"]]],
    ["separador y hasta 3 dígitos", ["rubor_123.png", "rubor.png"], [["r0", "r1"]]],
    ["4 dígitos no es sufijo", ["rubor-1234.png", "rubor.png"], []],
    ["distintos", ["labial.jpg", "rubor.jpg"], []],
    ["una sola", ["labial.jpg"], []],
    ["cámara ignorada", ["IMG_1.jpg", "IMG_2.jpg"], []],
    ["clave vacía ignorada", ["-1.jpg", "-2.jpg"], []],
  ])("%s", (_n, nombres, esperado) => {
    expect(similarGroups(rowsDe(...nombres))).toEqual(esperado);
  });

  it("ordena los grupos por su primera fila", () => {
    const g = similarGroups(rowsDe("a-1.jpg", "b-1.jpg", "a-2.jpg", "b-2.jpg", "c.jpg"));
    expect(g).toEqual([["r0", "r2"], ["r1", "r3"]]);
  });

  it("usa la primera foto de la fila", () => {
    const rows = [fila("x", {}, ["rubor-1.jpg", "otra.jpg"]), fila("y", {}, ["otra.jpg", "rubor-2.jpg"]), fila("z", {}, ["rubor.jpg"])];
    expect(similarGroups(rows)).toEqual([["x", "z"]]);
  });
});

describe("pasteColumn", () => {
  const tres = () => [fila("a", { price: "1" }), fila("b", { price: "2" }), fila("c", { price: "3" })];

  it("asigna desde la fila inicial hacia abajo", () => {
    const r = pasteColumn(tres(), "b", "price", "10\n20");
    expect(r.map((x) => x.price)).toEqual(["1", "10", "20"]);
  });

  it("acepta \\r\\n, recorta y descarta vacías del final", () => {
    const r = pasteColumn(tres(), "a", "title", " Uno \r\nDos\r\n\r\n\n");
    expect(r.map((x) => x.title)).toEqual(["Uno", "Dos", "Titulo c"]);
  });

  it("descarta lo que sobra", () => {
    const r = pasteColumn(tres(), "c", "stock", "5\n6\n7");
    expect(r.map((x) => x.stock)).toEqual(["1", "1", "5"]);
    expect(r).toHaveLength(3);
  });

  it("saltea filas subiendo", () => {
    const rows = [fila("a"), fila("b", { status: "uploading", price: "2" }), fila("c")];
    const r = pasteColumn(rows, "a", "price", "10\n20");
    expect(r.map((x) => x.price)).toEqual(["10", "2", "20"]);
  });

  it("una línea vacía en el medio asigna vacío", () => {
    const r = pasteColumn(tres(), "a", "price", "10\n\n30");
    expect(r.map((x) => x.price)).toEqual(["10", "", "30"]);
  });

  it("sin fila inicial no cambia nada", () => {
    const rows = tres();
    expect(pasteColumn(rows, "zzz", "price", "1\n2")).toEqual(rows);
  });

  it("no muta lo recibido", () => {
    const rows = tres();
    pasteColumn(rows, "a", "price", "9\n9\n9");
    expect(rows.map((x) => x.price)).toEqual(["1", "2", "3"]);
  });
});

describe("batches", () => {
  it.each<[number, number[]]>([
    [0, []],
    [1, [1]],
    [10, [10]],
    [11, [10, 1]],
    [25, [10, 10, 5]],
  ])("%s ítems cortan en %j", (n, tamanos) => {
    const items = Array.from({ length: n }, (_, i) => i);
    const r = batches(items);
    expect(r.map((b) => b.length)).toEqual(tamanos);
    expect(r.flat()).toEqual(items);
  });

  it("respeta el tamaño pedido", () => {
    expect(batches([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]]);
  });
});

describe("buildBulkForm", () => {
  it("arma slots y productImages en orden", () => {
    const rows = [
      fila("a", { title: "  Labial ", price: "1.500,50", stock: "3", categoryId: "cat1" }, ["a1.jpg", "a2.jpg"]),
      fila("b", { title: "Rubor", price: "0", stock: "2", categoryId: "" }, ["b1.jpg"]),
    ];
    const form = buildBulkForm(rows);
    expect(JSON.parse(String(form.get("slots")))).toEqual([
      { title: "Labial", price: 1500.5, stock: 3, category_id: "cat1", images: 2 },
      { title: "Rubor", price: 0, stock: 2, images: 1 },
    ]);
    expect(form.getAll("productImages").map((f) => (f as File).name)).toEqual(["a1.jpg", "a2.jpg", "b1.jpg"]);
  });

  it("sin category_id cuando está vacía", () => {
    const form = buildBulkForm([fila("a")]);
    expect(Object.keys(JSON.parse(String(form.get("slots")))[0])).not.toContain("category_id");
  });

  it("sin filas manda slots vacío", () => {
    const form = buildBulkForm([]);
    expect(JSON.parse(String(form.get("slots")))).toEqual([]);
    expect(form.getAll("productImages")).toEqual([]);
  });
});
