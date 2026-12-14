import {
  MAX_FILE_BYTES,
  MAX_ROWS,
  rowFromFile,
  type UploadRow,
} from "@/lib/product-upload/rows";

const DB_NAME = "cinnamon-product-upload";
const ROWS_STORE = "rows";
const PHOTOS_STORE = "photos";
const KEY = "all";

type StoredPhoto = { id: string };
type StoredRow = Omit<UploadRow, "photos"> & { photos: StoredPhoto[] };

let queue: Promise<unknown> = Promise.resolve();

function enqueue<T>(task: () => Promise<T>): Promise<T> {
  const run = queue.then(task, task);
  queue = run.catch(() => undefined);
  return run;
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === "undefined") {
      reject(new Error("indexeddb_unavailable"));
      return;
    }
    const req = indexedDB.open(DB_NAME, 2);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains(ROWS_STORE)) db.createObjectStore(ROWS_STORE);
      if (!db.objectStoreNames.contains(PHOTOS_STORE)) db.createObjectStore(PHOTOS_STORE);
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
    req.onblocked = () => reject(new Error("indexeddb_blocked"));
  });
}

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function inTransaction<T>(
  mode: IDBTransactionMode,
  fn: (rows: IDBObjectStore, photos: IDBObjectStore) => Promise<T>,
): Promise<T> {
  const db = await openDb();
  try {
    const tx = db.transaction([ROWS_STORE, PHOTOS_STORE], mode);
    const done = new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
    const result = await fn(tx.objectStore(ROWS_STORE), tx.objectStore(PHOTOS_STORE));
    await done;
    return result;
  } finally {
    db.close();
  }
}

async function readIn(rowsStore: IDBObjectStore, photosStore: IDBObjectStore): Promise<UploadRow[]> {
  const stored = await request(rowsStore.get(KEY) as IDBRequest<StoredRow[] | undefined>);
  if (!Array.isArray(stored)) return [];
  const out: UploadRow[] = [];
  for (const row of stored) {
    const photos: UploadRow["photos"] = [];
    for (const p of row.photos) {
      const file = (await request(photosStore.get(p.id))) as File | undefined;
      if (file) photos.push({ id: p.id, file });
    }
    if (photos.length > 0) out.push({ ...row, photos });
  }
  return out;
}

async function writeIn(
  rowsStore: IDBObjectStore,
  photosStore: IDBObjectStore,
  rows: UploadRow[],
): Promise<void> {
  if (rows.length === 0) {
    rowsStore.clear();
    photosStore.clear();
    return;
  }
  const existing = new Set((await request(photosStore.getAllKeys())).map(String));
  const referenced = new Set<string>();
  const meta: StoredRow[] = rows.map((r) => {
    const { error: _error, ...rest } = r;
    void _error;
    for (const p of r.photos) {
      referenced.add(p.id);
      if (!existing.has(p.id)) photosStore.put(p.file, p.id);
    }
    return { ...rest, status: "idle", photos: r.photos.map((p) => ({ id: p.id })) };
  });
  rowsStore.put(meta, KEY);
  for (const id of existing) {
    if (!referenced.has(id)) photosStore.delete(id);
  }
}

export async function loadRows(): Promise<UploadRow[]> {
  try {
    return await enqueue(() => inTransaction("readonly", readIn));
  } catch {
    return [];
  }
}

export async function saveRows(rows: UploadRow[]): Promise<void> {
  try {
    await enqueue(() => inTransaction("readwrite", (r, p) => writeIn(r, p, rows)));
  } catch {
    return;
  }
}

export async function clearRows(): Promise<void> {
  await saveRows([]);
}

export async function appendFiles(
  files: File[],
): Promise<{ added: number; skipped: number }> {
  const valid = files.filter(
    (f) => f.type.startsWith("image/") && f.size <= MAX_FILE_BYTES,
  );
  try {
    return await enqueue(() => {
      return inTransaction("readwrite", async (rowsStore, photosStore) => {
        const current = await readIn(rowsStore, photosStore);
        const room = Math.max(0, MAX_ROWS - current.length);
        const created = valid
          .slice(0, room)
          .map((f) => rowFromFile(f, crypto.randomUUID(), crypto.randomUUID()));
        if (created.length > 0) await writeIn(rowsStore, photosStore, [...current, ...created]);
        return { added: created.length, skipped: files.length - created.length };
      });
    });
  } catch {
    return { added: 0, skipped: files.length };
  }
}
