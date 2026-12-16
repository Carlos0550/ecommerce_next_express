import type { StoreSection } from "@/lib/shop/store-config";
import type { SectionType } from "./draft";

export const SECTION_META: Record<SectionType, { name: string; description: string; mini: string }> = {
  text: {
    name: "Texto",
    description: "Un título y un párrafo centrados, ideal para dar la bienvenida.",
    mini: '<rect x="30" y="14" width="60" height="6" fill="currentColor"/><rect x="18" y="30" width="84" height="3" fill="currentColor" opacity=".5"/><rect x="26" y="38" width="68" height="3" fill="currentColor" opacity=".5"/><rect x="42" y="50" width="36" height="10" fill="none" stroke="currentColor"/>',
  },
  image_text: {
    name: "Imagen con texto",
    description: "Uno o dos paneles con imagen, título y botón.",
    mini: '<rect x="8" y="10" width="49" height="52" fill="none" stroke="currentColor"/><rect x="63" y="10" width="49" height="52" fill="none" stroke="currentColor"/><rect x="12" y="22" width="18" height="4" fill="currentColor"/><rect x="40" y="14" width="13" height="44" fill="currentColor" opacity=".35"/><rect x="67" y="22" width="18" height="4" fill="currentColor"/><rect x="96" y="14" width="13" height="44" fill="currentColor" opacity=".35"/>',
  },
  benefits: {
    name: "Beneficios",
    description: "De 1 a 4 ventajas con ícono, como retiro o envíos.",
    mini: '<rect x="6" y="20" width="108" height="32" fill="none" stroke="currentColor" opacity=".5"/><circle cx="22" cy="36" r="6" fill="none" stroke="currentColor"/><circle cx="60" cy="36" r="6" fill="none" stroke="currentColor"/><circle cx="98" cy="36" r="6" fill="none" stroke="currentColor"/><rect x="14" y="46" width="16" height="2" fill="currentColor"/><rect x="52" y="46" width="16" height="2" fill="currentColor"/><rect x="90" y="46" width="16" height="2" fill="currentColor"/>',
  },
  image_grid: {
    name: "Grilla de imágenes",
    description: "De 2 a 4 imágenes con título y enlace, por ejemplo combos.",
    mini: '<rect x="8" y="8" width="26" height="6" fill="currentColor"/><rect x="8" y="22" width="25" height="34" fill="currentColor" opacity=".35"/><rect x="37" y="22" width="25" height="34" fill="currentColor" opacity=".35"/><rect x="66" y="22" width="25" height="34" fill="currentColor" opacity=".35"/><rect x="95" y="22" width="17" height="34" fill="currentColor" opacity=".35"/>',
  },
  products: {
    name: "Productos",
    description: "Más vendidos, novedades o productos elegidos a mano.",
    mini: '<rect x="8" y="8" width="30" height="5" fill="currentColor"/><rect x="8" y="20" width="24" height="26" fill="currentColor" opacity=".35"/><rect x="36" y="20" width="24" height="26" fill="currentColor" opacity=".35"/><rect x="64" y="20" width="24" height="26" fill="currentColor" opacity=".35"/><rect x="92" y="20" width="20" height="26" fill="currentColor" opacity=".35"/><rect x="8" y="50" width="24" height="6" fill="none" stroke="currentColor"/><rect x="36" y="50" width="24" height="6" fill="none" stroke="currentColor"/><rect x="64" y="50" width="24" height="6" fill="none" stroke="currentColor"/>',
  },
  categories: {
    name: "Categorías",
    description: "Mosaico con todas las categorías de la tienda.",
    mini: '<rect x="8" y="12" width="34" height="22" fill="currentColor" opacity=".35"/><rect x="46" y="12" width="34" height="22" fill="currentColor" opacity=".35"/><rect x="84" y="12" width="28" height="22" fill="currentColor" opacity=".35"/><rect x="8" y="38" width="34" height="22" fill="currentColor" opacity=".35"/><rect x="46" y="38" width="34" height="22" fill="currentColor" opacity=".35"/><rect x="84" y="38" width="28" height="22" fill="currentColor" opacity=".35"/>',
  },
};

export const SECTION_TYPES = Object.keys(SECTION_META) as SectionType[];

export const PRODUCT_MODES = {
  best_sellers: "Más vendidos",
  newest: "Novedades",
  manual: "Elegidos a mano",
} as const;

export const ICON_LABELS = {
  store: "Local",
  truck: "Camión",
  globe: "País",
  heart: "Corazón",
  shield: "Escudo",
  gift: "Regalo",
  card: "Pago",
  star: "Estrella",
} as const;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function summarize(section: StoreSection): string {
  switch (section.type) {
    case "text":
      return section.data.title;
    case "image_text": {
      const p = section.data.panels;
      return `${plural(p.length, "panel", "paneles")}: ${p.map((x) => x.title).join(" · ")}`;
    }
    case "benefits": {
      const i = section.data.items;
      return `${plural(i.length, "beneficio", "beneficios")}: ${i.map((x) => x.title).join(", ")}`;
    }
    case "image_grid":
      return `${section.data.title} · ${plural(section.data.items.length, "imagen", "imágenes")}`;
    case "products": {
      const d = section.data;
      const manual = d.mode === "manual" ? ` (${d.product_ids.length})` : "";
      return `${d.title} · ${PRODUCT_MODES[d.mode]}${manual} · ${d.count} productos`;
    }
    case "categories":
      return section.data.title;
  }
}
