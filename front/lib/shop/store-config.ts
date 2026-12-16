export type Palette = "rosa" | "bordo" | "dorado";

export const PALETTES: readonly Palette[] = ["rosa", "bordo", "dorado"];

export const SCENE_IDS = [
  "banner",
  "trazo",
  "crema",
  "labial-grande",
  "gloss-grande",
  "base-grande",
  "paleta-grande",
  "rubor-grande",
  "set-grande",
  "brocha-grande",
  "espejo-grande",
  "serum-grande",
] as const;

export type SceneId = (typeof SCENE_IDS)[number];

export type BenefitIcon =
  | "store"
  | "truck"
  | "globe"
  | "heart"
  | "shield"
  | "gift"
  | "card"
  | "star";

export type StoreBanner = {
  enabled: boolean;
  eyebrow: string;
  title_main: string;
  title_accent: string;
  subtitle: string;
  cta_label: string;
  cta_href: string;
  image: string;
};

export type StoreAnnouncement = {
  enabled: boolean;
  text: string;
  link: string | null;
};

export type TextData = { title: string; body: string; cta_label: string; cta_href: string };
export type ImageTextPanel = {
  title: string;
  body: string;
  cta_label: string;
  cta_href: string;
  image: string;
};
export type ImageTextData = { panels: ImageTextPanel[] };
export type BenefitsData = { items: { icon: BenefitIcon; title: string; detail: string }[] };
export type ImageGridData = {
  title: string;
  link_label: string;
  link_href: string;
  items: { image: string; title: string; href: string }[];
};
export type ProductsData = {
  title: string;
  mode: "best_sellers" | "newest" | "manual";
  count: 4 | 8;
  product_ids: string[];
};
export type CategoriesData = { title: string };

type SectionBase = { id: string; hidden: boolean };

export type StoreSection =
  | (SectionBase & { type: "text"; data: TextData })
  | (SectionBase & { type: "image_text"; data: ImageTextData })
  | (SectionBase & { type: "benefits"; data: BenefitsData })
  | (SectionBase & { type: "image_grid"; data: ImageGridData })
  | (SectionBase & { type: "products"; data: ProductsData })
  | (SectionBase & { type: "categories"; data: CategoriesData });

export type DeliveryOption = {
  id: string;
  name: string;
  detail: string | null;
  kind: "pickup" | "shipping";
  pricing: "free" | "fixed" | "arrange";
  price: number | null;
  free_from: number | null;
  active: boolean;
};

export type Store = {
  visible: boolean;
  palette: Palette;
  announcement: StoreAnnouncement;
  banner: StoreBanner;
  sections: StoreSection[];
  delivery_options: DeliveryOption[];
};

export const DEFAULT_STORE: Store = {
  visible: true,
  palette: "rosa",
  announcement: { enabled: false, text: "", link: null },
  banner: {
    enabled: true,
    eyebrow: "Nueva colección",
    title_main: "Tu color,",
    title_accent: "a tu manera.",
    subtitle: "Labiales, bases, skincare y accesorios elegidos uno por uno.",
    cta_label: "Ver novedades",
    cta_href: "/categoria",
    image: "",
  },
  sections: [
    {
      id: "novedades",
      type: "products",
      hidden: false,
      data: { title: "Novedades", mode: "newest", count: 4, product_ids: [] },
    },
  ],
  delivery_options: [],
};

export function isStoreOpen(store: Store | null): store is Store {
  return store !== null && store.visible !== false;
}

export function deliveryCost(option: DeliveryOption, subtotal: number): number {
  if (option.pricing !== "fixed") return 0;
  if (option.free_from != null && option.free_from > 0 && subtotal >= option.free_from) return 0;
  return option.price ?? 0;
}

export function freeShippingGap(
  options: DeliveryOption[],
  subtotal: number,
): { name: string; missing: number } | null {
  let best: { name: string; missing: number } | null = null;
  for (const o of options) {
    if (o.active === false || o.pricing !== "fixed") continue;
    const from = o.free_from;
    if (from == null || from <= 0) continue;
    if (subtotal >= from || subtotal < from * 0.5) continue;
    const missing = from - subtotal;
    if (!best || missing < best.missing) best = { name: o.name, missing };
  }
  return best;
}

export function isSafeHref(href: string): boolean {
  if (/[\u0000-\u001f\u007f]/.test(href) || /\s/.test(href.trimEnd())) return false;
  if (href.startsWith("/")) return !href.startsWith("//") && !href.startsWith("/\\");
  return /^https?:\/\//i.test(href);
}

const SCENE_SET = new Set<string>(SCENE_IDS);

export function sceneFrom(image: string): SceneId | null {
  if (/^https?:\/\//i.test(image)) return null;
  const id = image.startsWith("scene:") ? image.slice(6) : "";
  return SCENE_SET.has(id) ? (id as SceneId) : "crema";
}

const CATEGORY_SCENES: readonly SceneId[] = [
  "labial-grande",
  "base-grande",
  "paleta-grande",
  "serum-grande",
  "set-grande",
  "espejo-grande",
  "gloss-grande",
  "rubor-grande",
  "brocha-grande",
  "crema",
  "trazo",
];

export function categorySceneId(key: string | number): SceneId {
  const text = String(key);
  let hash = 0;
  for (let i = 0; i < text.length; i++) hash = (hash * 31 + text.charCodeAt(i)) >>> 0;
  return CATEGORY_SCENES[hash % CATEGORY_SCENES.length];
}

export function assignCategoryScenes(
  categories: { id: number | string; slug?: string }[],
): Map<number | string, SceneId> {
  const sorted = [...categories].sort((a, b) => Number(a.id) - Number(b.id) || String(a.id).localeCompare(String(b.id)));
  const used = new Set<SceneId>();
  const out = new Map<number | string, SceneId>();
  for (const c of sorted) {
    let id = categorySceneId(c.slug ?? c.id);
    if (used.size < CATEGORY_SCENES.length) {
      let i = CATEGORY_SCENES.indexOf(id);
      while (used.has(CATEGORY_SCENES[i])) i = (i + 1) % CATEGORY_SCENES.length;
      id = CATEGORY_SCENES[i];
    }
    used.add(id);
    out.set(c.id, id);
  }
  return out;
}

export function isPalette(value: unknown): value is Palette {
  return typeof value === "string" && (PALETTES as readonly string[]).includes(value);
}

export function deliveryPriceLabel(
  option: DeliveryOption,
  subtotal: number,
  money: (n: number) => string,
): string {
  if (option.pricing === "arrange") return "A coordinar";
  const cost = deliveryCost(option, subtotal);
  return cost === 0 ? "Gratis" : money(cost);
}

export function normalizeStore(input: unknown): Store | null {
  if (!input || typeof input !== "object") return null;
  const raw = input as Partial<Store>;
  return {
    visible: raw.visible !== false,
    palette: isPalette(raw.palette) ? raw.palette : DEFAULT_STORE.palette,
    announcement: {
      enabled: Boolean(raw.announcement?.enabled),
      text: raw.announcement?.text ?? "",
      link: raw.announcement?.link ?? null,
    },
    banner: { ...DEFAULT_STORE.banner, ...(raw.banner ?? {}) },
    sections: Array.isArray(raw.sections) ? raw.sections : [],
    delivery_options: Array.isArray(raw.delivery_options) ? raw.delivery_options : [],
  };
}
