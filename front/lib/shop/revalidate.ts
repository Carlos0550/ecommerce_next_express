export const ESPERA_REVALIDACION_MS = 500;

const ESCRITURAS = new Set(["post", "put", "patch", "delete"]);
const PREFIJOS = ["/products", "/sales", "/orders", "/banner"];
const EXCLUIDAS = [/^\/products\/draft(\/|$)/, /^\/orders\/[^/]+\/receipt$/];

let pendiente: ReturnType<typeof setTimeout> | null = null;

function ruta(url: string): string {
  const sinQuery = url.replace(/\?.*$/, "");
  const absoluta = /^https?:\/\//.test(sinQuery)
    ? new URL(sinQuery).pathname.replace(/^\/api(?=\/)/, "")
    : sinQuery;
  return absoluta.startsWith("/") ? absoluta : `/${absoluta}`;
}

export function afectaTienda(method?: string, url?: string): boolean {
  if (!method || !url || !ESCRITURAS.has(method.toLowerCase())) return false;
  const path = ruta(url);
  const enAlcance = PREFIJOS.some((p) => path === p || path.startsWith(`${p}/`));
  return enAlcance && !EXCLUIDAS.some((re) => re.test(path));
}

export function programarRevalidacionTienda(): void {
  if (typeof window === "undefined") return;
  if (pendiente) clearTimeout(pendiente);
  pendiente = setTimeout(() => {
    pendiente = null;
    fetch("/api/revalidate-shop", { method: "POST" }).catch(() => undefined);
  }, ESPERA_REVALIDACION_MS);
}
