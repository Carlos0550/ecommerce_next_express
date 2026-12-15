export function parsePrice(text: string): number | null {
  const t = text.replace(/\$/g, "").replace(/\s+/g, "");
  if (t === "") return null;
  if (!/^[\d.,]+$/.test(t)) return null;
  let normalized: string;
  const commas = t.split(",").length - 1;
  if (commas > 1) return null;
  if (commas === 1) {
    normalized = t.replace(/\./g, "").replace(",", ".");
  } else if (/^\d{1,3}(\.\d{3})+$/.test(t)) {
    normalized = t.replace(/\./g, "");
  } else {
    normalized = t;
  }
  if (!/^(\d+\.?\d*|\.\d+)$/.test(normalized)) return null;
  const n = Number(normalized);
  return Number.isFinite(n) && n >= 0 ? n : null;
}
