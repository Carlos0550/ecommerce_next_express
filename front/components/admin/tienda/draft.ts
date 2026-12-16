import {
  SCENE_IDS,
  isSafeHref,
  type BenefitIcon,
  type DeliveryOption,
  type Store,
  type StoreSection,
} from "@/lib/shop/store-config";

export type StoreIssue = { path: string; message: string };

export type SectionType = StoreSection["type"];

export const MAX_SECTIONS = 20;
export const MAX_DELIVERIES = 10;
export const MAX_ANNOUNCEMENT = 140;
export const MAX_PRICE = 9999999999.99;

export const BENEFIT_ICONS: readonly BenefitIcon[] = [
  "store",
  "truck",
  "globe",
  "heart",
  "shield",
  "gift",
  "card",
  "star",
];

const REQUIRED = "Este campo es obligatorio.";
const LINK_INVALID = "Usá una ruta que empiece con / o un enlace https://";

function len(value: string): number {
  return value.trim().length;
}

function hasTwoDecimals(n: number): boolean {
  return Math.abs(Math.round(n * 100) - n * 100) < 1e-6;
}

class Collector {
  issues: StoreIssue[] = [];

  add(path: string, message: string) {
    this.issues.push({ path, message });
  }

  required(path: string, value: string | null | undefined) {
    if (!value || value.trim() === "") this.add(path, REQUIRED);
  }

  max(path: string, value: string | null | undefined, max: number) {
    if (value && len(value) > max) this.add(path, `Máximo ${max} caracteres.`);
  }

  text(path: string, value: string | null | undefined, max: number, required = false) {
    if (required) this.required(path, value);
    this.max(path, value, max);
  }

  link(path: string, value: string | null | undefined) {
    const href = (value ?? "").trim();
    if (href === "") return;
    if (href.length > 240) this.add(path, "Máximo 240 caracteres.");
    else if (!isSafeHref(href)) this.add(path, LINK_INVALID);
  }

  button(labelPath: string, hrefPath: string, label: string, href: string) {
    this.text(labelPath, label, 40);
    this.link(hrefPath, href);
    if (label.trim() !== "" && href.trim() === "") {
      this.add(hrefPath, "Si el botón tiene texto, necesita un enlace.");
    }
  }
}

export function validateSection(section: StoreSection, index: number): StoreIssue[] {
  const c = new Collector();
  const base = `sections.${index}.data`;
  switch (section.type) {
    case "text": {
      const d = section.data;
      c.text(`${base}.title`, d.title, 80, true);
      c.text(`${base}.body`, d.body, 600);
      c.button(`${base}.cta_label`, `${base}.cta_href`, d.cta_label, d.cta_href);
      break;
    }
    case "image_text": {
      const panels = section.data.panels;
      if (panels.length < 1 || panels.length > 2) {
        c.add(`${base}.panels`, "Cargá 1 o 2 paneles.");
      }
      panels.forEach((p, i) => {
        const b = `${base}.panels.${i}`;
        c.text(`${b}.title`, p.title, 80, true);
        c.text(`${b}.body`, p.body, 600);
        c.button(`${b}.cta_label`, `${b}.cta_href`, p.cta_label, p.cta_href);
        c.required(`${b}.image`, p.image);
      });
      break;
    }
    case "benefits": {
      const items = section.data.items;
      if (items.length < 1 || items.length > 4) {
        c.add(`${base}.items`, "Cargá entre 1 y 4 beneficios.");
      }
      items.forEach((it, i) => {
        const b = `${base}.items.${i}`;
        c.text(`${b}.title`, it.title, 80, true);
        c.text(`${b}.detail`, it.detail, 120);
        if (!BENEFIT_ICONS.includes(it.icon)) c.add(`${b}.icon`, "Elegí un ícono.");
      });
      break;
    }
    case "image_grid": {
      const d = section.data;
      c.text(`${base}.title`, d.title, 80, true);
      c.text(`${base}.link_label`, d.link_label, 40);
      c.link(`${base}.link_href`, d.link_href);
      if (d.items.length < 2 || d.items.length > 4) {
        c.add(`${base}.items`, "Una grilla lleva entre 2 y 4 imágenes.");
      }
      d.items.forEach((it, i) => {
        const b = `${base}.items.${i}`;
        c.required(`${b}.image`, it.image);
        c.text(`${b}.title`, it.title, 80, true);
        c.link(`${b}.href`, it.href);
      });
      break;
    }
    case "products": {
      const d = section.data;
      c.text(`${base}.title`, d.title, 80, true);
      if (d.mode === "manual" && (d.product_ids.length < 1 || d.product_ids.length > 8)) {
        c.add(`${base}.product_ids`, "Elegí entre 1 y 8 productos.");
      }
      break;
    }
    case "categories": {
      c.text(`${base}.title`, section.data.title, 80, true);
      break;
    }
  }
  return c.issues;
}

