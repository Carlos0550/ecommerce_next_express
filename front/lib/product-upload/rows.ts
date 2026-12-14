import { parsePrice } from "@/lib/price";

export const MAX_PHOTOS_PER_PRODUCT = 10;
export const MAX_ROWS = 100;
export const BATCH_SIZE = 10;
export const MAX_FILE_BYTES = 30 * 1024 * 1024;

export type UploadPhoto = { id: string; file: File };
export type UploadRow = {
  id: string;
  photos: UploadPhoto[];
  title: string;
  categoryId: string;
  price: string;
  stock: string;
  status: "idle" | "uploading" | "error";
  error?: string;
};
export type RowProblem = "photo" | "title" | "price" | "stock";

function stripExt(filename: string): string {
  const i = filename.lastIndexOf(".");
  return i >= 0 ? filename.slice(0, i) : filename;
}

export function isCameraName(filename: string): boolean {
  const base = stripExt(filename).toLowerCase();
  if (/^(img|dscn|dsc|pxl|mvimg)[_-]?\d/.test(base)) return true;
  if (base.startsWith("whatsapp image")) return true;
  return /^[\d_\-\s]+$/.test(base) && /\d/.test(base);
}

export function titleFromFilename(filename: string): string {
  if (isCameraName(filename)) return "";
  const t = stripExt(filename)
    .replace(/[-_]+/g, " ")
    .replace(/ {2,}/g, " ")
    .trim();
  return t.charAt(0).toUpperCase() + t.slice(1);
}

export function rowFromFile(file: File, id: string, photoId: string): UploadRow {
  return {
    id,
    photos: [{ id: photoId, file }],
    title: titleFromFilename(file.name),
    categoryId: "",
    price: "",
    stock: "1",
    status: "idle",
  };
}

export function rowProblems(row: UploadRow): RowProblem[] {
  const out: RowProblem[] = [];
  if (row.photos.length === 0) out.push("photo");
  if (row.title.trim() === "") out.push("title");
  if (parsePrice(row.price) === null) out.push("price");
  if (!/^\d+$/.test(row.stock.trim())) out.push("stock");
  return out;
}

export function isRowReady(row: UploadRow): boolean {
  return rowProblems(row).length === 0;
}

export function mergeRows(
  rows: UploadRow[],
  targetId: string,
  sourceIds: string[],
): { rows: UploadRow[]; ok: boolean } {
  const target = rows.find((r) => r.id === targetId);
  if (!target) return { rows, ok: false };
  const seen = new Set<string>();
  const sources: UploadRow[] = [];
  for (const sid of sourceIds) {
    if (sid === targetId || seen.has(sid)) continue;
    const s = rows.find((r) => r.id === sid);
    if (!s) continue;
    seen.add(sid);
    sources.push(s);
  }
  const extra = sources.flatMap((s) => s.photos);
  if (target.photos.length + extra.length > MAX_PHOTOS_PER_PRODUCT) {
    return { rows, ok: false };
  }
  const next = rows
    .filter((r) => !seen.has(r.id))
    .map((r) => (r.id === targetId ? { ...r, photos: [...r.photos, ...extra] } : r));
  return { rows: next, ok: true };
}

export function splitPhoto(
  rows: UploadRow[],
  rowId: string,
  photoId: string,
  newRowId: string,
): UploadRow[] {
  const idx = rows.findIndex((r) => r.id === rowId);
  if (idx < 0) return rows;
  const row = rows[idx];
  const photo = row.photos.find((p) => p.id === photoId);
  if (!photo || row.photos.length < 2) return rows;
  const updated = { ...row, photos: row.photos.filter((p) => p.id !== photoId) };
  const created = rowFromFile(photo.file, newRowId, photo.id);
  return [...rows.slice(0, idx), updated, created, ...rows.slice(idx + 1)];
}

export function setMainPhoto(rows: UploadRow[], rowId: string, photoId: string): UploadRow[] {
  return rows.map((r) => {
    if (r.id !== rowId) return r;
    const photo = r.photos.find((p) => p.id === photoId);
    if (!photo) return r;
    return { ...r, photos: [photo, ...r.photos.filter((p) => p.id !== photoId)] };
  });
}

export function removePhoto(rows: UploadRow[], rowId: string, photoId: string): UploadRow[] {
  const out: UploadRow[] = [];
  for (const r of rows) {
    if (r.id !== rowId) {
      out.push(r);
      continue;
    }
    if (!r.photos.some((p) => p.id === photoId)) {
      out.push(r);
      continue;
    }
    const photos = r.photos.filter((p) => p.id !== photoId);
    if (photos.length > 0) out.push({ ...r, photos });
  }
  return out;
}

export function applyToRows(
  rows: UploadRow[],
  ids: string[] | null,
  patch: { categoryId?: string; price?: string; stock?: string },
): UploadRow[] {
  const set = ids === null ? null : new Set(ids);
  return rows.map((r) => {
    if (r.status === "uploading") return r;
    if (set && !set.has(r.id)) return r;
    const next = { ...r };
    if (patch.categoryId !== undefined) next.categoryId = patch.categoryId;
    if (patch.price !== undefined && patch.price !== "") next.price = patch.price;
    if (patch.stock !== undefined && patch.stock !== "") next.stock = patch.stock;
    return next;
  });
}

function similarKey(row: UploadRow): string {
  const name = row.photos[0]?.file.name;
  if (!name || isCameraName(name)) return "";
  return stripExt(name)
    .toLowerCase()
    .replace(/[-_]+/g, " ")
    .replace(/ {2,}/g, " ")
    .trim()
    .replace(/(\s*\(\d+\)|[ ]+\d{1,3})$/, "")
    .trim();
}

export function similarGroups(rows: UploadRow[]): string[][] {
  const map = new Map<string, string[]>();
  for (const r of rows) {
    const key = similarKey(r);
    if (!key) continue;
    const list = map.get(key);
    if (list) list.push(r.id);
    else map.set(key, [r.id]);
  }
  return [...map.values()].filter((g) => g.length >= 2);
}

export function pasteColumn(
  rows: UploadRow[],
  startRowId: string,
  column: "title" | "price" | "stock",
  text: string,
): UploadRow[] {
  const start = rows.findIndex((r) => r.id === startRowId);
  if (start < 0) return rows;
  const values = text.split(/\r?\n/).map((v) => v.trim());
  while (values.length > 0 && values[values.length - 1] === "") values.pop();
  const next = rows.slice();
  let v = 0;
  for (let i = start; i < next.length && v < values.length; i++) {
    if (next[i].status === "uploading") continue;
    next[i] = { ...next[i], [column]: values[v] };
    v++;
  }
  return next;
}

export function batches<T>(items: T[], size: number = BATCH_SIZE): T[][] {
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += size) out.push(items.slice(i, i + size));
  return out;
}

export function buildBulkForm(rows: UploadRow[]): FormData {
  const form = new FormData();
  const slots = rows.map((r) => ({
    title: r.title.trim(),
    price: parsePrice(r.price),
    stock: parseInt(r.stock, 10),
    ...(r.categoryId !== "" ? { category_id: r.categoryId } : {}),
    images: r.photos.length,
  }));
  form.append("slots", JSON.stringify(slots));
  for (const r of rows) {
    for (const p of r.photos) form.append("productImages", p.file);
  }
  return form;
}