export function validateDelivery(option: DeliveryOption, index: number): StoreIssue[] {
  const c = new Collector();
  const b = `delivery_options.${index}`;
  c.text(`${b}.name`, option.name, 60, true);
  c.text(`${b}.detail`, option.detail, 120);
  if (option.pricing === "fixed") {
    const price = option.price;
    if (price == null || !Number.isFinite(price) || price <= 0) {
      c.add(`${b}.price`, "El precio fijo tiene que ser mayor que 0.");
    } else if (price > MAX_PRICE || !hasTwoDecimals(price)) {
      c.add(`${b}.price`, "Máximo dos decimales y 9.999.999.999,99.");
    }
    const from = option.free_from;
    if (from != null) {
      if (!Number.isFinite(from) || from <= 0) {
        c.add(`${b}.free_from`, "El monto de «Gratis desde» tiene que ser mayor que 0.");
      } else if (from > MAX_PRICE || !hasTwoDecimals(from)) {
        c.add(`${b}.free_from`, "Máximo dos decimales y 9.999.999.999,99.");
      }
    }
  } else if (option.free_from != null && option.free_from <= 0) {
    c.add(`${b}.free_from`, "El monto de «Gratis desde» tiene que ser mayor que 0.");
  }
  return c.issues;
}

export function validateStore(store: Store): StoreIssue[] {
  const c = new Collector();
  const an = store.announcement;
  if (an.enabled) c.required("announcement.text", an.text);
  c.max("announcement.text", an.text, MAX_ANNOUNCEMENT);
  c.link("announcement.link", an.link);

  const b = store.banner;
  c.text("banner.eyebrow", b.eyebrow, 80);
  c.text("banner.title_main", b.title_main, 80, true);
  c.text("banner.title_accent", b.title_accent, 80);
  c.text("banner.subtitle", b.subtitle, 600);
  c.button("banner.cta_label", "banner.cta_href", b.cta_label, b.cta_href);
  c.required("banner.image", b.image);

  if (store.sections.length > MAX_SECTIONS) {
    c.add("sections", `Máximo ${MAX_SECTIONS} secciones.`);
  }
  store.sections.forEach((s, i) => c.issues.push(...validateSection(s, i)));

  if (store.delivery_options.length > MAX_DELIVERIES) {
    c.add("delivery_options", `Máximo ${MAX_DELIVERIES} entregas.`);
  }
  store.delivery_options.forEach((o, i) => c.issues.push(...validateDelivery(o, i)));
  return c.issues;
}

function deepEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => deepEqual(v, b[i]));
  }
  const ka = Object.keys(a as object);
  const kb = Object.keys(b as object);
  if (ka.length !== kb.length) return false;
  return ka.every(
    (k) =>
      Object.prototype.hasOwnProperty.call(b, k) &&
      deepEqual((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]),
  );
}

export function sameStore(a: Store, b: Store): boolean {
  return deepEqual(a, b);
}

export function sameValue(a: unknown, b: unknown): boolean {
  return deepEqual(a, b);
}

export function moveItem<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const ok = (n: number) => Number.isInteger(n) && n >= 0 && n < list.length;
  if (!ok(from) || !ok(to) || from === to) return next;
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

let counter = 0;

export function newId(prefix: string): string {
  counter += 1;
  const random =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}-${Date.now().toString(36)}-${counter}-${random}`;
}

export function newSection(type: SectionType): StoreSection {
  const base = { id: newId("seccion"), hidden: false };
  switch (type) {
    case "text":
      return { ...base, type, data: { title: "", body: "", cta_label: "", cta_href: "" } };
    case "image_text":
      return {
        ...base,
        type,
        data: {
          panels: [{ title: "", body: "", cta_label: "", cta_href: "", image: "scene:crema" }],
        },
      };
    case "benefits":
      return { ...base, type, data: { items: [{ icon: "star", title: "", detail: "" }] } };
    case "image_grid":
      return {
        ...base,
        type,
        data: {
          title: "",
          link_label: "",
          link_href: "",
          items: [
            { image: "scene:crema", title: "", href: "" },
            { image: "scene:trazo", title: "", href: "" },
          ],
        },
      };
    case "products":
      return {
        ...base,
        type,
        data: { title: "", mode: "best_sellers", count: 4, product_ids: [] },
      };
    case "categories":
      return { ...base, type, data: { title: "Categorías" } };
  }
}

export function newDelivery(): DeliveryOption {
  return {
    id: newId("entrega"),
    name: "",
    detail: null,
    kind: "shipping",
    pricing: "arrange",
    price: null,
    free_from: null,
    active: true,
  };
}

export function duplicateSection(section: StoreSection): StoreSection {
  return { ...structuredClone(section), id: newId("seccion") } as StoreSection;
}

export type StoreTab = "apariencia" | "inicio" | "entregas";

export function tabOfPath(path: string): StoreTab {
  if (path.startsWith("banner") || path.startsWith("sections")) return "inicio";
  if (path.startsWith("delivery_options")) return "entregas";
  return "apariencia";
}

export function fieldId(path: string): string {
  return `tienda-${path.replace(/[^a-zA-Z0-9]+/g, "-")}`;
}

export const SCENE_LABELS: Record<(typeof SCENE_IDS)[number], string> = {
  banner: "Colección",
  trazo: "Trazo de labial",
  crema: "Crema",
  "labial-grande": "Labial",
  "gloss-grande": "Gloss",
  "base-grande": "Base",
  "paleta-grande": "Paleta de sombras",
  "rubor-grande": "Rubor",
  "set-grande": "Set de brochas",
  "brocha-grande": "Brocha",
  "espejo-grande": "Espejo",
  "serum-grande": "Sérum",
};
